# zx-player status (handoff)

Last updated 2026-11-26. Read this first in a new session, then `CLAUDE.md`,
`docs/api.md` and `docs/waydroid-integration.md` (§6 has the design rules, §7
the hardware verification log).

## Where things are

- `daemon/`: Rust daemon `zx-playerd` and test client `zxctl` (one crate, lib
  `zxplayer`). The Waydroid backend is in `daemon/src/waydroid/`: `mod.rs`
  (probe, lifecycle, status merge, `Host` impl), `apps.rs` (LaunchApp and
  InstallApk behind a small `Host` trait, unit-tested with a fake),
  `apk.rs` (reads an APK's package name: zip + binary XML), `readiness.rs`
  (Ready inference + poller), `gpu.rs`, `cli.rs` (safe `waydroid` CLI runner +
  parsers), `proxies.rs`. The D-Bus interface is in `daemon/src/service.rs`.
- `install.fish [--uninstall]`: user install (cargo install into `~/.cargo`,
  user unit, D-Bus activation file).
- `frontend/`: **not started**.
- Build/test commands: see `CLAUDE.md`. All tests are unit tests with fakes.
  Anything involving a live Waydroid is verified by hand with `zxctl`.

## Done and verified on real hardware

| Feature | Commits |
|---|---|
| Waydroid integration map + API design | `d852120` `f28c0f9` `bab54a9` `e32ce52` `4975bca` `a133c04` |
| M1 daemon: status (without D-Bus-activating the root container service), start via transient unit `zx-waydroid-session.service`, stop, app list, `zxctl` | `eb2caa2` `f26af84` `0c1fe5e` `20f92e5` `2132644`, verified `c79b44d` |
| `ListApps` waits for Ready (avoids the partial list before boot) | `f3c54e7` |
| `install.fish` install / reinstall / uninstall, D-Bus activation; reinstall keeps the session running | `b30db75` |
| Ready inference for discovered/adopted sessions (no thaw) + poller driven by the status channel | `a842f14` `2fd4f51`, refactored in `b44100f` |
| `GetStatus` always returns every key | `26d8fda` |
| `zxctl apps` aligned table | `be401dc` |
| `zxctl start --timeout` (waits for Ready, "Android may still be booting") | `97a9127` |
| GPU info in `GetStatus` (`gpu`, `gpu_egl`, `gpu_vulkan`) | `663b8b0`, verified `927daba` |

## Done, unit-tested, NOT yet verified on hardware

| Feature | Commits |
|---|---|
| CLI parsing: unprefixed "not initialized" print, `ERROR:` line as the exit-1 detail, `Starting waydroid session` and binder failures as errors | `e2071fe` `1986c22` `a288003` |
| `LaunchApp`: live session process required, unfreeze first, wait for Ready, installed check (`.desktop` or `app list`), `WAYLAND_DISPLAY` guard so the CLI can't become a session (integration doc §6.8) | `a288003` |
| `InstallApk`: absolute path, package name read from the APK, fair queue, same prepare rules, confirmation by app list / `.desktop` rewrite (§6.13) | `789c964` |
| `zxctl launch <pkg>`, `zxctl install <apk>` (relative paths made absolute) | `dd443a9` |

## Environment (the maintainer's machine)

- Arch Linux, Hyprland on **Nvidia**. Waydroid **1.6.3** with **GApps**.
- **Software rendering:** `egl=angle`, `vulkan=pastel` → `gpu=software`.
  Waydroid's GPU detection skips Nvidia (`refs/waydroid/tools/helpers/gpu.py:6`).
- Warm boot ≈ **10 s** (`stop` + `start` + `apps` = 11 s). The first boot after
  `waydroid init` took ≈ 1 min. `ListApps` waits up to 60 s for Ready.
- **Android auto-suspends to `frozen` whenever no app window is open.**
  `frozen` is the normal idle state. Never call anything that runs
  `waydroid prop get` (or other CLI calls) just to read state while frozen,
  because it thaws the container.
- A session is usually up on this machine (it was stopped on 2026-11-26).
  Don't `stop`/`Freeze` it or replace the installed daemon without being
  asked. Read-only `zxctl status` is fine.
- There is no APK on the machine to test installs with. Ask for one.

## Next task: verify LaunchApp and InstallApk on hardware

Needs the maintainer's go-ahead: it replaces the running daemon (stop the
installed unit and run `./target/debug/zx-playerd`, or reinstall), starts a
session, opens an app window and installs an APK. Record the results in
integration doc §7. The cases:

1. APK path **with spaces**, and a relative path through `zxctl`.
2. **Two back-to-back installs** queue (the journal shows the second
   `installing` line after the first `installed`). Both succeed.
3. **Launch while frozen**: `unfroze the container`, then the app opens.
4. **Launch while stopped**: `NotRunning`, and no `zx-waydroid-session` unit or
   `id.waydro.Session` owner appears.
5. Install while stopped → `NotRunning`. Missing/unreadable/non-APK path →
   `InvalidArgument`.
6. Unknown package → `InvalidArgument`. An APK Android rejects (or an update
   signed with another key) → `Failed` after the 30 s confirmation.
7. The guard itself, with no session up:
   `WAYLAND_DISPLAY=/dev/null/zx-player-no-session waydroid app launch com.android.settings`
   should log `Starting waydroid session`, then the missing socket, and exit 1
   at once without starting anything.

After that, candidates: `RemoveApp` (same prepare rules; `Failed to uninstall
package` is already a known error), emitting `AppsChanged`, `Freeze` /
`Unfreeze`, or starting the frontend.

## Known limits

- **Early Ready:** inference runs once per session. If the daemon restarts
  *while Android is rebooting inside a session that had already unlocked*, the
  old `.desktop` mtimes make it report Ready early (§6.9).
- GPU keys stay empty for a session discovered `frozen` until something thaws it
  (by design: no thaw just to read props).
- `AppsChanged` is declared in the interface but never emitted yet (the inotify
  watcher only kicks the ready poller).
- **Install confirmation** (§6.13): a reinstall of a package without a launcher
  entry can't be confirmed (accepted with a warning). If Android suspends before
  a new non-launcher package is listed, the install is reported as unconfirmed.
  After an install CLI timeout, Android may still be reading `base.apk` when the
  next queued install overwrites it.
- `ip_address` comes from the dnsmasq lease file and may be stale after the
  container stops.
- The user unit hardcodes `ExecStart=%h/.cargo/bin/zx-playerd` (matches
  `install.fish`).
- Not implemented: `Freeze`/`Unfreeze`/`RemoveApp`/`GetProp`/`SetProp` (return
  `NotSupported`), `InstallApkFd`, the cached `.desktop` app list, libgbinder
  transport, the Redroid backend, and the frontend.

## Open questions

- **InstallApk result:** it returns `()`, as approved. Returning the installed
  package name (`(s path) → s`) would let clients show it. That's an API change,
  so the maintainer decides.
- **Git history:** the old D-Bus identifier is still in history at `e32ce52`
  (added) and `a133c04` (removed). The maintainer handles history rewrites;
  never rewrite or push.
