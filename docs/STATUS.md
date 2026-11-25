# zx-player status (handoff)

Last updated 2026-11-25. Read this first in a new session, then `CLAUDE.md`,
`docs/api.md` and `docs/waydroid-integration.md` (§6 has the design rules, §7
the hardware verification log).

## Where things are

- `daemon/`: Rust daemon `zx-playerd` and test client `zxctl` (one crate, lib
  `zxplayer`). The Waydroid backend is in `daemon/src/waydroid/`: `mod.rs`
  (probe, lifecycle, status merge), `readiness.rs` (Ready inference + poller),
  `gpu.rs`, `cli.rs` (safe `waydroid` CLI runner + parsers), `proxies.rs`.
  The D-Bus interface is in `daemon/src/service.rs`.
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
- A session is usually up on this machine. Don't `stop`/`Freeze` it or replace
  the installed daemon without being asked. Read-only `zxctl status` is fine.

## Next task: LaunchApp and InstallApk (+ `zxctl launch <pkg>`, `zxctl install <apk>`)

Spec: `docs/api.md` (methods table) and `docs/waydroid-integration.md` §3, §6.
Rules that apply:

- **Never without a live session.** If the state isn't `running`/`frozen`, return
  `NotRunning`. Never call `waydroid app launch|intent` without a session: the
  CLI would *become* the session and block forever (`app_manager.py:62-72`).
- **Unfreeze first** if `frozen` (`ContainerManager.Unfreeze`, `no_autostart`,
  only when the name is owned). Don't re-freeze afterwards; Android
  auto-suspends again on its own.
- **Serialize installs.** Waydroid stages every APK at the fixed path
  `<waydroid_data>/waydroid_tmp/base.apk` (`app_manager.py:23-33`). Use a
  tokio `Mutex` in the backend, so concurrent calls queue.
- **Session environment.** Run the CLI with the session's `XDG_DATA_HOME`
  (`cli_env` in `mod.rs`); otherwise the APK lands outside Android's `/data`.
- Every CLI call has a timeout and its own process group (`cli::run`), and
  known log strings are errors (Waydroid exits 0 on most failures).
- Set the `Capabilities` property (currently empty) to include `launch` and
  `install`.

Test cases to cover (unit tests with fakes where possible, plus manual `zxctl`):

1. APK path **with spaces** (and a relative path: `zxctl` must make it absolute
   before sending, because the daemon's cwd differs).
2. **Two back-to-back installs** queue instead of racing on `base.apk`. Both
   succeed, and the second starts only after the first finishes.
3. **Launch while frozen**: unfreezes first, then launches.
4. **Launch while stopped**: fails with `NotRunning` and **never spawns a
   session** (no `zx-waydroid-session` unit, no `id.waydro.Session` owner).
5. Install while stopped → `NotRunning`. Nonexistent/unreadable path →
   `InvalidArgument`.

## Known limits

- **Early Ready:** inference runs once per session. If the daemon restarts
  *while Android is rebooting inside a session that had already unlocked*, the
  old `.desktop` mtimes make it report Ready early (§6.9).
- GPU keys stay empty for a session discovered `frozen` until something thaws it
  (by design: no thaw just to read props).
- `AppsChanged` is declared in the interface but never emitted yet (the inotify
  watcher only kicks the ready poller).
- `ip_address` comes from the dnsmasq lease file and may be stale after the
  container stops.
- The user unit hardcodes `ExecStart=%h/.cargo/bin/zx-playerd` (matches
  `install.fish`).
- Not implemented: `Freeze`/`Unfreeze`/`RemoveApp`/`GetProp`/`SetProp` (return
  `NotSupported`), `InstallApkFd`, the cached `.desktop` app list, libgbinder
  transport, the Redroid backend, and the frontend.

## Open questions

- **Install success:** Waydroid ignores `installApp`'s result
  (`app_manager.py:28-30`). How should `InstallApk` confirm success? Options:
  wait for the package to appear in `ListApps`, or for its `.desktop` file
  (launcher apps only).
- **Launch before Ready** (`running && !ready`): wait for Ready like `ListApps`
  (recommended), or fail?
- **Git history:** the old D-Bus identifier is still in history at `e32ce52`
  (added) and `a133c04` (removed). The maintainer handles history rewrites;
  never rewrite or push.
