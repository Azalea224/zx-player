# zx-player status (handoff)

Last updated 2026-11-27. Read this first in a new session, then `CLAUDE.md`,
`docs/api.md` and `docs/waydroid-integration.md` (§6 has the design rules, §7
the hardware verification log).

## Where things are

- `daemon/`: Rust daemon `zx-playerd` and test client `zxctl` (one crate, lib
  `zxplayer`). The Waydroid backend is in `daemon/src/waydroid/`: `mod.rs`
  (probe, lifecycle, status merge, `Host` impl), `apps.rs` (LaunchApp,
  InstallApk and RemoveApp behind a small `Host` trait, unit-tested with a
  fake), `apps_changed.rs` (AppsChanged: inotify on the launcher entries,
  debounced), `apk.rs` (reads an APK's package name: zip + binary XML),
  `readiness.rs` (Ready inference + poller), `gpu.rs`, `cli.rs` (safe
  `waydroid` CLI runner + parsers), `proxies.rs`. The D-Bus interface is in
  `daemon/src/service.rs`.
- `install.fish [--uninstall]`: user install (cargo install into `~/.cargo`,
  user unit, D-Bus activation file).
- `frontend/`: **not started**.
- Build/test commands: see `CLAUDE.md`. All tests are unit tests with fakes
  (the AppsChanged watcher's use real inotify on temp dirs). Anything
  involving a live Waydroid is verified by hand with `zxctl`.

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
| CLI parsing: unprefixed "not initialized" print, `ERROR:` line as the exit-1 detail, `Starting waydroid session` and binder failures as errors | `e2071fe` `1986c22` `a288003` |
| `LaunchApp`: live session process required, unfreeze first, wait for Ready, installed check (`.desktop` or `app list`), `WAYLAND_DISPLAY` guard so the CLI can't become a session (integration doc §6.8) | `a288003`, verified 2026-11-26 (§7) |
| `InstallApk`: absolute path, package name read from the APK, fair queue, same prepare rules, confirmation by app list / `.desktop` rewrite (§6.13) | `789c964` `d82b171` `69bd756`, verified 2026-11-26 (§7) |
| `zxctl launch <pkg>`, `zxctl install <apk>` (relative paths made absolute) | `dd443a9` |

Done, **not yet verified on hardware**:

| Feature | Commits |
|---|---|
| `AppsChanged`: inotify on the launcher entries, debounced (300 ms quiet, 2 s max), plus requests from InstallApk/RemoveApp for packages without an entry; the watch is retried until the directory exists (§6.14) | `511a5b8` |
| `RemoveApp`: same prepare rules, must be in `app list`, shares the install queue, confirmation by deleted entry / app list (§6.13) | `f28cd75` |
| `zxctl remove <pkg>`, `zxctl watch` (property changes and AppsChanged) | `63c2857` |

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
- A session is often up on this machine (it was stopped on 2026-11-26, and
  the tests left it stopped). Don't `stop`/`Freeze` it or replace the
  installed daemon without being asked. Read-only `zxctl status` is fine.
- Starting a session D-Bus-activates `waydroid-container.service` (root). It
  stays active afterwards. Stopping it needs root.
- Install tests: F-Droid (`org.fdroid.fdroid`) is installed in Android since
  the 2026-11-26 tests. There's no APK on disk. With the maintainer's OK,
  download `https://f-droid.org/F-Droid.apk` into the scratchpad. Stripping
  its `META-INF/` gives an APK Android rejects.
- App windows have the Wayland class `waydroid.<package>`. `hyprctl clients
  -j` shows them (filter by class; don't dump other windows).
- `inotifywait` (inotify-tools) is installed, handy for watching the launcher
  entries.

## Next task (suggested): verify AppsChanged and RemoveApp, then the frontend

The installed daemon (`~/.cargo/bin/zx-playerd`) predates LaunchApp,
InstallApk, RemoveApp and AppsChanged. `./install.fish` updates it (the
maintainer's call).

**Hardware verification**, like the 2026-11-26 run (§7), with the dev build in
place of the installed daemon and the maintainer's go-ahead. Keep
`zxctl watch` running throughout:

- One `AppsChanged` around boot (the unlock-time rewrite), none while idle.
- Install and remove of a launcher app: one signal each (the entry's write
  and deletion; check with `inotifywait -m <xdg_data_home>/applications` that
  GLib renames a temporary file over the entry).
- `remove` of an unknown package (`InvalidArgument`, no CLI call), while
  stopped (`NotRunning`), while frozen (unfreezes first). Note what
  `waydroid app remove` itself prints for an unknown package, and whether the
  package is gone from `app list` when it returns.
- Removing a system app is untested and may succeed for user 0: don't try it
  without asking.

**Then the frontend** (`frontend/`, Qt6/QML in C++, talks only to our D-Bus
API). What it must get right is in `docs/api.md`: raise method timeouts
(`ListApps` waits up to 60 s for Ready, `InstallApk` ≥ 5 min, `RemoveApp`
≥ 3 min), treat `frozen` as idle (not "off"), re-list on `AppsChanged`, hide
features missing from `Capabilities`, and warn on `gpu=software`.

## Known limits

- **Early Ready:** inference runs once per session. If the daemon restarts
  *while Android is rebooting inside a session that had already unlocked*, the
  old `.desktop` mtimes make it report Ready early (§6.9).
- GPU keys stay empty for a session discovered `frozen` until something thaws it
  (by design: no thaw just to read props).
- **AppsChanged** (§6.14): changes to apps without a launcher entry made
  outside zx-player go unseen. One change can give two signals, and every boot
  gives one.
- **Install confirmation** (§6.13): a reinstall of a package without a launcher
  entry can't be confirmed (accepted with a warning). If Android suspends before
  a new non-launcher package is listed, the install is reported as unconfirmed.
  After an install CLI timeout, Android may still be reading `base.apk` when the
  next queued install overwrites it.
- **Removal confirmation** (§6.13): if Android suspends before a package
  without a launcher entry leaves the list, the removal is reported as
  unconfirmed.
- **Google developer verification** may block apps from unverified developers
  on GApps images from January 2027 (a 24-hour wait to opt out). `InstallApk`
  would then report `Failed`, and ADB installs are reportedly exempt (§6.13).
  It was not active here on 2026-11-26.
- One `LaunchApp` from frozen showed no window: the first Settings launch of
  the first session. Android recorded the launch, then logged a second user
  unlock 10 s later. Not reproduced (§7).
- `ip_address` comes from the dnsmasq lease file and may be stale after the
  container stops.
- The user unit hardcodes `ExecStart=%h/.cargo/bin/zx-playerd` (matches
  `install.fish`).
- Not implemented: `Freeze`/`Unfreeze`/`GetProp`/`SetProp` (return
  `NotSupported`), `InstallApkFd`, the cached `.desktop` app list, libgbinder
  transport, the Redroid backend, and the frontend.

## Open questions

- **InstallApk result:** it returns `()`, as approved. Returning the installed
  package name (`(s path) → s`) would let clients show it. That's an API change,
  so the maintainer decides.
- **Git history:** the old D-Bus identifier is still in history at `e32ce52`
  (added) and `a133c04` (removed). The maintainer handles history rewrites;
  never rewrite or push.
