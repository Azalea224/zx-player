# zx-player daemon D-Bus API (proposal, v1)

Status: **draft for review**. The design rationale is in
[`waydroid-integration.md` §6](waydroid-integration.md#6-design-consequences-proposed-changes-to-the-architecture).

## Placement

| | |
|---|---|
| Bus | **session bus** (the daemon runs as `systemd --user` unit, part of `graphical-session.target`) |
| Well-known name | `dev.zxplayer.Daemon` *(placeholder, see open questions)* |
| Object | `/dev/zxplayer/Daemon` |
| Interface | `dev.zxplayer.Manager1` (versioned. A breaking change means `Manager2`, served alongside) |
| Standard ifaces | `org.freedesktop.DBus.Properties` (with `PropertiesChanged`), `Introspectable`, `Peer` |

The frontend talks **only** to this interface. It never sees Waydroid names or
paths, except icon file paths, which are plain files.

## Properties (read-only, all emit `PropertiesChanged`)

| Name | Type | Meaning |
|---|---|---|
| `Backend` | `s` | `"waydroid"` (later `"redroid"`) |
| `State` | `s` | One of `unavailable`, `uninitialized`, `stopped`, `starting`, `running`, `frozen`, `stopping`. See the state machine below. |
| `Ready` | `b` | Android has finished booting and app calls will succeed. Implies `State ∈ {running}`. |
| `Capabilities` | `as` | Optional features this backend supports, e.g. `freeze`, `install`, `props`, `launch`. The frontend hides UI for anything missing. |
| `LastError` | `s` | Human-readable reason for the most recent failed transition (empty if none). Lets the UI explain *why* a start failed (no Wayland, not initialized…). |

`State` mapping for Waydroid:

| Our state | Waydroid evidence |
|---|---|
| `unavailable` | `waydroid` binary missing or `id.waydro.Container` cannot be activated |
| `uninitialized` | `/var/lib/waydroid/waydroid.cfg` or `rootfs/` missing |
| `stopped` | `GetSession()` returns `{}` and no `id.waydro.Session` owner |
| `starting` | we spawned the session and it has no owner yet, or LXC isn't RUNNING yet |
| `running` | `GetSession().state == RUNNING` |
| `frozen` | `GetSession().state == FROZEN` |
| `stopping` | we called `SessionManager.Stop` and the name owner hasn't gone yet |

```
unavailable / uninitialized   (terminal until fixed externally; re-probed periodically)
stopped ──Start──▶ starting ──▶ running ◀──Unfreeze── frozen
   ▲                  │           │  └────Freeze────────▲
   └──── stopping ◀───┴── Stop ───┘
```

## Methods

The **milestone 1 column** marks what the scaffold implements. Every other
method exists in the interface and returns `dev.zxplayer.Error.NotSupported`
until it is implemented.

| Method | Signature | M1 | Semantics |
|---|---|---|---|
| `GetStatus` | `() → a{sv}` | ✅ | Snapshot: `state` s, `ready` b, `backend` s, plus backend extras (`vendor_type`, `ip_address`, `wayland_display`, `session_user`, …). Meant for CLIs and debugging. GUIs should use properties. |
| `Start` | `() → ()` | ✅ | Idempotent. Returns once `State == running` (Android may not be `Ready` yet), or errors after a timeout (default 60 s). |
| `Stop` | `() → ()` | ✅ | Idempotent. Stops the session, which also stops the container. Returns once `State == stopped`. |
| `Freeze` / `Unfreeze` | `() → ()` | | Waydroid `ContainerManager.Freeze/Unfreeze`. |
| `ListApps` | `() → aa{sv}` | ✅ | One dict per app. Keys: `package` s, `name` s, `categories` as, `launchable` b, `icon` s (absolute path, may be empty). Waydroid returns `NotRunning` if the session is down. (A cached `.desktop`-based fallback may be added later. It would be flagged with key `cached` b.) |
| `LaunchApp` | `(s package) → ()` | | Requires `running`, unless a `start=true` option is added later. Never auto-spawns a session implicitly. |
| `InstallApk` | `(s path) → ()` | | `path` must be readable by the daemon. Serialized internally, so concurrent calls queue. Long-running, so clients should raise their method timeout (≥ 5 min). |
| `RemoveApp` | `(s package) → ()` | | |
| `GetProp` | `(s key) → s` | | Runtime Android property. |
| `SetProp` | `(s key, s value) → ()` | | Runtime only. `persist.*` keys survive restarts, others don't. |

### Signals

| Signal | Args | When |
|---|---|---|
| `AppsChanged` | `()` | The installed app set changed. Waydroid: inotify on `~/.local/share/applications/waydroid.*.desktop`. The client re-calls `ListApps`. |
| (`PropertiesChanged`) | std | `State`, `Ready`, `LastError` transitions |

## Errors

All in the `dev.zxplayer.Error.*` namespace. The message is human-readable.

| Name | When |
|---|---|
| `NotSupported` | Method is not implemented by this backend or milestone |
| `Unavailable` | Backend is not installed or not reachable |
| `NotInitialized` | Waydroid is not initialized (`waydroid init` needed) |
| `NotRunning` | Operation needs a running session |
| `Busy` | Conflicting transition in progress (e.g. `Start` while `stopping`) |
| `Timeout` | Backend did not reach the expected state in time |
| `InvalidArgument` | Bad package name or path |
| `Failed` | Anything else. The message includes the backend's error text |

## Daemon-internal `Backend` trait (sketch)

This sits behind the D-Bus layer, so Redroid can be a second impl without API
changes.

```rust
#[async_trait::async_trait]           // or native async fn in traits
pub trait Backend: Send + Sync {
    fn id(&self) -> &'static str;               // "waydroid"
    fn capabilities(&self) -> Capabilities;      // bitflags

    async fn status(&self) -> Result<Status>;    // State + ready + extras
    async fn start(&self) -> Result<()>;
    async fn stop(&self) -> Result<()>;
    async fn list_apps(&self) -> Result<Vec<AppInfo>>;

    // default impls return Error::NotSupported
    async fn freeze(&self) -> Result<()>                  { Err(Error::NotSupported) }
    async fn unfreeze(&self) -> Result<()>                { Err(Error::NotSupported) }
    async fn launch_app(&self, pkg: &str) -> Result<()>   { Err(Error::NotSupported) }
    async fn install_apk(&self, p: &Path) -> Result<()>   { Err(Error::NotSupported) }
    async fn remove_app(&self, pkg: &str) -> Result<()>   { Err(Error::NotSupported) }
    async fn get_prop(&self, k: &str) -> Result<String>   { Err(Error::NotSupported) }
    async fn set_prop(&self, k: &str, v: &str) -> Result<()> { Err(Error::NotSupported) }

    /// Stream of state/app-change events; the D-Bus layer turns these into
    /// PropertiesChanged / AppsChanged.
    fn events(&self) -> tokio::sync::broadcast::Receiver<BackendEvent>;
}
```

Waydroid implementation in milestone 1:
* `status`: zbus proxy for `id.waydro.ContainerManager.GetSession` (system bus),
  plus the initialized check on `/var/lib/waydroid`, plus the `id.waydro.Session`
  name owner.
* `start`: spawn `waydroid session start` detached (`setsid`, log to
  `$XDG_STATE_HOME/zx-player/session.log`), then wait for the name owner and
  `state == RUNNING`.
* `stop`: `id.waydro.SessionManager.Stop` (session bus), then wait for the name
  to vanish.
* `list_apps`: `waydroid app list` with a timeout, parsed. Icon path is
  `$XDG_DATA_HOME/waydroid/data/icons/<pkg>.png` if it exists.

The Rust zbus proxy definitions for Waydroid's interfaces will be hand-written
from the signatures in the integration doc. No Waydroid code is copied.

## Manual-test CLI (`zxctl`)

`zxctl status | start | stop | apps [--json]`. It is a thin zbus client of the
interface above, with no backend logic.

## Open questions for you

1. **Bus name / reverse-DNS.** `dev.zxplayer.*` is a placeholder. Do you own a
   domain, or should I use `io.github.<you>.ZxPlayer`?
2. **App and prop transport.** Is CLI-shelling acceptable for milestone 1, with
   libgbinder FFI as a later swap? (Recommended: yes. It keeps M1 small.)
3. **Who owns the session?** I propose the daemon *adopts* sessions started
   elsewhere (e.g. from a terminal), and `Stop` stops them too. The alternative
   is to only manage sessions we spawned.
4. **Install API:** `s path` (simple) vs `h fd` (works if the frontend is ever
   sandboxed, e.g. Flatpak). I'd start with path and add `InstallApkFd` later.
