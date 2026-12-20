# Waydroid integration surface

Every Waydroid interface that the daemon uses or might use. All references point
into `refs/waydroid` at commit `a1a1936` (Waydroid tools **1.6.3**,
`tools/config/__init__.py:15`).

> **Licensing.** Waydroid is GPL-3.0-or-later (`refs/waydroid/LICENSE`), and so
> is waydroid_script. This document records *interface facts*: bus names,
> method signatures, CLI syntax, file paths and binder transaction codes. It
> contains no copied code. The daemon talks to Waydroid only over D-Bus, the
> `waydroid` CLI and the filesystem, and never imports or vendors Waydroid code.

---

## 1. The big picture

Waydroid has **three layers**, and each one is reached a different way:

| Layer | Process / runs as | Bus / transport | What it controls |
|---|---|---|---|
| **Container service** | `waydroid container start`, root, systemd system unit | **System bus** `id.waydro.Container` | LXC container lifecycle, freeze, session record |
| **Session** | `waydroid session start`, **the user**, long-lived foreground process | **Session bus** `id.waydro.Session` | Wayland/Pulse bind-mounts, user services (app→.desktop sync, clipboard, notifications) |
| **Android platform service** | inside Android (`waydroidplatform`) | **Binder** (`/dev/binder`-like node) | props, app list/install/remove/launch, settings, intents |

**Consequence for our design:** app and prop operations are **not on D-Bus**.
Waydroid's own CLI does them over binder through `gbinder`
(`tools/interfaces/IPlatform.py:1,298-324`). We have two options:

* **A. Shell out to the `waydroid` CLI** for app and prop operations. This is
  what milestone 1 does.
* **B. Talk binder directly** through libgbinder (BSD-3) FFI from Rust, using
  the transaction codes in §4. That would be our own implementation of a
  protocol. It gives higher fidelity and no Python startup cost, but it is more
  work. We can swap it in later inside the Waydroid backend without changing
  our API.

Lifecycle and state (status, start, stop, freeze) can use D-Bus natively
through zbus.

---

## 2. D-Bus interfaces

### 2.1 System bus: `id.waydro.Container`

* Bus policy: only root may own the name, and **anyone may call it**
  (`dbus/id.waydro.Container.conf:5-11`).
* D-Bus activation goes through systemd: `waydroid-container.service`
  (`dbus/id.waydro.Container.service:1-5`, `systemd/waydroid-container.service:1-10`).
  **Any method call auto-starts the root container service.** That is not the
  same as starting the LXC container. **Our daemon must never call it blindly:**
  check `org.freedesktop.DBus.NameHasOwner("id.waydro.Container")` first and
  report `stopped` if it is not owned. Use `ListActivatableNames` (does it
  contain `id.waydro.Container`?) to tell "installed but not running" apart from
  "not installed" (→ `unavailable`).
* Errors: methods raise plain Python exceptions, which dbus-python maps to the
  D-Bus error name `org.freedesktop.DBus.Python.<ExceptionClass>` with the
  traceback as the message. Waydroid's own client matches that prefix and takes
  the message's last line (`session_manager.py:101-102`). Not-initialized
  appears as `org.freedesktop.DBus.Python.RuntimeError` with
  `Waydroid is not initialized` on the last line (`container_manager.py:46,53,60`).
  We map that to our `NotInitialized` error.
* The name is claimed at `tools/actions/container_manager.py:122` with
  `do_not_queue`. A second instance logs "already running" and returns (`:123-125`).

#### Object `/ContainerManager`, interface `id.waydro.ContainerManager`
(exported at `container_manager.py:119`)

| Method | In → Out | Ref | Notes |
|---|---|---|---|
| `Start` | `a{ss}` → `()` | `container_manager.py:26-35` | **Only the session process can call this.** Non-root callers must have uid == `session["user_id"]` **and** caller pid == `session["pid"]` (`:30-34`). We never call it. The `waydroid session start` child calls it. |
| `Stop` | `b quit_session` → `()` | `:38-40`, impl `:223-272` | **No auth check.** Stops LXC, net, sensors, unmounts rootfs. If `quit_session`, sends SIGUSR1 to the session pid (`:265-270`). Swallows all errors (`:271-272`). |
| `Freeze` | `()` → `()` | `:43-47`, impl `:282-289` | Calls `lxc-freeze`. Only does anything if the state is RUNNING. |
| `Unfreeze` | `()` → `()` | `:50-54`, impl `:291-296` | Calls `lxc-unfreeze`. |
| `GetSession` | `()` → `a{ss}` | `:57-66` | Returns **`{}` when there is no session**. Otherwise it returns the session dict plus `state` taken from `lxc-info` (`:63`). Raises if not initialized. |

Session dict keys (`a{ss}`, all strings), from `tools/config/__init__.py:57-72`
and `session_manager.py:80,82`:
`user_name, user_id, group_id, host_user, pid, xdg_data_home, xdg_runtime_dir,
wayland_display, pulse_runtime_path, state, lcd_density, background_start,
waydroid_user_state, waydroid_data`.

`state` values come from `lxc-info -sH` (`tools/helpers/lxc.py:401-407`):
`RUNNING`, `FROZEN`, `STOPPED` (plus transient LXC states such as `STARTING`,
`STOPPING`, `FREEZING`). If `lxc-info` fails it falls back to `STOPPED`.

#### Object `/Initializer`, interface `id.waydro.Initializer`
(exported at `container_manager.py:118`, defined in `tools/actions/initializer.py:187-226`)

| Member | Signature | Ref |
|---|---|---|
| `Init` (method) | `a{ss}` → `()` | `initializer.py:195-208`. Polkit action `id.waydro.Initializer.Init` (`dbus/id.waydro.Container.policy`), skipped when the channels are the defaults (`:202-203`) |
| `Cancel` (method) | `()` → `()` | `:210-214` |
| `ProgressChanged` (signal) | `s` | `:216-218` |
| `Finished` (signal) | `()` | `:220-222` |
| `Interrupted` (signal) | `()` | `:224-226` |

Not used in milestone 1. It would be the hook for a "first-run setup" screen.

### 2.2 Session bus: `id.waydro.Session`

* Claimed by `waydroid session start` (`tools/actions/session_manager.py:42`,
  `do_not_queue`). If it is already owned, the new process logs "Session is
  already running" and exits (`:43-47`). **The owner of this name is the
  authoritative "session is up" signal.**
* The process is **long-lived and blocks** until stopped (`:110`, `service()` → `looper.run()` `:31-38`).

#### Object `/SessionManager`, interface `id.waydro.SessionManager`

| Method | In → Out | Ref | Notes |
|---|---|---|---|
| `Stop` | `()` → `()` | `session_manager.py:22-25` | Stops user services, quits the loop, then calls `ContainerManager.Stop(false)`. **This is the right way to stop a session**, whoever started it. |

Session process signal handling (`session_manager.py:86-96`): SIGINT, SIGTERM
and SIGHUP stop the session and the container. SIGUSR1 stops only the session
(the container sends it). **SIGHUP matters:** if we spawn the session tied to
a terminal or process group that goes away, the session dies.

Session start preconditions (`session_manager.py:51-71`):
* It needs `WAYLAND_DISPLAY`, which defaults to `wayland-0`, and the socket
  must exist (`:52-67`).
* It needs `XDG_RUNTIME_DIR` and **must not run under sudo** (`:60-63`).
* `XDG_DATA_HOME`, `PULSE_RUNTIME_PATH`: optional, read at import (`config/__init__.py:63-74`).

→ **The daemon must run as the user, inside the graphical session**: a systemd
`--user` unit that is part of `graphical-session.target`, with the compositor
having imported `WAYLAND_DISPLAY`.

Session failure modes exit with **status 0** when the container isn't
listening (`session_manager.py:97-105`), or **1** for env errors (`:63,67`).

**The clipboard** has had two ways out of Android, and the image decides
which:

* **Images since March 2025: the hwcomposer, as a Wayland client.**
  Android's clipboard goes through a service of the hwcomposer's,
  `vendor.waydroid.clipboard@1.0::IWaydroidClipboard`
  (`hwcomposer/WaydroidClipboard.cpp` in Waydroid's
  `android_hardware_waydroid`, which is not in `refs/`; Android's side is
  the patch "WayDroidClipboard: Switch to vendor.waydroid.clipboard
  service" of 2025-03-19 in `android_vendor_waydroid`, which removes the
  old interface). When an app copies, the hwcomposer makes a
  `wl_data_source` with five text types (`text/plain;charset=utf-8`,
  `UTF8_STRING`, `text/plain`, `TEXT`, `STRING`) and sets it as the
  selection of its `wl_data_device`. When it is told of a selection
  that offers one of those, it reads it at once, and that is what
  Android pastes. It is text only, on the compositor the session was
  started on, and nothing on the host is needed for it. It listens for
  selections only some time after it asked for its data device, so the
  compositor must tell it again when its window gets the keyboard, as
  the protocol has it. waydroid-nvidia's hwcomposer has the same
  service (its 0.4.0, by its symbols).
* **Older images: the session's Python service.** `waydroid session`
  registers the binder service `waydroidclipboard`
  (`session_manager.py:108`, `interfaces/IClipboard.py`), but only where
  its Python can import `pyclip` (`services/clipboard_manager.py:7-12,
  34-40`; Arch's `python-pyclip`), which on Wayland runs wl-clipboard's
  `wl-copy` and `wl-paste` on the session's `WAYLAND_DISPLAY`. Newer
  Waydroid still registers it, and newer images never call it.
  **zx-player does not support this way, and pyclip is no dependency of
  its packages:** on the window's compositor `wl-paste` opens a window
  of its own to get the keyboard, which takes it from the open app
  (seen headless 2026-12-20, with the stand-in daemon). With Qt's own
  global, before the window had its own, it then waited without end
  when nothing was copied; with the window's it answers either way.

→ The window serves `wl_data_device_manager` itself, with the desktop's
clipboard behind it (frontend.md, "The clipboard"). *Seen 2026-12-20 on
the verification machine, in headless sway with the real daemon, system
image of 2026-09-27 and waydroid-nvidia 0.4.0: `lshal` lists
`IWaydroidClipboard/default`; text copied in sway was pasted into
Settings' search field, also when it was copied before Android started;
text copied in that field was sway's clipboard afterwards. pyclip was
not installed, and `service list` had no `waydroidclipboard`.*

### 2.3 What Waydroid does *not* expose on D-Bus

* There is no state-change signal on either bus. The only events are
  name-owner changes. We **poll `GetSession`** (cheap) and watch
  `NameOwnerChanged` for `id.waydro.Session` and `id.waydro.Container`.
* There is no "Android booted / user unlocked" event. That is an internal binder
  callback into the session process (`tools/services/user_manager.py:133-152`,
  via `IUserMonitor`). Only one process can register it, and the session
  already does. See the readiness heuristics in §6.
* No app or prop operations (see §4).

### 2.4 Container state changes that Waydroid makes on its own

The root container service registers the binder service `waydroidhardware`
(`tools/interfaces/IHardware.py:8,71`), started per session at
`container_manager.py:219`. Android calls into it, which means the **container
state can change without any of our calls**:

| Android calls | Waydroid does | Ref | Our edge |
|---|---|---|---|
| `suspend` (txn 3), when the screen-off timeout runs out with no window open (§6.5) | `suspend_action == "stop"` → `session_manager.stop()`; otherwise (default `freeze`, `config/__init__.py:41`) → `container_manager.freeze()` | `services/hardware_manager.py:22-27` | `running → frozen` or `running → stopped` |
| `reboot` (txn 4) | `lxc.stop` + `lxc.start` | `:29-31` | `running → starting → running` (and `Ready` drops) |
| `shutdownRequest` (txn 7) | waits ≤ 30 s for LXC STOPPED, then restarts it (reboot) or calls `container_manager.stop()` | `:43-59` | `running → stopped` |
| `upgrade` (txn 5/6) | stop LXC, replace images, restart | `:33-41` | `running → starting → running` |

So the backend must treat `frozen` and `stopped` as states it *observes*, not
only ones it causes. Waydroid's own CLI unfreezes before app operations
(`app_manager.py:20-21,66`) and re-freezes afterwards only for
install/remove/list and props (`:35-36,57-58,113-114`, `prop.py:19-20,35-36`).
`launch` leaves the container running.

---

## 3. CLI commands

Entry point dispatch: `tools/__init__.py:57-144`. Argument definitions:
`tools/helpers/arguments.py`.

**Global caveats for parsing:**
* Most failures **still exit 0**. Actions catch `DBusException` and only log
  (e.g. `app_manager.py:37-38`, `prop.py:21-22`). The "not initialized" check
  uses a plain `print` (no log prefix, so it arrives as a data line) and
  `return 0` (`tools/__init__.py:52-55`). Only uncaught exceptions give exit 1
  (`:151-169`): they are logged as `ERROR: <exception>`, followed by a
  `See also: …` log line and a printed `--details-to-stdout` hint. **We must
  parse output, not exit codes.**
* Log lines at INFO and above go to **stderr** as `[HH:MM:SS] message`. The
  handler is called `stdout_logger`, but it is a `logging.StreamHandler`
  created without a stream, which means stderr (`tools/helpers/logging.py:11-29,67-71`).
  Data (`app list`, `prop get`, the not-initialized notice) is printed to
  **stdout**. Verified on hardware (§7). Use `-q`/`--quiet` (`arguments.py:156`)
  to suppress the logs when only data output is wanted. But then errors become
  invisible, so we keep logs on and match known error strings on both streams.
* Every invocation is a full Python startup that imports dbus, gi and gbinder.
  Expect about 200–500 ms per call.

| Command | Root? | Ref | Behaviour that matters to us |
|---|---|---|---|
| `waydroid status` | no | `actions/status.py:8-26` | Human-readable. Calls `GetSession`. Prints `Session:\tRUNNING/STOPPED`, `Container:\t<state>`, IP, user, display. **We use D-Bus directly instead.** |
| `waydroid session start` | no (**must not** be root) | `__init__.py:66-68`, `session_manager.py:40-110` | **Blocks for the session's lifetime.** It calls `ContainerManager.Start` itself. |
| `waydroid session stop` | no | `session_manager.py:118-122` | Calls `SessionManager.Stop`. If that fails it falls back to `ContainerManager.Stop(true)`. |
| `waydroid container start\|stop\|restart\|freeze\|unfreeze` | **yes** (`__init__.py:74-75`) | `__init__.py:74-88` | `container start` *is the system service* (blocks). The others are local lxc calls. Use D-Bus `Stop/Freeze/Unfreeze` instead (no root needed). |
| `waydroid app list` | no | `app_manager.py:92-116` | Output per app: `Name: <n>\npackageName: <p>\ncategories:\n\t<cat>…` (`:105-109`). It drops `action`, `launchIntent` and `component*` fields. Unfreezes, then refreezes if frozen. On no session it prints `[..] WayDroid session is stopped`, exit 0. |
| `waydroid app install <apk>` | no | `app_manager.py:14-38` | Copies to the **fixed path** `<waydroid_data>/waydroid_tmp/base.apk`, where `waydroid_data` is computed **from the CLI process's own `XDG_DATA_HOME`** (`app_manager.py:23`, `config/__init__.py:63,71-72`), not from the session. If our env differs from the session's, the APK lands outside the bind-mounted `/data` and the install silently fails. Then `IPlatform.installApp("/data/waydroid_tmp/base.apk")`, then deletes it (`:23-33`). **Concurrent installs race on that file, so the daemon must serialize them.** The result code of `installApp` is not checked (`:28-30`). Only a binder-level exception is logged (`Failed with code: <n>`, `IPlatform.py:136-153`), so **a rejected APK still looks like success** (§6.13). It needs the session name like the other app commands (`:16`, `ipc.py:11-12`). An unreadable source path raises in `shutil.copyfile` (`:27`): exit 1 with `ERROR: [Errno …]`. It unfreezes if it sees FROZEN and freezes again at the end (`:20-21,35-36`). Android's side (`WayDroidService.installApp`, see the remove row) commits a `PackageInstaller` session and returns at once, so the install finishes **after** the CLI returns (about 1 s later in §7). |
| `waydroid app remove <pkg>` | no | `app_manager.py:40-60` | Needs the session name like the other app commands (`:42`). Unfreezes if it sees FROZEN and freezes again at the end (`:45-47,57-58`). `IPlatform.removeApp` returns Android's result, and non-zero is logged as `Failed to uninstall package: <pkg>` (`:51-53`). A binder failure returns nothing, which logs `Failed with code: <n>` or `Sending reply failed` first, then the same line (`IPlatform.py:155-172`). ⚠ **Broken on Android 12+ images.** Android's side is `WayDroidService.removeApp`, added by the lineage-sdk patch [`0001-sdk-Introduce-WayDroid-Service.patch`](https://github.com/waydroid/android_vendor_waydroid/blob/lineage-20/waydroid-patches/base-patches-33/lineage-sdk/0001-sdk-Introduce-WayDroid-Service.patch) (`android_vendor_waydroid`, branch `lineage-20`; interface facts only). It calls `setInstallerPackageName(pkg, "android")`, which throws `IllegalArgumentException` for an unknown package. Then it creates the result `PendingIntent` with `FLAG_UPDATE_CURRENT` alone. Android 12 and later reject that with `IllegalArgumentException` unless `FLAG_IMMUTABLE` or `FLAG_MUTABLE` is set (`installApp` sets `FLAG_IMMUTABLE`). Only then would it call `PackageInstaller.uninstall`, asynchronously, and return 0. On the Android 13 verification image, every call logged `Failed with code: -3` (an `IllegalArgumentException`) then `Failed to uninstall package: <pkg>`, exited 0 and removed nothing, for unknown and installed packages alike (§7). **Proven on 2026-11-28** by calling `removeApp` through binder from `adb shell` (`service call waydroidplatform 6 s16 <pkg>`): an installed package gets the `PendingIntent` `IllegalArgumentException` at `WayDroidService$5.removeApp(WayDroidService.java:577)`, an unknown one `Unknown target package` (§7). The `dev/lineage-23.2` branch (`base-patches-36`) has the same code. Reported upstream as [android_vendor_waydroid#64](https://github.com/waydroid/android_vendor_waydroid/issues/64), with the one-flag fix. **Not used since 2026-11-29:** `RemoveApp` goes through Android's own uninstall dialog instead (§6.15). |
| `waydroid app launch <pkg>` | no | `app_manager.py:62-90` | Sets `waydroid.active_apps`, `launchApp`, and `policy_control` (immersive mode depends on `persist.waydroid.multi_windows`). ⚠ **If no session is running, the CLI process *becomes* the session** (`maybeLaunchLater`, `:70-72`, `background=False`) and blocks forever. The daemon must make sure the session is up before calling it. In that fallback it logs `Starting waydroid session`, claims `id.waydro.Session` (`session_manager.py:42`), and then checks the Wayland socket, exiting 1 if it is missing (`:57-67`), **before** it calls `ContainerManager.Start` (`:98`). The CLI's own `WAYLAND_DISPLAY` is read only for that (`config/__init__.py:65`). It always calls `Unfreeze` itself (`:66`). Nothing is reported for an unknown package unless Android's `launchApp` raises (`Failed with code: <n>`, `IPlatform.py:174-186`). |
| `waydroid app intent <action> <uri>` | no | `app_manager.py:134-153` | Same "becomes the session" hazard, and it always calls `Unfreeze` itself (`:66`). Android's side (`WayDroidService.launchIntent`, same lineage-sdk patch as `removeApp` above) builds `Intent(action, Uri.parse(uri))` with `FLAG_ACTIVITY_NEW_TASK` (no extras), starts it from system_server's own context, so Android records **uid 1000 as the caller** whatever the host uid, and returns the package that resolves it. The CLI then sets `waydroid.active_apps` to that package (`:138-142`) and prints nothing. `android.intent.action.DELETE package:<pkg>` opens **Android's own uninstall dialog**, which removes apps on Android 13 where `app remove` can't. But the dialog gets a Wayland window only when an opaque app task lies beneath it (§6.15). |
| `waydroid prop get <key>` | no | `actions/prop.py:6-22` | Prints the value, or nothing if empty. Runtime prop through binder. ⚠ **If the container is frozen, it unfreezes and re-freezes it** (`:11-13,19-20`). Polling it while frozen would thaw Android on every poll. |
| `waydroid prop set <key> <value>` | no | `actions/prop.py:24-38` | Runtime only. Lost on restart unless the key is `persist.*`. |
| `waydroid show-full-ui` | no | `app_manager.py:118-132` | Full Android UI. Same "becomes session" hazard. |
| `waydroid shell [-- cmd]`, `logcat` | **yes** | `__init__.py:111-116`, `lxc.py:474-543` | `lxc-attach`. Out of scope (needs root). |
| `waydroid adb connect\|disconnect` | no | `helpers/net.py:10-38` | Needs host `adb`. Uses the IP from the dnsmasq lease file. |
| `waydroid init`, `upgrade` | **yes** | `__init__.py:57-65` | `init --client` uses the D-Bus initializer (`initializer.py:312+`). `upgrade -o` regenerates the LXC config and `waydroid_base.prop` (applies `[properties]`). |

Binder blocking hazard: `IPlatform.get_service` retries **1000 × 1 s** while
`waydroidplatform` isn't registered yet, i.e. while Android is booting
(`tools/interfaces/IPlatform.py:311-322`). It also waits up to 60 s for the
service manager (`:305-309,327-336`). **Every CLI call we make needs a timeout.**

---

## 4. Binder: `waydroidplatform` (reference for option B)

* Service name `waydroidplatform`, interface token `lineageos.waydroid.IPlatform`
  (`IPlatform.py:9-10`).
* Binder device and protocol come from `waydroid.cfg`: `binder`, `vndbinder`,
  `hwbinder`, `binder_protocol`, `service_manager_protocol`
  (`tools/helpers/drivers.py:169-176`, written at `initializer.py:52-54`).
* The container service chmods binder nodes to `666` on start
  (`container_manager.py:146-150`), so an unprivileged user can transact.

| Code | Method | Args → Reply | Ref |
|---|---|---|---|
| 1 | `getprop` | `(s16 key, s16 default)` → `s16` | `IPlatform.py:30-48` |
| 2 | `setprop` | `(s16, s16)` → — | `:50-67` |
| 3 | `getAppsInfo` | `()` → `i32 n, n×[i32 has_value, AppInfo]` | `:69-101` |
| 4 | `getAppInfo` | `(s16 pkg)` → `[i32 has_value, AppInfo]` | `:103-134` |
| 5 | `installApp` | `(s16 path_in_android)` → `i32` | `:136-153` |
| 6 | `removeApp` | `(s16 pkg)` → `i32` | `:155-172` |
| 7 | `launchApp` | `(s16 pkg)` → — | `:174-186` |
| 8 | `getAppName` | `(s16 pkg)` → `s16` | `:207-224` |
| 9–12 | `settingsPut/GetString/Int` | … | `:226-296` |
| 13 | `launchIntent` | `(s16 action, s16 uri)` → `s16 pkg` | `:188-205` |

`AppInfo` field order: `name, packageName, action, launchIntent,
componentPackageName, componentClassName` (all `s16`), then `i32 n` and
`n × s16 categories` (`IPlatform.py:85-96`). Every reply starts with an `i32`
exception code (0 means OK).

---

## 5. Files and paths

### System (root-owned, normally world-readable)

| Path | Ref | Use |
|---|---|---|
| `/var/lib/waydroid/` (work dir) | `config/__init__.py:33` | |
| `/var/lib/waydroid/waydroid.cfg` | `tools/__init__.py:20`, keys `config/__init__.py:19-26`, binder keys `drivers.py:171-176` | INI. `[waydroid]`: `arch, images_path, vendor_type, system_datetime, vendor_datetime, suspend_action, mount_overlays, auto_adb, binder, vndbinder, hwbinder, binder_protocol, service_manager_protocol, system_ota, vendor_ota`. `[properties]`: persistent prop overrides (`load.py:29-30`, applied in `lxc.py:361-367`). |
| `/var/lib/waydroid/rootfs/` | `config/__init__.py:48` | **Initialized** == `waydroid.cfg` is a file **and** `rootfs/` is a dir (`initializer.py:19-20`). |
| `/var/lib/waydroid/waydroid_base.prop` | `lxc.py:369` | Generated props, read-only for us. |
| `/var/lib/waydroid/lxc/waydroid/{config,config_nodes,config_session}` | `lxc.py:144,176-184,216-221` | LXC config (`-P /var/lib/waydroid/lxc -n waydroid`, `lxc.py:402`). |
| `/var/lib/waydroid/waydroid.log` | `tools/__init__.py:21`, `logging.py:74-80` | Container service log. Useful for "show logs". |
| `/var/lib/waydroid/images/` | `config/__init__.py:47` | Default images path. |
| `/etc/waydroid-extra/images`, `/usr/share/waydroid-extra/images` | `config/__init__.py:37-40` | Preinstalled images. |
| `/usr/share/waydroid-extra/channels.cfg` | `config/__init__.py:77` | OTA channels. |
| `/var/lib/misc/dnsmasq.waydroid0.leases` | `helpers/net.py:43` | Container IP (first IPv4 in the file). |
| `/var/lib/waydroid/overlay/system/…` | ours, §6.19 | An ARM translation layer's files, copied in and removed by the daemon as root (`pkexec`), with its properties in `waydroid.cfg`'s `[properties]`. |
| `/etc/systemd/system/waydroid-container.service.d/zx-player-quic.conf` | ours, §6.18 | Written and removed by the daemon as root (`pkexec`): blocks QUIC for Android whenever the container service starts. Its first line marks it as ours. |

### Per-user (session's `xdg_data_home`, default `~/.local/share`)

These paths belong to **whoever started the session**, with that process's
environment. The daemon reads the roots from the `GetSession()` dict
(`xdg_data_home`, `waydroid_user_state`, `waydroid_data`; see §2.1) and **never
from its own environment**. An adopted session may have been started with a
different `XDG_DATA_HOME`.

| Path | Ref | Use |
|---|---|---|
| `<xdg_data_home>/waydroid/` (= `waydroid_user_state`) | `config/__init__.py:71` | User state. |
| `<waydroid_data>` (default `<xdg_data_home>/waydroid/data`) | `config/__init__.py:72`, bind-mounted as Android `/data` (`lxc.py:213-214`) | |
| `<waydroid_data>/icons/<pkg>.png` | `user_manager.py:22,120` | **App icons**, so the frontend can show them without binder. |
| `<waydroid_data>/waydroid_tmp/base.apk` | `app_manager.py:23-33` | APK install staging (fixed name). |
| `<xdg_data_home>/applications/waydroid.<pkg>.desktop` | `user_manager.py:18,99,117-131` | Created for every app with category `android.intent.category.LAUNCHER`. Synced on user unlock (`:133-152`, which also deletes stale ones) and on package changes (`:154-162`): Android reports `PACKAGE_ADDED` (0), `PACKAGE_REMOVED` (1) and `PACKAGE_UPDATED` (2) (`IUserMonitor.py:13-15`). Added/updated launcher apps get the file rewritten (`GLib.KeyFile.save_to_file`, so a new mtime; GLib writes a temporary `<file>.XXXXXX` and renames it over the entry). Removed apps and apps without a launcher category lose it (`:107-110,158-159`). `NoDisplay=true` for a hardcoded list of system apps (`:24-40,124-125`). The session creates the directory only after `ContainerManager.Start` returned (`session_manager.py:98,107`, `user_manager.py:18-19`). **This is a usable offline app list and an inotify-able change signal** (§6.14). |

---

## 6. Design consequences (decisions for the daemon)

1. **"Container start/stop" isn't a real user-level operation.** The LXC
   container only starts through a session's `ContainerManager.Start`, and that
   call checks the caller's pid (§2.1). So our API exposes **session
   start/stop** as the main verbs, plus `Freeze`/`Unfreeze`.

2. **The daemon is a systemd user service in the graphical session**
   (`PartOf=graphical-session.target`). It needs `WAYLAND_DISPLAY` and
   `XDG_RUNTIME_DIR` to hand to the session, and if they are missing it reports
   that in `LastError` instead of letting the session exit 0 (§2.2).

3. **The session runs as a systemd transient user unit, not as our child.** A
   child of the daemon's unit would sit in the daemon's cgroup and get killed on
   every daemon restart. Instead:
   * Spawn it with `org.freedesktop.systemd1.Manager.StartTransientUnit` on the
     **user** manager (session bus, `/org/freedesktop/systemd1`), as unit
     `zx-waydroid-session.service`, mode `fail`.
   * Call `ResetFailedUnit` first, so a previous failed run doesn't block the
     name. Keep the default `CollectMode=inactive`: a failed unit then stays
     loaded, so its `Result` can be read for `LastError`. A cleanly exited unit
     is garbage-collected (seen as "absent").
   * Properties: `ExecStart=<abs path to waydroid> session start`,
     `Description`, and an explicit `Environment` with `WAYLAND_DISPLAY`,
     `XDG_RUNTIME_DIR`, `XDG_DATA_HOME` and `PULSE_RUNTIME_PATH` taken from the
     daemon's env. Waydroid reads these at import (`config/__init__.py:63-66`),
     and the user manager's env may lack them.
   * stdout/stderr go to the journal (the unit default). Logs:
     `journalctl --user -u zx-waydroid-session`.
   * Liveness is the **unit's `ActiveState` combined with the `id.waydro.Session`
     owner**:

     | unit | `id.waydro.Session` owner | state |
     |---|---|---|
     | activating/active | none | `starting` |
     | active | owned | `running`/`frozen` (taken from `GetSession`) |
     | absent/inactive | owned | `running`/`frozen`, **adopted** external session |
     | failed | none | `stopped`, with `LastError` from the unit's `Result` |
     | absent/inactive | none | `stopped` |

   * Stop: `id.waydro.SessionManager.Stop` (works for adopted sessions too).
     Fallback when the unit is ours: `StopUnit`. Its SIGTERM runs the session's
     own stop handler, which also stops the container (`session_manager.py:86-88,95`).

4. **Never wake the root container service by accident.** Before any
   `id.waydro.Container` call, check `NameHasOwner`. If the name is not owned,
   the state is `stopped` (or `unavailable` if the name is not in
   `ListActivatableNames`). Map the `org.freedesktop.DBus.Python.RuntimeError`
   "Waydroid is not initialized" error to `NotInitialized` (§2.1). The
   initialized check via `/var/lib/waydroid/{waydroid.cfg,rootfs}` stays as a
   cheap pre-check.

5. **Waydroid changes state on its own** (§2.4). Android-initiated suspend
   gives `running → frozen` (or `→ stopped` with `suspend_action=stop`). Reboot,
   upgrade and shutdown requests give `running → starting/stopped`. The
   backend observes these: name-owner changes trigger an immediate re-check,
   and otherwise `GetSession` is polled (only while the name is owned).
   `LaunchApp`, `InstallApk` and `RemoveApp` **call `Unfreeze` first** when the
   state is `frozen`, instead of relying on the CLI's own unfreeze/refreeze
   dance. Like `ListApps`, they then wait for `Ready`. Android may re-suspend
   while they wait, so they unfreeze again (at most 3 times). This is
   `daemon/src/waydroid/apps.rs`.
   * **When Android suspends.** Waydroid's power patch replaces Android's doze:
     when the user-activity timeout runs out (`screen_off_timeout`, 60 s
     here), `PowerManagerService` calls `IHardware.suspend` only if
     `persist.waydroid.suspend` is on (the default with kernel ≥ 4.9) and
     `waydroid.open_windows` is `0` (android_vendor_waydroid,
     `base-patches-33/frameworks/base/0006-Power-Add-proper-suspender.patch`).
     The hwcomposer sets that property to the number of open windows on every
     change (android_hardware_waydroid, `hwcomposer/wayland-hwc.h`). So
     Android never really sleeps: after boot and after an outside unfreeze,
     `dumpsys power` showed `mWakefulness=Awake`, `mLastSleepTime=0` and the
     display `ON` (§7).
   * **An unfreeze from outside leaves Android awake.** The timeout that led
     to the suspend has already run out (`userActivitySummary=0x4` after the
     unfreeze, `0x1` after boot), and nothing arms a new one before the next
     user activity. So Android doesn't suspend again until a window opens and
     closes. After an operation that opens no window (`InstallApk`, the
     `RemoveApp` of that time, a failed `LaunchApp`) the container stayed
     `running` for as long as we watched (9 and 4 minutes), at about 0.1–0.2 %
     of one core (§7).
   * **So `InstallApk` and `RemoveApp` freeze again** (approved 2026-11-28),
     as Waydroid's CLI does after `install`, `remove` and `list` (§2.4), but
     only when preparing unfroze the container, and only after the change
     and its confirmation are done, whatever the result. They skip it when an
     app was opened meanwhile: a `LaunchApp` overlapped the change (a counter
     goes up when one starts and when it ends), or `waydroid prop get
     waydroid.open_windows` isn't `0` (Android's own condition; an unknown
     count counts as open). They also skip it when the container isn't
     `running` any more. A failed `ContainerManager.Freeze` is only logged.
     `LaunchApp` never freezes again, since it opens a window. `RemoveApp`
     opens App info when no window is open, as is the case when it woke
     Android (§6.15), so in practice it freezes again only after a removal,
     which closes App info.
   * **Limits.** An app launched outside zx-player (from a launcher entry) in
     the moment between the property read and the freeze is frozen with
     Android. A failed `LaunchApp` still leaves Android awake.

6. **Session paths come from `GetSession()`, not from our env.** Icons are at
   `<waydroid_data>/icons`, `.desktop` files at `<xdg_data_home>/applications`.
   CLI calls that stage files (`app install`) run with
   `XDG_DATA_HOME=<session xdg_data_home>`, so Waydroid's own path calculation
   (`app_manager.py:23`) agrees with the bind-mounted `/data`.

7. **Hybrid transport inside the Waydroid backend:** zbus proxies for state and
   lifecycle; the `waydroid` CLI for apps and props in milestone 1 (libgbinder
   possibly later). None of this leaks into our API.

8. **CLI hygiene:**
   * Every invocation runs in **its own process group** with a timeout. On
     timeout, `kill(-pgid, SIGKILL)` (binder wait loops, §3).
   * Never run `app launch/intent` without a live session (it would *become*
     the session). Check that `id.waydro.Session` is owned right before, and
     run them with `WAYLAND_DISPLAY=/dev/null/zx-player-no-session` (a path
     that cannot exist). If the session goes away in between, the CLI's own
     session start then exits at the socket check, before it starts anything
     (§3).
   * Serialize `app install` (fixed staging file), and removals with it, so
     each confirmation sees only its own change and only one uninstall dialog
     is up at a time (§6.13, §6.15).
   * Treat known log strings as errors: `WayDroid session is stopped` and
     `Starting waydroid session` (→ `NotRunning`),
     `Failed to access IPlatform service`, `Waydroid is not initialized`
     (also as an unprefixed data line), `Failed to uninstall package`, and the
     binder failures `Failed with code` and `Sending reply failed`
     (`IPlatform.py`).
   * On exit 1, report the `ERROR: <exception>` log line, not the last line.

9. **Readiness ≠ running.** `Ready` means Android finished booting and the
   user is unlocked. **`frozen` is the normal idle state, not an edge case:**
   Android asks to suspend whenever no app window is open, and with the default
   `suspend_action=freeze` Waydroid freezes the container (§2.4). So a daemon
   that starts or restarts while a session exists will usually find it `frozen`,
   with no last-known `Ready` and no safe way to ask Android (`prop get` would
   thaw it, §3). One task owns `Ready` (`daemon/src/waydroid/readiness.rs`):

   * **Inference, once per session, without touching Android.** It runs when a
     session is first seen `running` or `frozen` with `Ready` unknown: at daemon
     startup, on adopting an external session, or after our own start. If any
     `<xdg_data_home>/applications/waydroid.*.desktop` has an mtime **after the
     session start**, then `Ready = true`. The session rewrites all of them when
     Android reports user unlock (`user_manager.py:133-150`), which happens after
     boot. The session start is the `ActiveEnterTimestamp` of
     `zx-waydroid-session.service` when the session is ours, or the start time
     of the session pid (`GetSession()["pid"]`) from `/proc/<pid>/stat` field 22
     plus `btime` for an adopted session. No evidence (no files, files older than
     the session, or unknown start) means `Ready = false`.
   * **Polling** `waydroid prop get sys.boot_completed` == `1` whenever
     `running && !ready`, whatever caused that state: discovery, adoption,
     `frozen → running`, or the ext reboot/upgrade edges. It is driven by the
     status watch channel, not by `Start`. It is a single task, so polls never
     overlap. Each poll has a 3 s timeout and its process group is killed on
     timeout. It **never polls while `frozen`**.
   * **Inotify hint:** a burst of changes to `waydroid.*.desktop` triggers an
     immediate poll. `Notify` coalesces the burst into one poll, and it is
     ignored while `frozen`. The same watcher drives `AppsChanged` (§6.14).
   * **Lifetime:** `Ready` survives `running ↔ frozen` within one session
     (session pid + start time). It drops when the state leaves
     `running`/`frozen` or the session changes.
   * **Known limit:** inference runs only once per session. After an Android
     reboot or upgrade (same session, old `.desktop` mtimes) `Ready` comes back
     only through polling. However, if the *daemon* restarts while Android is
     rebooting inside a session that had already unlocked once, the
     inference sees the old unlock and reports `Ready` early.

10. **GPU info is runtime state.** Waydroid writes `ro.hardware.egl` and
    `ro.hardware.vulkan` into `waydroid_base.prop` only when it detects a usable
    DRM render node (`lxc.py:269-312`). Nvidia is explicitly unsupported by
    that detection (`tools/helpers/gpu.py:6`), and with no node it falls back
    to `egl=swiftshader` (`lxc.py:278-285`). Otherwise the image's defaults or
    `[properties]` overrides apply. On the verification machine (Nvidia) the
    result is `egl=angle`, `vulkan=pastel`: software rendering. So the daemon
    asks Android (`prop get`) once per session, when `running && Ready`, and
    never while frozen (§3: `prop get` would thaw it). The classification is
    in `daemon/src/waydroid/gpu.rs` and in `docs/api.md` (`GetStatus`, and
    the `Gpu` property for GUIs).

11. **App list from the launcher entries (F6, approved and built
    2026-11-30 in `daemon/src/waydroid/entries.rs`; frontend.md, "F6").** The launcher entries (§5) outlive the session:
    its user service only quits its loop on stop
    (`user_manager.py:174-181`), and the next unlock deletes the stale ones
    (`:148-150`). So they are the launcher apps as Waydroid last recorded
    them, readable while Android is frozen or off without asking it. An
    entry gives the package in its file name, Android's label (when it was
    written) as `Name`, and `<waydroid_data>/icons/<package>.png` as `Icon`
    (`:94-131`). Stock apps get `NoDisplay=true` (`:24-40,124-125`); the
    frontend shows them all the same. With no session there is no
    `GetSession` dict, but a session's paths follow from its
    `XDG_DATA_HOME`: `xdg_data_home` is that or `~/.local/share`, and
    `waydroid_data` is `<xdg_data_home>/waydroid/data`
    (`config/__init__.py:63,71-72`). A session the daemon starts gets the
    daemon's `XDG_DATA_HOME` (§6.3), so with no session the daemon's
    environment names the entries of the Android it would start. So a new
    method, `ListCachedApps`, reads them, from the daemon's
    `XDG_DATA_HOME` when there is no session; `ListApps` stays the
    authority on every package, launcher or not.

12. **Redroid fit:** Redroid has no Wayland session, no D-Bus and no
    freeze-by-session. It is driven through docker/podman + adb. The `Backend`
    trait therefore talks in generic terms (`start`, `stop`, `status`,
    `list_apps`) with optional capabilities (`freeze`), not in Waydroid's
    session/container split.

13. **Install and removal confirmation.** Waydroid drops Android's install
    result (§3), so `InstallApk` looks for evidence (`daemon/src/waydroid/apps.rs`):
    * The daemon reads the package name from the APK first: the zip's
      `AndroidManifest.xml`, binary XML, the un-namespaced `package` attribute
      of `<manifest>` (`daemon/src/waydroid/apk.rs`, from the public zip and
      Android resource formats). That also rejects non-APKs with
      `InvalidArgument` before anything is queued.
    * Before installing, it lists the apps once to learn whether the package is
      already installed.
    * Afterwards, for up to 30 s: if the package's `.desktop` file changed
      since just before the install (launcher apps, new or updated, §5), it is
      installed. "Changed" means a new inode (GLib renames a new file over the
      entry) or a new mtime, not an mtime later than the install's start: file
      times come from the kernel's coarse clock, which can lag the wall clock,
      so a rewrite within one tick could look older. A package that was not
      installed before counts once it is in `waydroid app list`, which is only
      asked while `running` (never thaw just to read state).
    * **Limits.** A reinstall of a package without a launcher entry leaves no
      evidence, so it is reported as success. If Android suspends before a new
      non-launcher package shows up, the install is reported as unconfirmed
      (`Failed`). An update that removes the launcher entry is reported as
      `Failed`. If `waydroid app install` times out (3 min), Android may still
      be installing, and the next queued install may overwrite the staged
      `base.apk` it is reading.
    * **Google developer verification** (GApps images; press coverage, not
      verified by us): apps from unverified developers are blocked unless the
      user enables "Allow apps from unverified developers" (the "advanced
      flow", with a one-time 24-hour wait). ADB installs are reportedly exempt.
      It is rolling out in a few countries since September 2026, globally from
      January 2027
      ([9to5Google](https://9to5google.com/2026/08/18/google-gradually-rolling-out-androids-advanced-sideloading-ahead-of-developer-verification/),
      [TechRepublic](https://www.techrepublic.com/article/news-google-android-sideloading-24-hour-wait/)).
      It was not active on the verification machine (§7). If it blocks
      `waydroid app install` silently, `InstallApk` reports `Failed` after the
      confirmation, and the hint names Play Protect. An adb-based install path
      would avoid it.
    * **Removal.** Android's uninstall dialog (§6.15) removes the package
      asynchronously after OK, so `RemoveApp` confirms it the same way.
      Before, the package must be in `app list` (otherwise `InvalidArgument`;
      a stale launcher entry doesn't count). Afterwards, if the app had a
      launcher entry and it is gone (the session deletes it on
      `PACKAGE_REMOVED`, §5), or the package is no longer in `app list` (asked
      only while `running`, and only once the dialog has closed), it is removed.
      If Android suspends before a package without an entry leaves the list,
      the removal is reported as unconfirmed (`Failed`). Before 2026-11-29,
      `RemoveApp` called `waydroid app remove`, which fails on Android 12+
      images (§3), reported upstream as
      [android_vendor_waydroid#64](https://github.com/waydroid/android_vendor_waydroid/issues/64).
    * Installs and removals share one queue, so no other change of ours lands
      between a confirmation's before and after.

14. **`AppsChanged`** (`daemon/src/waydroid/apps_changed.rs`). The launcher
    entries (§5) are the only change signal Waydroid offers, so one task
    watches `<xdg_data_home>/applications` (from the `GetSession` dict) with
    inotify: `CREATE`, `CLOSE_WRITE`, `MOVED_TO`, `MOVED_FROM`, `DELETE`.
    * Only names `waydroid.*.desktop` count. GLib's temporary files don't, and
      the rename that replaces an entry carries the entry's name (§5). A queue
      overflow counts as a change.
    * Each change kicks the ready poller at once (§6.9) and starts or extends
      a burst. The counter is bumped, and `AppsChanged` emitted, once nothing
      changed for 300 ms, at most 2 s after the first change of the burst. The
      unlock-time rewrite of every entry (one per boot) gives one signal.
    * `InstallApk` and `RemoveApp` ask for a signal when the package has no
      launcher entry, since then no file changes. For launcher apps the entry
      change already signals it, so a confirmation that came from the list
      doesn't ask again.
    * If the watch can't be set up (the session creates the directory only
      after `ContainerManager.Start`, §5), it is retried every 2 s. It follows
      the session: a new `xdg_data_home` gets a new watch, no session means no
      watch.
    * **Limits.** Apps without a launcher entry that change outside zx-player
      (an app store inside Android, the `waydroid` CLI) go unseen. One change
      gives more than one signal if its entry writes are more than 300 ms
      apart, or if a burst lasts over 2 s.
    * Verified on hardware (§7): one signal per boot, one per install (also
      for a plain `waydroid app install` and an app updated inside Android),
      none while idle or on stop.

15. **Android's uninstall dialog, and which Android windows Waydroid shows.**
    The way around the broken `removeApp` (§3) is the dialog Android itself
    uses. Facts from android_hardware_waydroid (`lineage-20` at `a575cfc`),
    android_vendor_waydroid (`lineage-20` at `4dced17`) and AOSP's
    PackageInstaller (`android13-release`), interface facts only, verified in §7:
    * **The dialog.** `DELETE package:<pkg>` (`waydroid app intent`, §3)
      starts `com.android.packageinstaller/.UninstallerActivity` in a new
      task. It finishes at once, with no UI, unless the caller's uid has a
      package, is allowed the `REQUEST_DELETE_PACKAGES` app op and, if it
      targets Android 9+, holds that permission or `DELETE_PACKAGES`. Through
      Waydroid the caller is uid 1000 (§3), so it always shows "Do you want
      to uninstall this app?" with Cancel and OK (an error dialog if the
      package is unknown). On OK the installer calls
      `PackageInstaller.uninstall` itself, with a `FLAG_MUTABLE` result
      intent, so it works on Android 12+. On Cancel, BACK, or anything
      covering it, it finishes: the activity is translucent, `noHistory` and
      excluded from recents. Nothing reports the outcome to an intent started
      this way (no result, no callback extra).
    * **Windows.** The hwcomposer names every layer after its task,
      `TID:<task>#<package>/<activity>#<n>` (`hwcomposer/modes/waydroid_mode.cpp:89-115`).
      With `persist.waydroid.multi_windows` off (the default), it picks a mode
      per frame from `waydroid.active_apps` (`hwcomposer.cpp:139-184`): `none`
      shows nothing, `Waydroid` the full UI, any other value (the CLI sets the
      launched or resolved package) single-window mode. In single-window mode
      only the **bottom-most visible task** gets a window, with app id
      `waydroid.<package>`, and the whole composed screen is drawn into it
      (`modes/single-window.cpp:31-45,52-100`, `wayland-hwc.cpp:415-427`). If
      that task belongs to a blacklisted app (`com.android.launcher3`,
      Settings' `FallbackHome`, two TV launchers, plus the packages in
      `waydroid.blacklist_apps`, `hwcomposer.cpp:739-748`), **every window
      is closed** (`single-window.cpp:56-60`). Other windows stay open, showing
      their last frame, even after their task has ended, until that happens or
      the user closes them, which removes the task (`wayland-hwc.cpp:233-262`).
      Multi-window mode gives every task its own window and closes the ones
      whose layers are gone (`modes/multi-window.cpp:76-94`).
      `waydroid.open_windows` counts these windows (§6.5).
    * **So the dialog alone gets no window.** It is translucent, so with no
      app open the launcher's task stays visible beneath it and is the
      bottom-most task: no window, while Android has the dialog resumed and
      focused. That explains the 2026-11-27 observation (§7), and the freeze
      had nothing to do with it. The dialog shows inside the window of an
      opaque, non-blacklisted task beneath it: an app that is open (it then
      appears in that app's window, wherever that is), or App info, opened by
      `waydroid app intent android.settings.APPLICATION_DETAILS_SETTINGS
      package:<pkg>` just before (its own window, `waydroid.com.android.settings`).
      App info closes itself once the package is gone and stays after a
      Cancel. Over another app, its window stays behind once App info has
      closed, showing App info's last frame (the rule above, as for any app
      opened over another): after an OK, where App info closed itself, and
      after BACK following a Cancel. One more window per removal, until the
      launcher comes on top or the user closes them (2026-11-30, §7).
      `waydroid.open_windows` counts them, but they never keep Android awake
      on their own: once no app is left on top, the launcher is, and that
      closes them.
    * **The host can see whether the dialog is up**, without asking Android:
      the process hosting it has `/proc/<pid>/oom_score_adj` `0` (Android's
      foreground app) while the dialog is the top activity, and is back to a
      cached value (`905`) within a third of a second after it closed. On the
      GApps image that process is `com.google.android.packageinstaller` (uid
      10064), although the activity's package is `com.android.packageinstaller`.
      This relies on Android's OOM-adjustment policy, and on `/proc` showing
      other users' processes (no `hidepid`).
    * **So `RemoveApp`** (approved 2026-11-29; `daemon/src/waydroid/apps.rs`,
      `procs.rs`) first reads `waydroid.open_windows` (`waydroid prop get`;
      Android is awake by then). With an app window open, it asks for the
      dialog alone, which shows inside that window and leaves no window behind
      (since 2026-11-30). Otherwise, also when the count is unknown, it opens
      App info, waits 1.5 s so that Settings' second start of it (two-pane
      layout) can't cover the dialog and close it, then asks for the dialog.
      Either way it then **waits for the user's answer**. It looks at the
      installer's process every 0.5 s: the dialog must come up within 10 s
      (`Failed` otherwise), and be answered within 5 min (`Timeout` otherwise,
      with the dialog left up). Once it has closed, the removal must show
      within 5 s (§6.13: deleted launcher entry, or gone from `app list`),
      otherwise `Cancelled`. Where no installer process can be seen at all,
      only a removal ends the wait, so a Cancel ends in `Timeout`. `remove` is
      back in `Capabilities`.
    * **Limits.** App info stays open after a Cancel. With an app window open,
      the dialog appears in that window wherever it is, e.g. on another
      workspace, out of the user's sight. Removing the very app the dialog
      shows over, while another app is open beneath it, leaves the removed
      app's window behind, showing its last frame. With a translucent
      activity of that app on top (its notification prompt), a second
      window named after the package installer stays too (both seen on
      2026-11-30, §7). `Cancelled` also
      covers an OK that leaves the package installed: Android can't remove a
      system app, and for an updated one it only removes the updates. Closing
      the window the dialog is in while it is up (or just before) would leave
      the dialog without a window (the launcher is beneath it again; by the
      rules above, not tested), so the call would end in `Timeout`. Anything
      else that makes the installer Android's foreground app (its install UI)
      counts as the dialog. In multi-window mode the dialog would get a window
      of its own (untested).

16. **Android's display and input, for a compositor of our own** (proposed
    F7 and F8, frontend.md). What a Wayland compositor inside zx-player's
    window would get. Facts from `refs/waydroid` and android_hardware_waydroid
    (`lineage-20` at `a575cfc`, `hwcomposer/`), interface facts only,
    checked by the spike F7a on 2026-12-01 (§7) except where it says not:
    * **Which compositor.** The session takes `WAYLAND_DISPLAY` and
      `XDG_RUNTIME_DIR` from its environment (`config/__init__.py:64-65`; an
      absolute `WAYLAND_DISPLAY` is a path) and doesn't start without that
      socket (`session_manager.py:51-67`). The container bind-mounts the
      socket file, its realpath, as `/run/xdg/wayland-0` when it starts
      (`lxc.py:202-206`, `config/__init__.py:44-45`), and only if the user
      owns it (`lxc.py:188-193`). So Android draws to the compositor that
      served that socket when the container started. One that comes later
      on the same path isn't seen: the mount holds the old socket.
    * **No compositor, no display.** The hwcomposer connects once
      (`wayland-hwc.cpp:2109`). When the connection dies, it logs why, adds
      it to `/data/waydroid_hwc_wayland_error.txt` (`<waydroid_data>/` on
      the host) and aborts (`:2057-2091`). Restarted, it can only reach the
      same dead socket. So the compositor must outlive the session.
    * **What it binds** (`registry_handle_global`, `:1892-1975`):
      `wl_compositor`, `wl_subcompositor`, `xdg_wm_base` (or `wl_shell`),
      `wl_seat`, `wl_shm`, `wl_output`, and where offered `wp_presentation`,
      `wp_viewporter`, `zwp_linux_dmabuf_v1` (gralloc `gbm` or `cros`) or
      `android_wlegl` (Halium), `zwp_tablet_manager_v2`,
      `zwp_pointer_constraints_v1`, `zwp_relative_pointer_manager_v1`,
      `zwp_idle_inhibit_manager_v1`, `wp_fractional_scale_manager_v1`,
      `wl_data_device_manager` (the clipboard), `gtk_shell1` and
      `mir_shell_v1`. Buffers are `wl_shm` with `ro.hardware.gralloc=default`,
      as on the verification machine, and dmabufs with `gbm` or `cros`
      (`:1939-1947,1997-2006`).
    * **GPU buffers without dmabufs.** With gralloc `gbm` or `cros` but no
      `zwp_linux_dmabuf_v1` (version 3 or later) offered, the hwcomposer
      still works, through `wl_shm` (`gralloc_handler.cpp:317-327`): every
      frame, a worker thread reads each layer back from the GPU with EGL
      (`glReadPixels`, `egl-tools.cpp:94-116`, the thread from
      `hwcomposer.cpp:817`) into a memfd, which the compositor uploads
      again. With dmabufs it binds version 3 and makes each buffer with
      `create_immed`. A failed import ends it either way: a `failed` event
      aborts it (`gralloc_handler.cpp:104-108`), and a compositor may
      answer `create_immed` with a protocol error instead, as Qt's does,
      which ends the connection. zx-player offers dmabufs since 2026-12-02
      (frontend.md, "GPU buffers").
    * **Input.** `wl_touch` becomes Android's touchscreen: multi-touch with
      slots, up to 10 points (`MAX_TOUCHPOINTS`, `wayland-hwc.h:89`), at the
      surface position, scaled and moved by the surface's place on Android's
      screen (`wayland-hwc.cpp:1133-1178`). `wl_pointer` becomes a mouse and
      `wl_keyboard` a keyboard. Each goes as evdev events into a pipe that
      Android reads (`ensure_pipe`, `:721`). So a compositor can give
      Android touches of its own making, from the mouse or from keys.
    * **Size.** Android's screen takes the size of the first `xdg_toplevel`
      configure, unless `persist.waydroid.width` and `height` are set
      (`:138-156,509-585`). That is the boot window's ("Waydroid", closed
      again at once), before any app's. A later configure of another size
      re-plugs Android's display at that size (`do_hotplug`,
      `:174-199,202-227`): new `waydroid.display_width` and `height`, the
      touch pipe made anew, and a hotplug for SurfaceFlinger. One of the
      same size changes nothing. The density is `ro.sf.lcd_density`, or
      180 × the output's scale (`:158-171`).
      **Not with waydroid-nvidia's hwcomposer** as installed here: it
      changes the properties and the touch pipe but sends Android no
      reconnect, so Android keeps its size (§7, 2026-12-03).
    * **Windows** follow §6.15: in single-window mode (the default) the
      composed screen goes into a toplevel for the bottom-most visible task,
      app id `waydroid.<package>`, and every window closes when the launcher
      comes on top. A compositor's `close` on a toplevel removes that task
      (`:233-262`), which closes the app.
    * **Keyboard focus.** As the keyboard enters a window, the hwcomposer
      asks Android to focus its task (`setFocusedTask`, `:797-830`), and
      Android drops keys while it has no focused window. An enter as the
      toplevel appears, before Android's window exists, leaves it without
      one; an enter once the window shows content works (§7, F7's
      window).

17. **Android's images** (`daemon/src/waydroid/images.rs`; the API's
    `GetImages`, `CheckImages`, `ChangeImages`, approved 2026-12-02;
    frontend.md, F9).
    * **Where they are recorded.** `waydroid.cfg`'s `[waydroid]`:
      `system_ota` and `vendor_ota`, the channel files the images came
      from (`<system_channel>/<rom_type>/waydroid_<arch>/<system_type>.json`
      and `<vendor_channel>/waydroid_<arch>/<vendor_type>.json`,
      `initializer.py:102-118`), `system_datetime` and `vendor_datetime`, the
      builds installed (`images.py:36-50,64-78`), and `images_path`. Images in
      `/etc/waydroid-extra/images` or `/usr/share/waydroid-extra/images` come
      with the system's packages, and Waydroid never downloads over them
      (`system_ota = None`, `initializer.py:56-86`,
      `config/__init__.py:37-40`). The file is world-readable, so the daemon
      reads it directly.
    * **What the channels offer.** A channel file is JSON, `{"response":
      [...]}`, one entry per build with `datetime`, `filename`, `id` (its
      sha256), `romtype`, `size`, `url` and `version` (`images.py:32-46`).
      Checked on 2026-12-02: `ota.waydro.id` offers only LineageOS 20.0
      (Android 13), as `VANILLA` and `GAPPS` (`FOSS.json` lists nothing), a
      `MAINLINE` vendor image, and no `bliss` ROM. Waydroid installs the first
      listed build newer than the installed one (`images.py:36-38`), so an
      older build can't be chosen. Other Android versions exist only on
      third-party servers.
    * **How Waydroid changes them.** `id.waydro.Initializer.Init(a{ss})` with
      `system_channel`, `vendor_channel` and `system_type` (§2.1) runs
      `waydroid init -f` as root in a child process
      (`initializer.py:275-309`). It stops the container if it runs, downloads
      and checks each image newer than the installed one, writes the LXC
      config and `waydroid_base.prop` again, and starts the container again
      for the session it stopped (`initializer.py:135-185`). Its log lines and
      download progress (`\r[Downloading] <done> MB/<total> MB …`, every 2 s,
      in 10⁶ bytes, `http.py:32-33,89-90`) come as `ProgressChanged(s)`, then
      `Finished` or `Interrupted`; `Cancel` kills the child. Anyone may call
      `Init` with the default channels (`channels.cfg`'s, else
      `ota.waydro.id`); other channels need polkit's
      `id.waydro.Initializer.Init` (`auth_admin_keep`), which Waydroid asks for
      the caller's process (`initializer.py:195-243`). Android's apps and data
      live in the user data, not in the images, so they stay.
    * **The daemon's choices.** It stops the session itself first, instead of
      letting `init` start the container again under a session whose window
      may be gone, and doesn't start Android again afterwards. `Start` gives
      `Busy` meanwhile. `Init` may D-Bus-activate the container service: the
      one deliberate exception to §6.4, as it only runs when the user asked
      for a change. It follows `NameOwnerChanged` of `id.waydro.Container`, so
      a crashed service ends the change. It reads the channels with `curl`,
      so it needs no TLS library of its own.
    * **waydroid-nvidia** (github.com/Shiro836/waydroid-nvidia, which
      Bazzite's Nvidia images ship): a Waydroid build whose vendor image has
      Nvidia drivers. Its root tool `waydroid-nvidia-setup` takes `--mode
      nvidia-prolapse|glibc-shim|venus`, `--native-gl on|off` and
      `--restore-official-vendor`, and keeps its state in `waydroid.cfg`
      (`nvidia_driver_mode`, `nvidia_native_gl`, its `waydroid/README.md`).
      `waydroid init` puts Waydroid's own vendor image back, and the container
      then refuses to start until the setup has run again, so after a system
      change the daemon runs the setup again. A system change also takes
      Waydroid's default vendor channel, as the project's own instructions do,
      not its channel, which would ask for a password once more. The daemon
      runs the setup through `pkexec`, whose password dialog comes from the
      user's polkit agent.
    * **Checked on hardware** (2026-12-02): `GetImages` and `CheckImages`
      against this machine's config and `ota.waydro.id`, `ChangeImages`'
      refusals, and a switch to waydroid-nvidia's glibc-shim mode (0.2.0, on
      driver 620.73.04) from the window: `pkexec` from the daemon's systemd
      user service got its password dialog from the desktop's polkit agent,
      and the setup took 19 s. Its default mode refuses driver 620 for now
      (its issue #41); glibc-shim and venus work there. **Not checked yet:**
      a system image change (the installed images were left alone) and the
      polkit dialog for other channels.
18. **QUIC blocked for Android** (`daemon/src/waydroid/network.rs`; the
    API's `GetNetwork` and `SetQuicBlocked`, asked for on 2026-12-02;
    frontend.md, F9).
    * **Why.** Play Store downloads crawl over QUIC inside Waydroid: Play's
      own QUIC client takes in 64 KiB per connection every half second to a
      second, while Waydroid's network, the host and the servers carry QUIC
      and TCP alike at 24 MB/s or more (§7, "Play Store downloads over
      QUIC"). With UDP port 443 rejected, every QUIC client falls back to
      TCP, and Play then downloaded at 5.6 to 8 MB/s.
    * **What it adds.** An nftables table of ours, `inet zx_player`, with a
      `forward` chain (`type filter hook forward priority -10`) holding one
      rule, `iifname waydroid0 udp dport 443 counter reject`. `waydroid0` is
      the only bridge Waydroid's network script sets up
      (`data/scripts/waydroid-net.sh:7-14`), and Android's traffic to the
      internet is forwarded through it, so the host's own QUIC is untouched.
      At priority −10 the chain comes before Waydroid's own `inet lxc`
      forward chain (priority 0, which accepts the bridge's traffic,
      `waydroid-net.sh:113-120`), and a reject is final.
    * **How it lasts.** A drop-in for Waydroid's container service beside
      any other (waydroid-nvidia's): `ExecStartPost=-nft "<the table's
      commands>"` adds the table whenever the service starts, and
      `ExecStopPost=-nft delete table inet zx_player` removes it when it
      stops. `-` keeps a failing nft from stopping Waydroid, and the
      commands flush the table first, as Waydroid's own do
      (`waydroid-net.sh:113-114`), so a restart never doubles the rule. The
      table can't be read without root, so `GetNetwork`'s `quic_blocked` is
      the drop-in being there and ours (its first line, §5).
    * **How it's written.** One `pkexec /bin/sh -c '<script>' zx-player-quic
      <args>`: the script never changes, and the paths, the drop-in's text
      and nft's commands come as arguments, which the password dialog's
      details show. Blocking runs nft first, then writes the drop-in (a
      `.new` file, then `mv`) and runs `systemctl daemon-reload`, so rules
      nft refuses leave nothing behind. Unblocking removes the drop-in, and
      its directory if nothing else is in it, reloads, and deletes the table.
      Already as asked, nothing runs and no password is asked. pkexec exits
      126 when the dialog was dismissed (`Cancelled`); the dialog and the
      change get 5 min.
    * **Where it can't.** Without systemd as the init system, Waydroid's
      container service as a systemd unit, nftables (`nft`, also looked for
      in `/usr/sbin` and `/sbin`), polkit's `pkexec` or `systemctl`:
      `GetNetwork`'s `reason` says which.
    * **Checked** (2026-12-02): the drop-in's syntax with `systemd-analyze
      verify`, the script end to end against stand-ins for pkexec, nft and
      systemctl (unit tests), and `GetNetwork` against this machine, which
      has everything it needs. Then for real, installed: the maintainer
      turned the switch on in the window; the password dialog came from
      the desktop's polkit agent, and the change took 4 s. The drop-in
      landed beside waydroid-nvidia's, and systemd split its
      `ExecStartPost` into two arguments, nft and the whole rule set, with
      failures ignored (the unit's `ExecStartPost` property on the bus).
      With Android started afterwards, a QUIC download from inside Android
      never got through its handshake (our client, which had connected in
      20 ms and downloaded at 33 MB/s before), while QUIC from the desktop
      ran at 18.9 MB/s and TCP from inside Android at 25 MB/s. **Not
      checked yet:** the drop-in adding the table when the container
      service starts (after a reboot), and a Play download with the block.

19. **ARM translation** (`daemon/src/waydroid/translation.rs`; api.md,
    `GetTranslation` and `SetTranslation`; asked for on 2026-12-03). Most
    Android games ship only ARM code, which an x86_64 Android neither
    installs from a store (the device's ABI list has no ARM) nor runs.
    * **What a layer is.** A native bridge: `libndk_translation` (Google's,
      from ChromeOS) or `libhoudini` (Intel's). Both are proprietary, so
      zx-player ships neither. The daemon downloads the archive
      waydroid_script names for Android 13 (`stuff/ndk.py:10-13`,
      `stuff/houdini.py:11-14`: the GitHub repositories
      `supremegamers/vendor_google_proprietary_ndk_translation-prebuilt` at
      `68734c52…` and `supremegamers/vendor_intel_proprietary_houdini` at
      `2f8f0886…`), only when the user asks, and the window names the
      source first. The archives are pinned by SHA-256, read from them on
      2026-12-03 (their MD5 sums matched waydroid_script's); another
      archive installs nothing.
    * **What installing does**, reimplemented from those facts, not from
      waydroid_script's code:
      1. Android is stopped (the properties are read at boot).
      2. As the user: `curl` downloads the archive into
         `$XDG_CACHE_HOME/zx-player/translation` (kept for the next time),
         `sha256sum` checks it, and `bsdtar` unpacks its `prebuilts`
         directory, which mirrors `/system` (`bin`, `etc`, `lib`, `lib64`).
      3. As root, in one `pkexec sh -c` (one password dialog): every
         layer's files are removed from `/var/lib/waydroid/overlay/system`
         (so switching leaves nothing of the other), the unpacked ones are
         copied in, owned by root (group 2000 and mode 755 under `bin`, as
         Android's own), `waydroid.cfg`'s `[properties]` gets the layer's
         properties, and `waydroid upgrade -o` writes
         `waydroid_base.prop` from it (`tools/actions/upgrader.py`,
         `helpers.lxc.make_base_props`; offline, so no image is fetched).
         Waydroid's overlay lays that directory over the system image
         (`mount_overlays`), which is why it must be on.
    * **The properties.** `ro.product.cpu.abilist` =
      `x86_64,x86,arm64-v8a,armeabi-v7a,armeabi`, `…abilist32` and
      `…abilist64` likewise: this is what Android's package manager and the
      app stores read, so ARM-only apps install and show as compatible.
      `ro.dalvik.vm.native.bridge` names the bridge's library,
      `ro.enable.native.bridge.exec` = 1, `ro.dalvik.vm.isa.arm` = `x86`
      and `…arm64` = `x86_64`. libndk_translation adds
      `ro.vendor.enable.native.bridge.exec`, `…exec64` and
      `ro.ndk_translation.version`. None of them is one waydroid-nvidia
      derives itself and refuses in `[properties]`
      (`nvidia_native.py`, `check_properties`).
    * **Houdini's init file.** The archive's `etc/init/houdini.rc` reads
      the binfmt_misc entries from `/vendor` and waits for a property
      nothing sets, so the daemon writes its own in its place, which
      registers the archive's four entries from `/system/etc/binfmt_misc`
      the way libndk_translation's own init file does.
    * **State.** The installed layer is the one
      `ro.dalvik.vm.native.bridge` names in `waydroid.cfg`, so one
      installed with waydroid_script counts too, and can be removed.
      Android's version comes from the system image itself, without root
      or mounting: `debugfs -R "cat /system/build.prop"` on
      `images_path/system.img` (world-readable ext4; 6 ms here). Only
      Android 13 is supported, the one version the archives were checked
      for. The recommended layer follows `/proc/cpuinfo`'s `vendor_id`:
      libhoudini on Intel, libndk_translation otherwise (waydroid_script's
      README says the same of AMD).
    * **Removing** runs the same root step without a copy: the files and
      the properties go, and `waydroid upgrade -o` runs again.
    * **A failure** after the password leaves what the step had done; the
      next install or removal starts by removing every layer's files, so
      it is repaired by running either again. The password dialog
      dismissed changes nothing.
    * **Checked** with unit tests that run the real `sh`, `bsdtar` and
      `sha256sum` on a made-up archive in temp directories, and by
      unpacking both real archives by hand. **Not checked yet:** an
      install on hardware (it needs the maintainer's password), and so
      whether ARM apps run with waydroid-nvidia's glibc-shim, and whether
      Play offers them without its data cleared.

20. **Android's properties from Settings** (`daemon/src/waydroid/props.rs`;
    api.md, `GetTuning` and `SetTuning`; the roadmap's second foundation,
    approved 2026-12-03). Three things a user wants to set are Android
    properties that are fixed once it boots, so they can't be set with
    `waydroid prop set`: the screen's density, the phone Android says it
    is, and waydroid-nvidia's reconnect on a resize. (Android's
    navigation bar was a fourth for a day, as `qemu.hw.mainkeys`; it
    never took and is done over adb instead, §6.21.)
    * **Where they go.** `[properties]` in `waydroid.cfg`, which
      overrides everything else when Waydroid writes
      `waydroid_base.prop` (`tools/helpers/lxc.py:362-369`), on
      `waydroid upgrade -o` (`tools/actions/upgrader.py:34-70`). Both
      are root's, so a change is one `pkexec sh -c` that writes the
      file through a rename and runs the upgrade, as ARM translation's
      does (§6.19), whose editing of the section this shares: only the
      keys being changed are touched, and every other line stays.
    * **Android is stopped first**, by the daemon. The upgrade would
      stop a running container and start it again with the session it
      had (`upgrader.py:37-45`, `:63-70`), behind the back of the unit
      the session runs in.
    * **Density:** `ro.sf.lcd_density`, 72 to 640, or removed for the
      image's own. The session passes the host's value on only when it
      isn't `0` (`tools/helpers/images.py:153-155`), and the hwcomposer
      otherwise takes 180 times the output's scale (§6.16), so a value
      here decides what Android boots with. A density set at run time
      over adb (§6.25) sits on top of it and wins while it is set.
    * **Device profile:** `ro.product.brand`, `ro.product.manufacturer`
      and `ro.product.model` of one of a few recent phones
      (`props.rs`, `DEVICES`), because games offer their higher
      graphics and frame rate options by the model's name. The code
      name (`ro.product.device`, `ro.product.name`) and the
      fingerprint stay the image's: Google's registration of an
      uncertified device goes by them. Values someone set by hand read
      as `custom`, and a profile replaces them. Settings offers the
      profiles since 2026-12-05 (frontend.md, Display), still without
      one having been set on hardware: see "Not checked yet" below.
    * **Reconnect:** `ro.vendor.composer.safe_primary_reconnect`, which
      waydroid-nvidia's hwcomposer wants before it re-plugs its
      display at a new size (§7, 2026-12-03). Offered where
      `waydroid-nvidia-setup` is installed (`reconnect_known`).
    * **One change at a time,** and not beside ARM translation's, which
      rewrites the same file: either refuses with `Busy` while the
      other runs.
    * **Checked** with unit tests, the root step among them with the
      real `sh` and a stand-in `pkexec` and `waydroid` in a temp
      directory. **Not checked yet, all three on hardware** (each needs
      the maintainer's password): that Android takes the density, that
      `[properties]` wins over the image's own `ro.product.*` (Android
      derives `ro.product.model` from its partitions' values only when
      it isn't set, but nobody tried it here), and what the reconnect
      property does to this image.

21. **adb, the daemon's way into a running Android**
    (`daemon/src/waydroid/adb.rs`; api.md, `GetAdb` and `TestAdb`; the
    roadmap's third foundation, approved 2026-12-03). Waydroid's CLI and
    D-Bus interfaces install one APK, launch, list and set run-time
    properties, and nothing more. Split APKs, files, rotation, the
    density at run time and the location all exist as Android shell
    commands, and `waydroid shell` needs root. adb doesn't: Android's
    adbd listens on the container's address, port 5555, and takes a key
    listed in `misc/adb/adb_keys` under Android's data (§7, 2026-11-28).
    * **A key of the daemon's own:** `zx-player/adbkey` under the
      daemon's data home, made with `adb keygen` on first use. The
      user's `~/.android/adbkey` is never read or made.
    * **Listing it:** its public line is appended to the session's
      `<waydroid_data>/misc/adb/adb_keys` (the path from the session,
      as every session path). Other keys stay; a file that isn't there
      is made readable by everyone, since adbd reads it as Android's
      shell user. The user owns that folder only where their uid is
      Android's system uid, 1000. Elsewhere the write fails and the
      channel is `Unavailable`, with no root step to get around it.
    * **A server of the daemon's own:** `adb -P <port> server
      nodaemon`, in the foreground as the channel's child on a free
      port, with `ADB_VENDOR_KEYS` naming the key and `ADB_MDNS=0`.
      Every call names that port, so the user's adb server on 5037, if
      one runs, is never used, started or killed, and the channel's
      server dies with the channel. (The earlier hand runs ended with
      `adb kill-server` hanging once Android had stopped, STATUS.)
    * **Like the CLI runner** (§6.8): every call has a timeout, its own
      process group, and is killed when dropped.
    * **Only while Android is up:** running, awake and Ready, else
      `NotRunning`. Nothing here starts or thaws it: adbd doesn't
      answer while frozen, and a feature that needs the channel wakes
      Android by its own rules first.
    * **Optional:** `android-tools` is an optional dependency; without
      adb the capability `adb` is missing and what needs it is hidden.
    * **Its first user, `RemoveApp`** (2026-12-03, asked for by the
      maintainer): `pm uninstall <pkg>` as Android's shell user, which
      may delete packages. "Success" ends the call; anything else is
      `Failed` with pm's words. With that, none of §6.15's dialog
      trouble applies (where it shows, App info left open, a window
      left behind). Where the channel can't be opened (no adb, the key
      not listed or not taken, which costs the 15 s it waits for the
      key) the dialog's way runs as before. The client asks the user
      itself when the capability `adb` is there. Seen to work by the
      maintainer on 2026-12-03 (§7).
    * **Drawing touches** (`SetShowTouches`, 2026-12-04): `settings put
      system pointer_location 1` and `show_touches 1`, Android's own
      developer options, to see the fingers an app's controls make.
      Not run against Android yet.
    * **Android's navigation bar** (`SetNavigationBar`, 2026-12-03,
      asked for by the maintainer). Three things as the shell user,
      each live, none needing root (`navbar_commands`): `cmd overlay
      enable-exclusive --category
      com.android.internal.systemui.navbar.gestural` (no buttons),
      `settings --lineage put system navigation_bar_hint 0` (Lineage
      then enables its `navbar.nohint` overlay, whose bar is 0 high)
      and `settings put secure back_gesture_inset_scale_left` and
      `_right` `0` (no Back from the edges). Back: the `threebutton`
      overlay, and the three settings deleted. Android keeps all of it
      in its data, so it is told only when the wish changes or Android
      comes up. Lineage's setting is why this is tied to Waydroid's
      LineageOS images.
    * **Waiting for the server:** the channel waits until its server's
      port takes a TCP connection before the first client call. An adb
      client that finds no server forks one of its own on that port,
      which then aborted against ours (core dumps of adb, 2026-12-03).
    * **Checked** with unit tests against a stand-in `adb` (the key
      made once, listed once beside others, the server's key and port,
      a refused key), and offline with the real adb 37: `keygen`, and a
      `server nodaemon` on a port of its own answering `devices`.
      On hardware on 2026-12-03 (§7): the channel, `RemoveApp` and the
      navigation bar. **Not checked yet:** a machine whose user isn't
      uid 1000.

22. **waydroid-nvidia's venus mode needs a user unit.** With
    `nvidia_driver_mode = venus` in `waydroid.cfg`, Android's graphics
    go through the socket `/run/waydroid-venus/venus.sock`, served by
    the user unit `wd-venus.service`; without it the session exits with
    status 1 at once. Before it starts the session the daemon starts
    that unit when the mode is venus and the socket is missing
    (`StartUnit`, not enabling it), and goes on either way: a unit that
    isn't there fails as the session would have.

23. **App stores to add** (`daemon/src/waydroid/stores.rs`; api.md,
    `ListStores` and `InstallStore`; asked for on 2026-12-04 for the
    image without Google apps, which has no Play Store). Waydroid has
    nothing for this: it is a download, a check, and `waydroid app
    install` (§6.13) on the file.
    * **Which, and from where** (the maintainer's choice, 2026-12-04;
      every address and certificate read that day, and each address's
      APK had the certificate its project publishes):

      | Store | Package | Address | Certificate's SHA-256, and where it is published |
      |---|---|---|---|
      | F-Droid | `org.fdroid.fdroid` | `https://f-droid.org/F-Droid.apk` | `43238d51…a9c9ccab`, f-droid.org/docs/Release_Channels_and_Signing_Keys |
      | Aurora Store | `com.aurora.store` | `https://auroraoss.com/downloads/AuroraStore/Latest/latest.apk` (what auroraoss.com's Downloads page lists as the latest release; the same bytes as GitLab's release 4.8.5 that day) | `4c626157…41aa280f`, the README of gitlab.com/AuroraOSS/AuroraStore |
      | Obtainium | `dev.imranr.obtainium` | `https://github.com/ImranR98/Obtainium/releases/latest/download/app-x86_64-release.apk` (`app-arm64-v8a-release.apk` where `waydroid.cfg`'s `arch` is `arm64`, `app-release.apk` for any other) | `b353601f…6cd57362`, the README of github.com/ImranR98/Obtainium |

      The whole fingerprints are in `stores.rs`. Left out: APKPure and
      Aptoide (STATUS.md, item 10).
    * **The pin is the signing certificate, not the file's checksum,**
      so each project's next release installs without a zx-player
      release, and the addresses can be the projects' "latest" ones.
    * **What the daemon checks, and what Android does.** `apk.rs` reads
      the APK Signing Block and every certificate its v2, v3 and v3.1
      signatures name; the daemon refuses the file unless the package is
      the store's and every one of those certificates has the pinned
      SHA-256 (`sha256sum`). It doesn't verify the signature itself:
      Android's package manager does, against the certificate in the
      file, at every install, and refuses a file whose signature
      doesn't hold. For that to be the same certificate, the block is
      found by Android's own rules (`ApkSigningBlockUtils`: the end
      record nearest the file's end whose comment ends the file, no
      zip64 locator, a central directory that ends at that record, the
      block's magic and its two equal sizes right before it), and a
      file where it isn't found that way is refused, since Android
      would fall back to the v1 signature, which the daemon doesn't
      read. A signer without a certificate, or a second signer with
      another one in any of the schemes, is refused too.
    * **The download:** `curl` with `--proto =https --proto-redir
      =https --fail --location`, 10 minutes and a size limit, into
      `<cache>/zx-player/stores/<id>.apk`, deleted after the install
      however it ends. As the user; nothing here needs root.
    * **Android must be up** (`NotRunning` before anything is
      downloaded): the install is `InstallApk`'s, with its waits and
      its freeze afterwards. One store at a time (`Busy`); the task
      goes on if the caller hangs up.
    * **Installed** is read from the launcher entries (§6.11), so it
      costs nothing and is known while Android is off.
    * **Where a tool is missing** (`curl`, `sha256sum`, found on
      `PATH`), every store's `reason` says so and `InstallStore` is
      `Unavailable`.
    * **Checked** with unit tests (`apk.rs`: signers from v2, v3 and
      v3.1, each of Android's rules for finding the block, truncated
      and corrupted files; `stores.rs`: a signed download passing,
      another signer, a second signer in v3 only, an unsigned file,
      another package, a web page, a failed download, curl's
      arguments), with `cargo test -- --ignored the_real`, which
      downloads all five real files and checks them (passed
      2026-12-04), and on this machine read-only: the development
      daemon on a private bus listed the three with F-Droid installed,
      and refused an install with Android off and an unknown id.
      **Not checked yet:** an install into a running Android through
      `InstallStore`, and anything on an image without Google apps
      (this machine's is GAPPS).

24. **Apps that come as several APKs: XAPK, APKS, APKM, and OBB files**
    (`daemon/src/waydroid/bundle.rs`, `apps.rs`; api.md, `InstallApk`;
    the roadmap's 2.11, built 2026-12-05). `waydroid app install` takes
    one APK (§3), and an app split into a base APK and split APKs must
    go to Android's package manager in one session, so these go in over
    the daemon's adb channel (§6.21). **Nothing in this section has run
    against Android yet**: what is relied on is listed below with how
    far each was checked.
    * **What counts as one.** By content, not by the file's name: a zip
      archive with no `AndroidManifest.xml` of its own and at least one
      `*.apk` at its top level. That is an XAPK (APKPure's), an APKS
      (SAI's) and an unencrypted APKM (APKMirror's) alike, and a plain
      zip of an app's APKs too. Everything else takes `InstallApk`'s
      old way and its old errors. **Not taken:** bundletool's own
      `.apks` sets (`toc.pb`, `splits/`), which hold the splits of
      every device and want bundletool's choice among them (refused
      with those words), and encrypted APKM files (APKMirror's
      older ones), which are no zip archives.
    * **What is read from it.** The APKs at the top level, and the
      expansion files `Android/obb/<package>/<file>` with a valid
      package name and a plain file name (letters, digits, `.`, `_`,
      `-`; no deeper folders). What each APK is comes from its own
      manifest (`apk.rs`): its `package`, and its `split` attribute,
      which a base APK lacks. There must be exactly one base, every
      split must be of its package, and no split twice; otherwise
      `InvalidArgument`. The XAPK's `manifest.json` isn't read at all,
      nor its icon. Expansion files of another package stay in the
      archive.
    * **Nothing in the archive is used as a path.** The daemon's own
      zip reader (the one that reads an APK's manifest; no `bsdtar`,
      so no tool to miss and no patterns in member names) unpacks each
      wanted member into a file it names itself, `0.apk`, `1.apk`,
      `0.obb`, in `<cache>/zx-player/bundles/unpacked`, a directory
      only the user can read. So a member can't land elsewhere, a
      symlink member is only its text, and each file is created new.
      All the same, an archive with any member whose name is absolute
      or has a `..` part, a backslash or a NUL is refused whole
      (`InvalidArgument`), before anything is unpacked.
    * **Limits:** 16384 members, 256 APKs, 16 expansion files, 16 GiB
      unpacked in all, by the sizes the archive's directory states;
      each member must then unpack to exactly its stated size, so
      nothing grows past what was counted. Stored and deflated members
      only, none encrypted. **Checksums aren't compared:** Android
      verifies every APK's signature, but a damaged expansion file
      would go in as it is. The unpacked copy needs the room: the
      archive's size again, roughly.
    * **The directory goes afterwards,** however the install ends (an
      error, a timeout, a caller that hung up), and what a daemon that
      died left there goes before the next one. One at a time, under
      the queue `InstallApk` and `RemoveApp` share.
    * **Order:** the archive's directory is read before anything is
      queued; then, in its turn, `NotRunning` unless a session is up
      (nothing is unpacked for an Android that is off), the unpacking,
      and then `InstallApk`'s own rules: unfreeze, wait for Ready,
      freeze again afterwards if it woke Android (§6.5).
    * **The install:** `adb install-multiple -r <base> <split>…` on the
      channel's own server and serial, within 10 minutes. `-r` so that
      it goes over an installed version as `waydroid app install`
      does. Its answer is Android's, so nothing is confirmed by
      looking (§6.13 doesn't apply): `Success` in adb's output ends it
      well; anything else is `Failed` with adb's last line, which is
      the package manager's `Failure [INSTALL_FAILED_…]`.
      `AppsChanged` is asked for afterwards, since an app without a
      launcher entry writes none.
    * **Which splits.** Android's `ro.product.cpu.abilist` is read
      over the channel. Splits named as bundletool names native code,
      `config.<abi>` or `<module>.config.<abi>` with the ABI spelled
      `arm64_v8a`, `armeabi_v7a`, `x86_64`, `x86` and so on, are
      narrowed to one ABI: the first in Android's list that the
      archive has, as a store would send. With ARM translation
      installed that list goes on with the ARM ABIs after the x86
      ones, so an ARM-only app keeps `arm64_v8a`. Where the archive
      has none of Android's ABIs, or the list can't be read, every
      split goes in and Android decides (it refuses native code it
      can't run). **Splits for screen densities and languages all go
      in:** Android picks among installed resources when the app
      runs, and the density here can be changed in Settings. That
      costs space, not correctness.
    * **Expansion files** follow once the APKs are in: `adb push
      <file> /sdcard/Android/obb/<package>/<name>`, each within 20
      minutes. If one fails the call is `Failed` saying the app is
      installed and which file isn't there; the app stays.
    * **Without adb** (`android-tools` is optional) such a file is
      `Unavailable` with those words, before anything is unpacked; a
      plain APK installs as before. Where the channel can't be opened
      (the key not taken, a user who doesn't own Android's data,
      §6.21), `Unavailable` with the channel's reason. No capability
      of its own: it is `install` with `adb`.
    * **Relied on, and how far it was checked:**

      | What | Checked |
      |---|---|
      | `adb install-multiple [-r] PACKAGE...` and `adb push LOCAL REMOTE` exist with that syntax | adb 37's help text, on this machine |
      | install-multiple prints `Success`, and on a refusal exits non-zero with the package manager's `Failure […]` as its last line | no: from knowledge of adb, not seen |
      | It works over TCP into this image's adbd (adb streams the session; `--no-streaming` would push the files first) | no |
      | Android's shell user may write `/sdcard/Android/obb/<package>/`, adbd makes the folder, and the app can read what is put there | no |
      | bundletool's split names for ABIs | no real archive was read here; the spelling is from knowledge of bundletool |
      | Android installs an app with only its best ABI's split, and with every density and language split | no |
      | The daemon's reader on archives other tools made | yes: archives made by `bsdtar` (with data descriptors) and Python's `zipfile` (deflated), a 5 MB member, unpacked byte for byte |

    * **Checked** with unit tests: `apk.rs` (members listed, stored and
      deflated ones unpacked across chunks, a member larger or smaller
      than it says, cut short, corrupt or encrypted, never over an
      existing file, a split's name read), `bundle.rs` (a base, splits
      and data unpacked under the daemon's names only; five kinds of
      names pointing outside; what isn't one app; the limits; the ABI
      choice), `apps.rs` against the fake host and a fake adb (the
      four file names, an ARM-only app, unknown ABIs, expansion files
      to their folder after the app, a traversal refused unopened, no
      adb, a refusal, a timeout, no channel, a failed push, Android
      off, a stale directory, the freeze afterwards, its turn in the
      queue; nothing left behind in any of them), `adb.rs` against a
      stand-in `adb` script (the exact arguments, the port and serial,
      a refusal's last line). And through the development daemon on a
      private bus on this machine, with Android off: an archive with
      `../evil.apk`, a bundletool set and a text file named `.xapk`
      each refused with their words, and a well-formed one with
      `NotRunning`, nothing unpacked.

25. **The density at run time** (`daemon/src/waydroid/adb.rs`,
    `density` and `set_density`; api.md, `GetDensity` and `SetDensity`;
    the roadmap's 2.4, built 2026-12-05). §6.20's density is a property
    Android reads as it boots, so changing it stops Android and needs
    the password. Android also takes a density while it runs, from its
    window manager's shell command, which the shell user may call, so
    the daemon's adb channel (§6.21) can.
    * **What is relied on,** all of it Android's own and none of it
      Waydroid's (`refs/` has nothing on it):
      `wm density <dpi>` sets a density over the one Android booted
      with, `wm density reset` takes it away, and `wm density` alone
      prints `Physical density: <dpi>` and, with one set, a second
      line `Override density: <dpi>`. Android's window manager stores
      the override in its own data (the secure setting
      `display_density_forced`, and its display settings file), so it
      holds across restarts and is there before the first app draws;
      and it refuses a density under 72. **This is Android as its
      source and documentation are remembered, written down without
      the source at hand and without a run: nothing in this section
      has been seen on Waydroid's image.**
    * **The two ways and who wins.** The property decides the
      "physical" density, the override sits on top, and Android draws
      with the override while there is one. So a `SetTuning` density
      shows no effect under an override, and "Android's own" means
      both gone: `wm density reset`, and the property out of
      `waydroid.cfg`. The daemon keeps the two apart and says so in
      the API; putting them together is the client's (frontend.md,
      Display).
    * **Asked first, asked again.** `set_density` reads `wm density`
      and sends nothing when the override already is what is wanted
      (0: none), so the window can tell Android its density each time
      it comes up, as it does the navigation bar, at the cost of one
      call. After a change it reads again, and a density Android
      doesn't report back is `Failed` with what it says instead. An
      answer that can't be parsed stops neither: the change is sent,
      and taken on trust.
    * **The range** is the property's, 72 to 640, checked before the
      channel opens.
    * **Only while Android is up,** as everything over the channel:
      `NotRunning` otherwise, and nothing here starts or thaws it.
    * **Checked** with unit tests against the stand-in `adb` script
      (the exact words sent, nothing sent for the same density again,
      the reset, a density that didn't take, an answer that can't be
      read, the parser on both forms and with `\r\n`), and through the
      development daemon on a private bus with Android off:
      `GetDensity` and `SetDensity` answer `NotRunning`, and a density
      of 5 `InvalidArgument`. **Not checked, any of it against
      Android:** that the shell user may call `wm density` on this
      image, what it prints there (the two labels are from memory),
      that adb's exit status carries a refusal, that the picture and
      the apps follow at once in zx-player's window (Android's display
      there is the window's own compositor, §6.16) and whether a
      running game copes, that the override survives a restart of
      Android, that `reset` falls back to the property's density, and
      that telling Android the density it already has disturbs
      nothing.

26. **The background mode: muted, then frozen**
    (`daemon/src/waydroid/background.rs`; api.md, `SetBackground` and
    the `Background` property; the roadmap's 2.8, built 2026-12-05).
    Android suspends by itself only with no app window open (§6.5), so
    a game left open behind other windows runs, and sounds, for as long
    as its tab exists. The window says when it isn't in use
    (frontend.md, "The background mode"); the daemon does the two
    steps, since it alone knows what must not be frozen.
    * **Freezing is Waydroid's own,** the interface its suspend uses:
      `ContainerManager.Freeze` and `Unfreeze` on the system bus, which
      any user may call (`container_manager.py:43-54`, no check of the
      caller; `lxc-freeze` and `lxc-unfreeze`, `:282-296`). `Freeze`
      does nothing unless the container is RUNNING; `Unfreeze` returns
      once it is. Called as everywhere in the daemon: only while the
      container's name is owned, never activating it (§6.4), within
      10 s. No root, no tool of the host's.
    * **Frozen with windows open** is the one new thing: Android's own
      suspend only happens at `waydroid.open_windows` 0. The hwcomposer
      is a Wayland client of zx-player's window and stops with the
      rest, so the tabs should keep their last picture (not seen). Waydroid's CLI thaws
      and freezes again around `app list`, `app install` and `prop
      get` whatever the window count (§2.4), so a container frozen
      with windows open is nothing it can't meet.
    * **Muting: Android's own volume, over adb.** Two ways were looked
      at. The host's: Android's sound is a client of the user's
      PulseAudio or PipeWire socket (`lxc.py:208-211`, the session's
      `pulse_runtime_path`), so its stream could be muted with `pactl`
      or `wpctl`. That needs one of two more tools depending on the
      sound server, a guess at which stream is Android's (the name the
      audio HAL gives it isn't in `refs/` and couldn't be read with
      Android off), and it only reaches streams that exist: a sound
      that starts later comes up unmuted unless the sound server
      remembers, which it then does for good. Android's: the adb
      channel (§6.21) is there already, with its capability and its
      reason, and one command sets the volume for everything Android
      plays as media. So: **`cmd media_session volume --stream 3 --get`** (stream 3
      is `AudioManager.STREAM_MUSIC`, what games, music and video play
      on), whose answer ends in a line `volume is <index> in range
      [<min>..<max>]`, and **`cmd media_session volume --stream 3 --set <index>`**,
      0 to mute. Both are the media session service's own shell
      command, which Android's shell user may call. It is asked
      through `cmd`: the `media` wrapper script other Androids have
      isn't in Waydroid's image (`media: inaccessible or not found`,
      seen 2026-12-05, when the first form written here, `media
      volume`, failed). The answer seen that day: `[V] volume is 4 in
      range [0..15]`. **This is Android as its source is
      remembered, written down without the source at hand and without
      a run, as §6.25's: nothing of it has been seen on Waydroid's
      image.** Ringtones, alarms and notifications are other streams
      and are left alone.
    * **The volume Android had is written down before it is told,** in
      `<data home>/zx-player/background` (`volume=<index>`, and
      `frozen=1` while this froze the container). Android keeps a
      volume in its data, so a volume of 0 outlives Android, the window
      and the daemon; the file outlives them too. A daemon that starts
      and finds it, a level that ends while Android is asleep by itself
      or already stopped, a window that crashes: each ends with the
      volume given back the next time Android is `running` and Ready
      (a task follows the status, as the boot watcher does). It is
      given back only if the volume still reads 0: one the user set
      meanwhile is theirs. An Android found silent is never "muted",
      so nothing is written down and nothing later raised.
    * **An answer that can't be read mutes nothing:** without the old
      volume there would be nothing to give back, so `muted` is
      `Failed` with Android's words and Android stays as it is.
    * **Nothing is frozen while something needs Android awake** (the
      maintainer's condition): the change queue held (an install, a
      removal, a store's install), a store being downloaded or checked
      (`store_job`), a `LaunchApp` underway, Android `starting` or not
      Ready. Then `Busy`, and the client asks again later. A change
      that arrives after the freeze wakes Android by its own rules
      (§6.5); it skips its own freeze-again because windows are open,
      so the background mode freezes again once it is done, if
      `frozen` still is the level.
    * **A launch ends it:** `LaunchApp` takes the level to `""` before
      it prepares, so an app never opens into a muted Android, and
      "a frozen Android comes back before anything is launched" holds
      twice over (§6.5's unfreeze is still there).
    * **Whose it is.** The level belongs to the caller of the last
      successful `SetBackground` with one, as a `StartOn` session does
      (§6.16): gone from the bus, undone. The window's session stops
      then too; the volume is in the file for the next start.
    * **CPU and memory limits were looked at and not built: there is
      no way without root.** Android's processes are root's LXC
      container, in a cgroup only root can write; Waydroid's D-Bus
      interface has `Start`, `Stop`, `Freeze`, `Unfreeze` and
      `GetSession` and nothing for limits (`container_manager.py`), its
      LXC configuration under `/var/lib/waydroid/lxc/waydroid/` is
      root's and sets none, and systemd changes the properties of the
      system unit `waydroid-container.service` only for an
      administrator. The one piece the user owns, the session unit
      `zx-waydroid-session.service`, holds Waydroid's session process
      and none of Android's, so limits on it limit nothing. With the
      password it could be a drop-in like QUIC's (§6.18); that wasn't
      asked for.
    * **Checked** with unit tests: `background.rs` against a fake host
      (muted then frozen and back in order, the file while something
      is owed and gone after, a silent Android left silent, a volume
      the user changed, `Busy` for each reason and while booting,
      freezing without adb, a mute that may or may not have taken,
      Android asleep by itself, Android stopping, a new daemon undoing
      what the last left, the freeze again after a change), `adb.rs`
      against the stand-in `adb` script (the words sent, the answer
      read, one that can't be), and through the development daemon on
      a private bus with Android off: the `Background` property `""`,
      the capability listed, `zxctl background muted` and `frozen`
      `NotRunning`, a level that isn't one `InvalidArgument`. **Not
      checked, any of it against Android:** that the shell user may
      call `media volume` on this image and what it prints (the line
      is from memory); that a volume of 0 on stream 3 silences a game
      (one that plays on another stream wouldn't be); that the
      container freezes and thaws cleanly with app windows open in
      zx-player's window, what the picture and the sound do at the
      thaw, and whether a game's connection survives minutes frozen;
      that adbd answers at once after a thaw (the volume is given back
      right after `Unfreeze` returns); how long `""` takes from
      frozen; and the freeze again after an install into a frozen
      Android.

---

## 7. Verified on hardware

### Milestone 1 (2026-11-25)

Arch Linux, Hyprland, Nvidia GPU, Waydroid 1.6.3. Driven with `zxctl`:

| Check | Result |
|---|---|
| `status` while Waydroid is stopped | ✅ Reported `stopped` **without** starting `waydroid-container.service` (§6.4 activation guard works) |
| `start` | ✅ Session ran as transient unit `zx-waydroid-session.service`; state went `starting → running` |
| `Ready` | ✅ Flipped to `true` about **1 min** after `running` |
| `apps` | ✅ Full list once ready |
| `stop` | ✅ Session unit and container went down; state `stopped` |

### Install, activation, Ready (2026-11-25, same machine)

| Check | Result |
|---|---|
| D-Bus activation | ✅ `zxctl status` starts `zx-playerd` on demand |
| `install.fish` install / reinstall / `--uninstall` | ✅ Reinstall restarts the daemon and the session keeps running. Uninstall leaves the session alone and removes both files and both binaries |
| `ListApps` waiting for `Ready` | ✅ 15 apps every time |
| Boot times | Warm boot ≈ 10 s (`stop` + `start` + `apps` = 11 s). First boot after `waydroid init` ≈ 1 min. The 60 s `ListApps` wait stays the default |
| `Ready` after daemon restart | ❌ → fixed. The session was `frozen` (Android auto-suspend, no windows), so the new daemon had no last-known `Ready` and couldn't poll. Fixed by the inference in §6.9 |

**Finding:** `waydroid app list` before boot completes returns a **partial
list** (1 app, against 15 once ready). `getAppsInfo` answers as soon as
`waydroidplatform` is registered, which happens before the package manager has
finished. Fix: `ListApps` waits for `Ready` while `running && !ready`
(docs/api.md).

### GPU info (2026-11-25, same machine)

| Check | Result |
|---|---|
| Session discovered `frozen` after a daemon restart | ✅ `gpu*` stay empty and the container is not thawed |
| First `running && Ready` | ✅ Fetched once: `gpu=software`, `gpu_egl=angle`, `gpu_vulkan=pastel` (one `GPU:` journal line) |
| Freeze → thaw in the same session | ✅ Values kept, no second fetch |
| `stop` then `start` | ✅ Cleared while stopped, fetched again for the new session |
| The `Gpu` property (2026-11-30, the installed daemon, `zxctl watch`) | ✅ `software` 0.2 s after `Ready`, `""` again with `stopping` |

### LaunchApp and InstallApk (2026-11-26, same machine)

Dev build (`385d740`..`f35dfd3`) in place of the installed daemon. The test
APK is the F-Droid client (`org.fdroid.fdroid`). A copy with `META-INF/`
stripped serves as an APK Android rejects (unsigned).

| Check | Result |
|---|---|
| `launch` while stopped | ✅ `NotRunning`. No `zx-waydroid-session` unit, no `id.waydro.Session` owner, `waydroid-container.service` not activated |
| `install` while stopped, real APK | ✅ `NotRunning`, so the APK was parsed (a parse error is `InvalidArgument`) |
| Missing path, `/etc/hostname`, a directory, `/etc/shadow` | ✅ `InvalidArgument`: no such file / not a valid APK / not a regular file / permission denied |
| Package names `-h`, `a b` | ✅ `InvalidArgument`, nothing called |
| §6.8 guard: `WAYLAND_DISPLAY=/dev/null/zx-player-no-session waydroid app launch com.android.settings` with no session | ✅ Logs `Starting waydroid session` and the missing socket, exits 1 within the same second. Nothing started |
| `launch` while frozen | ✅ `unfroze the container`, then the window within ~1 s (Calculator, Settings). ⚠ The very first launch (Settings, first session) reached Android (`waydroid.active_apps` was set) but no window appeared, and the session logged a second user unlock 10 s later. Not reproduced in three later launches from frozen (daemon and plain CLI, Settings and Calculator) |
| `launch` while awake, unknown package | ✅ Window at once. `InvalidArgument: … is not installed` |
| Rejected new APK | ✅ The CLI prints nothing and exits 0, and Android installs nothing. `InstallApk` → `Failed` after the 30 s confirmation |
| Install from a path with spaces | ✅ 1.3 s. The session wrote `waydroid.org.fdroid.fdroid.desktop` in the same second |
| Reinstall through `zxctl` with a relative path | ✅ 1.1 s, confirmed by the rewritten entry (only that file got a new mtime) |
| Two concurrent installs | ✅ Serialized: the second `installing` came 81 ms after the first `installed`. One rewrite per update, ~0.8 s after each start |
| Rejected update (the unsigned copy over the installed app) | ✅ `Failed` after 30 s. Entry not rewritten, app unchanged |

**Findings:**
* App windows are Wayland toplevels with class **`waydroid.<package>`**
  (`persist.waydroid.multi_windows` unset), e.g.
  `waydroid.com.android.calculator2`. A frontend can match on that.
* With no window open, Android auto-suspends 45–60 s after boot.
* Starting a session D-Bus-activates `waydroid-container.service` (root). It
  keeps running after the session stops.
* No developer-verification hold (§6.13): signed installs and updates finished
  in about a second.

### AppsChanged and RemoveApp (2026-11-27, same machine)

Dev build (`2ea6bed`..`dc69b8e`, then with `3b52855` and `3b6cc49`) in place
of the installed daemon, with `zxctl watch` and `inotifywait` on the launcher
entries running throughout. Test APK: the F-Droid client again. The image is
LineageOS 20.0 (Android 13, SDK 33).

| Check | Result |
|---|---|
| `remove` while stopped, and of the name `-h` | ✅ `NotRunning` (no session unit, no `id.waydro.Session` owner), and `InvalidArgument` |
| Boot (`start`, warm boot 11–13 s) | ✅ The session rewrote all 15 launcher entries within one second, each as a temporary `<entry>.XXXXXX` renamed over it. **One** `AppsChanged`, 0.37–0.38 s after `Ready` (two boots) |
| Idle until Android suspended (60 s after `Ready`) | ✅ No signal, except one 22 s after boot: the session rewrote one more entry because Android reported a package change for another installed app (likely a store update) |
| `remove` of an unknown package while frozen | ✅ Unfroze, listed, `InvalidArgument: … is not installed` in 0.12 s. `app remove` was not called |
| Plain `waydroid app remove` of an unknown package | `Failed with code: -3`, then `Failed to uninstall package: …`, exit 0, in 0.08 s |
| `remove` of F-Droid (installed) | ❌ Waydroid can't: `waydroid app remove` fails the same way for installed packages (§3) and removes nothing. Before `3b52855` the daemon didn't see that error (stderr) and reported `Failed` after the 30 s confirmation. Since `3b6cc49`: `Failed` in 0.15 s, naming the Android 12+ cause. F-Droid untouched |
| `install` of F-Droid over itself (`zxctl`) | ✅ 2.2 s. The entry was rewritten twice in the same second: **one** `AppsChanged`, before `InstallApk` returned |
| Plain `waydroid app install` of the same APK (outside zx-player) | ✅ The CLI returned in 0.1 s, and the entry was rewritten twice about 1 s later: **one** `AppsChanged` |
| `stop` | ✅ `stopping`, `stopped`. No signal, no entry changes |
| Daemon restart with the session up | ✅ `Ready` inferred from the entries, no thaw |

**Findings:**
* **Waydroid logs to stderr** (§3). Since M1, `cli::run` had looked for log
  lines on stdout only, so the daemon never detected any known error. Fixed in
  `3b52855`, with tests that run real processes.
* **Waydroid's `removeApp` is broken on Android 12+ images** (§3). RemoveApp
  can't remove anything on this machine.
* After an unfreeze that opens no window, **Android doesn't suspend again**
  (§6.5). The container stayed `running` for 9 minutes (until the next test),
  and in a clean run for the 4 minutes we watched. Container CPU: 0.00 %
  frozen, 0.1–0.2 % of one core awake and idle.
* `waydroid app intent android.intent.action.DELETE package:org.fdroid.fdroid`
  went to `com.android.packageinstaller` (`waydroid.active_apps`), but no
  window appeared while Android was asleep, and nothing was removed. (Not
  the sleep: the launcher beneath the dialog, §6.15, found on 2026-11-29.)
* Android's `installApp` is asynchronous (§3): the install lands about 1 s
  after the CLI returns. Our confirmation already waits for it.

### Freezing again, InstallApk's result, removeApp's cause (2026-11-28, same machine)

Dev build `8de4537` in place of the installed daemon, with `zxctl watch`
running, and adb for Android's own view (`docs/STATUS.md`). No window was
opened. Test APK: the installed F-Droid client, copied from Android's
`/data/app`.

| Check | Result |
|---|---|
| `Capabilities` | ✅ `launch`, `install` |
| `InstallApk` result | ✅ Introspection shows the out arg `package` (`s`). `zxctl install` printed `installed org.fdroid.fdroid from …` |
| `install` while awake (right after boot, so not woken by us) | ✅ 2.1 s, no freeze. Android suspended by itself 60 s after `Ready` |
| `install` while frozen | ✅ Unfroze, installed (entry rewritten, one `AppsChanged`), froze again 1.3 s after the unfreeze |
| `remove` of F-Droid while frozen | ✅ `Failed` naming the Android 12+ cause, frozen again 0.25 s after the unfreeze |
| `remove` of an unknown package while frozen | ✅ `InvalidArgument`, frozen again 0.16 s after the unfreeze |
| `removeApp` through binder as Android's shell user: `service call waydroidplatform 6 s16 <pkg>` | Installed package: `IllegalArgumentException` "Targeting S+ (version 31 and above) requires that one of FLAG_IMMUTABLE or FLAG_MUTABLE be specified when creating a PendingIntent", thrown by `PendingIntent.getBroadcast` in `WayDroidService$5.removeApp(WayDroidService.java:577)`. Unknown package: "Unknown target package: …". F-Droid untouched, its installer still `android`. Reported as [android_vendor_waydroid#64](https://github.com/waydroid/android_vendor_waydroid/issues/64) |
| `dumpsys power` after boot and after an outside unfreeze | Both `mWakefulness=Awake`, `mLastSleepTime=0`, display `ON`. `userActivitySummary=0x1` after boot, `0x4` after the unfreeze. Still `running` 75 s after the unfreeze (`screen_off_timeout` is 60000) |
| `debug.tracing.screen_state` | Empty after boot and after an outside unfreeze, so no use for telling whether an app is open |

**Findings:**
* Android suspends through Waydroid's power patch, and only while
  `waydroid.open_windows` is `0` (§6.5). That property is the signal for "an
  app is open".
* An unfreeze from outside leaves Android past its user-activity timeout, with
  no new one armed, so it stays awake (§6.5). Freezing again fixes that for
  `InstallApk` and `RemoveApp`.

### The uninstall dialog (2026-11-29, same machine)

The installed daemon for `start` and `stop` only, the `waydroid` CLI directly
with the §6.8 guard, adb for Android's own view (`dumpsys activity`,
`dumpsys SurfaceFlinger`, `getprop`, `uiautomator dump` and `input` to press
the dialog's buttons), `hyprctl clients` for the Wayland windows, `zxctl
watch` and `inotifywait` throughout. Single-window mode, home
`com.android.launcher3`. The app to remove: the F-Droid client.

| Check | Result |
|---|---|
| `DELETE package:org.fdroid.fdroid` with no app open (right after boot, awake) | `UninstallerActivity` started "from uid 1000", resumed and focused in a new task within 0.1 s. HWC layers from the bottom: `TID:17#com.android.launcher3/…QuickstepLauncher`, then the dialog's two `TID:18#com.android.packageinstaller/…UninstallerActivity` layers. `waydroid.open_windows` stayed `0`, no Wayland window. BACK cancelled it |
| App info first (`APPLICATION_DETAILS_SETTINGS package:org.fdroid.fdroid`), then `DELETE` | App info in a new window, `waydroid.com.android.settings` (`open_windows` `1`), in Settings' two-pane layout. The dialog ("F-Droid. Do you want to uninstall this app?", Cancel, OK) appeared inside that window |
| Cancel (BACK) | Dialog gone, App info still open, `open_windows` `1`. BACK on App info: the launcher on top, window closed, `open_windows` `0` |
| OK | F-Droid gone 0.55 s after the tap (`deletePackageX`, then `UninstallFinish` with status 0), its launcher entry deleted in the same second, App info closed itself, window closed, `open_windows` `0`. Reinstalled right after from a copy of its APK with `waydroid app install` (0.6 s, entry rewritten) |
| Calculator open, then `DELETE` alone | The dialog appeared inside Calculator's window. Cancel left Calculator as it was |
| Calculator open, then App info, `DELETE`, Cancel, BACK | A second window for Settings, tiled next to Calculator's (`open_windows` `2`). Once App info had closed, Calculator was live again, and the Settings window **stayed**, showing App info's last frame. HOME (the launcher on top) closed both |
| The dialog's process, no app open | `com.google.android.packageinstaller` (uid 10064): `oom_score_adj` `905` before, `0` within 1 s of `DELETE` (the dialog invisible, as above), `905` again 0.33 s after BACK |
| From `frozen` (Android suspended 60 s after the last key press): App info and `DELETE` back to back, the CLI unfreezing | Settings' large-screen deep-link trampoline (three activity starts within 16 ms) was done 87 ms before the dialog's start. The dialog stayed on top of App info, visible, its process at `0` |

**Findings:**
* The window that never appeared on 2026-11-27 was the hwcomposer's doing:
  the launcher beneath the translucent dialog is blacklisted (§6.15).
* Android's own dialog removes apps on this Android 13 image, where
  Waydroid's `removeApp` can't (§3).
* `waydroid.active_apps` keeps the package of the last intent. Any value but
  `none` and `Waydroid` means single-window mode, so that is harmless.
* A `Waydroid` window flashes up once when a session starts: the hwcomposer
  opens one to learn the display size and drops it at once while
  `waydroid.background_start` is on (`hwcomposer.cpp:785-791`).

### RemoveApp through the daemon (2026-11-30, same machine)

The dev build of `zx-playerd` (`30d8bb1`) in place of the installed one,
`zxctl remove` in the background, `zxctl watch` throughout, adb to answer the
dialog (`uiautomator dump`, `input tap` on `android:id/button1` or
`button2`) and to read `waydroid.open_windows`, `hyprctl clients` for the
Wayland windows. The app to remove: the F-Droid client, reinstalled with
`zxctl install` from a copy of its APK after each removal. Times are from
the tap.

| Check | Result |
|---|---|
| Unknown package (`com.example.nope`) | ✅ `InvalidArgument` "is not installed" in 0.09 s, no window |
| Cancel, awake, no app open | ✅ Dialog up 2.1 s after the call. `Cancelled` 5.9 s after the tap. App info still open (`open_windows` `1`) |
| OK, awake, no app open | ✅ `removed` 0.34 s after the tap. App info and its window gone (`open_windows` `0`), one `AppsChanged`, state left `running` (it hadn't woken Android) |
| Reinstall after each removal | ✅ `installed org.fdroid.fdroid` in 1.3 s, one `AppsChanged`; from `frozen` it froze again |
| Cancel from `frozen` | ✅ Unfroze, `Cancelled` 5.9 s after the tap. Not frozen again: App info's window was open (`open_windows` `1`), as designed (§6.5) |
| OK from `frozen` | ✅ Unfroze, `removed` 0.47 s after the tap, `AppsChanged`, then **frozen again** 0.08 s later. (The `running` 3 s later was our own `zxctl apps` check: `waydroid app list` thaws and freezes again, §3) |
| Calculator open (`zxctl launch`), Cancel | ✅ `Cancelled`. A second window for Settings (App info), `open_windows` `2` |
| Calculator open, BACK on App info, then OK | ✅ `removed` 0.3 s after the tap, Calculator on top again. But **both** Settings windows stayed, showing stale frames of App info, while Android had no Settings task left: `open_windows` `3`, state `running`. HOME closed all of them |

No warnings or errors in the daemon's log. Afterwards the session was
stopped, the installed daemon restarted and the idle inhibitor turned off.

**Findings:**
* `RemoveApp` works end to end on Android 13: Ok, `Cancelled` and
  `InvalidArgument`, unfreezing and freezing again as specified.
* With another app open, each `RemoveApp` left a stale Settings window,
  after an OK as well as after BACK following a Cancel. They pile up
  (§6.15). `waydroid.open_windows` counts them, but here Calculator kept
  Android awake anyway, and HOME closed them. Hence `041243a`: with an app
  window open, the dialog shows inside it, without App info.

### The dialog in the open app window (2026-11-30, same machine)

The dev build of `041243a` in place of the installed daemon, driven as in
the run before: `zxctl remove` in the background, `zxctl watch`, adb to
press the dialog's buttons and to read `waydroid.open_windows` and the top
activity, `hyprctl clients` for the Wayland windows, `grim` on a window
while the dialog was up. F-Droid again, reinstalled with `zxctl install`
after each removal. The dialog's time is from the call, the result's from
the tap.

| Check | Result |
|---|---|
| No window open, Cancel | ✅ Logged "over its App info page". Dialog up after 2.1 s, over App info in its own window. `Cancelled` 5.8 s after the tap, App info still open (`open_windows` `1`) |
| App info left open by that Cancel, OK | ✅ Logged "in the open app window": no second window, dialog up after 0.5 s, over that App info. `removed` 0.34 s after the tap. App info closed itself, and with the launcher on top every window closed (`open_windows` `0`). One `AppsChanged` |
| Calculator open, Cancel | ✅ Dialog up after 0.5 s, **inside Calculator's window**, no other window. `Cancelled` 5.8 s after the tap, Calculator on top again, `open_windows` still `1` |
| Calculator open, OK | ✅ `removed` 0.35 s after the tap. Only Calculator's window left, `open_windows` `1` (`2` in the run before) |
| F-Droid opened over Calculator, its notification prompt up, then F-Droid removed with OK | `removed` 0.34 s after the tap, Calculator live again. F-Droid's window **stayed**, showing its last frame, and a new `waydroid.com.android.packageinstaller` window stayed too, showing the prompt's last frame: `open_windows` `3`, while Android had only Calculator's task left |
| The same with the prompt answered first | `removed`. Only F-Droid's window stayed behind (`open_windows` `2`) |
| HOME after each | Closed every window |

No warnings or errors in the daemon's log, and one `AppsChanged` per removal
and per reinstall. Afterwards the session was stopped, the installed daemon
restarted and the idle inhibitor turned off.

**Findings:**
* `041243a` works: with an app window open, the dialog shows inside it and
  leaves no window behind. With none open, App info is still used, and a
  retry after a Cancel shows the dialog over the App info left open.
* Without App info, the dialog comes up 1.5 s sooner.
* Removing the very app the dialog shows over, with another app beneath,
  leaves the removed app's window behind, as for any app that ends under
  another (§6.15). With a translucent activity of that app on top, a
  window named after the package installer stayed too. Presumably the
  installer's task was the bottom-most one for a moment while Android tore
  the app down (not checked).

### Apps while Android is off (2026-11-30, same machine)

The daemon and frontend installed by `./install.fish` from `8af0dfc`, with
`ListCachedApps` (§6.11), `zxctl watch` throughout, and `tst_e2e` driving
the window (frontend.md, Tests).

| Check | Result |
|---|---|
| `zxctl apps --cached` with Android off | ✅ The 15 launcher apps from their entries under `~/.local/share` (no session: the daemon's `XDG_DATA_HOME` default). `zxctl apps` answers `NotRunning` |
| The installed window, opened while Android was off | ✅ "Android is off" over the 15 apps, at once. No session was started |
| A click on Calculator while Android was off (`tst_e2e`) | ✅ `starting` 0.03 s after the Stop before it ended, `running` 0.95 s later, `Ready` 9.3 s after that, and "launching com.android.calculator2" in the daemon's log 9 ms after Ready. The test stopped Android 0.2 s later |

### Android in a compositor of our own: the spike F7a (2026-12-01, same machine)

A throwaway compositor on Qt Wayland Compositor 6.12.1 (QML, with the
viewporter added in C++, compositor.md "F7a: how it runs"), nested in a
headless `cage` with Qt Quick's software renderer, on the socket
`zx-player-spike`. The session was a transient unit of its own with
`WAYLAND_DISPLAY=zx-player-spike` and the daemon's other variables; the
installed daemon adopted it as external. Apps opened with `zxctl launch`.

| Check | Result |
|---|---|
| Android draws in it (§6.16) | ✅ Boot showed the `Waydroid` toplevel, then it closed. Each app is a toplevel with app id `waydroid.<package>` and its label as title, maximized. Its surface is a 1×1 buffer scaled to 1280×720 by `wp_viewporter`, with a subsurface per Android layer. With Android's software rendering, SurfaceFlinger composes everything into one 1280×720 layer (`wl_shm`) |
| Android's screen size | ✅ 1280×720, the size of the first configure |
| Boot to `Ready` | 64 s the first time, 13.1 s the second (the usual warm boot). The first wasn't looked into |
| Touches from the compositor (`QWaylandSeat::sendTouchPoint*`) | ✅ Taps (Calculator: 7 + 8 = 15), a drag (Settings' list scrolled), a long press (Android's pointer location: one finger held at 300,500), two fingers (a pinch: "P: 2 / 2", both moving apart) |
| Keys with `QWaylandSeat::sendKeyEvent(qtKey)` | ❌ for digits: Android logged `hwcomposer: Invalid key: 521` for 9. Qt's table from Qt keys to scan codes keeps the last keycode with the symbol, which for digits is `KEY_NUMERIC_0`…`9` (512–521), and the hwcomposer drops codes from 239 up (`keysDown`, `wayland-hwc.h:380`). Letters, `-` and `=` arrived. A text field also brought up Android's on-screen keyboard |
| Frames over time | ✅ A running stopwatch kept drawing without input, for 3 minutes, every frame a new one, with no hwcomposer errors |
| CPU (stopwatch running, % of one core) | The compositor 4.1–4.2, `cage` 0.2, Android's composer 1.1–1.3, SurfaceFlinger 77–80 (Android's software rendering). Android on the desktop not measured |
| Qt's gaps | `wl_subsurface.set_desync` logs as unimplemented (no visible effect with one layer). The QML `PresentationTime` doesn't attach to the compositor, so `wp_presentation` isn't offered: the hwcomposer then keeps its own 60 Hz vsync, which feedback would only re-time (`hwcomposer.cpp:286-300,734`). No `Viewporter` QML type: added in C++ |
| The compositor quits under a running Android | ✅ as §6.16 says: `Wayland client was disconnected: socket error: Connection reset by peer` in the log and in `<waydroid_data>/waydroid_hwc_wayland_error.txt`, then the composer's abort. Android's init restarts the composer, which fails each time with `Couldn't open Wayland display`. SurfaceFlinger and system_server stay up, without a display, and the session stays `RUNNING` and `Ready`. `zxctl stop` stopped it |
| Not checked | Buffer transforms and several layers (Android composes on the CPU here, into one layer), dmabufs (gralloc `default` here) |

### Android in the window: F7 (2026-12-01, same machine)

The dev daemon (`f9263bb` and later) in place of the installed one, and the
real window from `45daefa`'s tree, offscreen with Qt Quick's software
renderer, driven by a throwaway Qt Quick Test through `tst_e2e`'s binary
(frontend.md, "F7: as built").

| Check | Result |
|---|---|
| `StartOn` from the window's Start | ✅ The session on `zx-player-<pid>`, the window's socket (`Display`), `Ready` 13 s later |
| Apps in tabs | ✅ Calculator and Settings, each a toplevel (`waydroid.<package>`) and a tab. A click on Calculator's tab brought it to the front again (`LaunchApp`) |
| Touches through the view | ✅ 7 + 8 = 15 in Calculator, each tap a press and a release 80 ms apart. With both in the same frame, the `=` was lost |
| The wheel | ✅ Settings' list scrolled, as pointer axis events from Qt's surface item |
| Closing the window with apps open | ✅ The "Stop Android?" dialog |
| The caller leaving the bus | ✅ `left the bus: stopping the session on zx-player-<pid>` in the daemon's log, `stopped` 0.7 s later |

### The window after the review: keys (2026-12-01, same machine)

The frontend from the cleanup's tree, offscreen against the installed
daemon (`b6f250d`), with adb's `dumpsys input` and `dumpsys power` while
Calculator was open in its tab.

| Check | Result |
|---|---|
| Keys before any touch, the keyboard entered only as the window appeared | ❌ `RecentQueue` had the two `KeyEvent`s, but `FocusedWindows` was empty: dropped |
| The keyboard entered again once the window had content | ✅ Calculator focused before any input |
| The keyboard entered again just before a rail key | ❌ No `KeyEvent` reached the dispatcher afterwards; dropped from the rail since. That test's waits never let the window send its events (next section), so the keys may only have been late |
| The rail's Back | ✅ Closed Calculator's ⋮ menu. On Calculator's first screen it does nothing, and neither does adb's `input keyevent 4` |
| The rail's Android home | ✅ The launcher came on top, the hwcomposer closed the window, and the tab went |
| Android's power | `mWakefulness=Awake` throughout |

### The window after the cleanup, installed (2026-12-01, same machine)

`./install.fish` from `2f963f6`, with the screen locked, so not on the
desktop: the installed window headless in `cage`, and the frontend's
tree offscreen through `tst_e2e`'s binary against the installed daemon,
with adb.

| Check | Result |
|---|---|
| The installed window, headless | ✅ The tidied Home: the 15 apps with Android's round icons, its socket, nothing started |
| `tst_e2e` with F7's checks | ✅ 11 of 11 in 41 s: Android on the window's socket (`Display` 1.0 s after Start, Ready at 10.5 s), Calculator in its tab, both uninstall dialogs inside Calculator's window (Cancel, then OK, over adb), F-Droid back from its APK, and a launch while off (Ready 10.3 s after the click) |
| The windows' sizes (`WAYLAND_DEBUG=server`) | The boot window (app id `Waydroid`, closed again at once) and Calculator's were both configured to 1052×656, so Android's screen was never re-plugged (§6.16, Size) |
| The rail's volume keys | ✅ Android's music volume 5 → 6 → 5 for two presses up, then two down. Android's volume panel showed inside the app's window, without a tab of its own |
| Ctrl and the wheel | ✅ Two fingers, from 120 to 200 px apart and back (Android's pointer location: "P: 0 / 2", two traces) |
| Fullscreen from the rail, then Android home | ✅ No top bar, the screen fit beside the rail; Android home closed the tab, and the window left fullscreen, Home with its top bar |
| "Restart it here" | ✅ With Android started by `zxctl start` on the desktop's display, the window's banner offered it; Android was ready in the window 11.0 s after the click, and Calculator opened in its tab. No Waydroid window was left on the desktop |
| Taps from a test, before `ed0a344` | ❌ A tap after a quiet moment reached Android only with the next tap or screenshot: in Calculator, 7 showed with +, and 8 with =. `dumpsys input` had no motion event after the first tap, and both of its events once the second came. The window had sent them at once (`WAYLAND_DEBUG=server`), but Qt's compositor flushes its clients as its event loop is about to wait (it connects to `aboutToBlock`), which `TestCase.wait` never lets it do. The same with the window before the cleanup (`b6f250d`) |
| Taps from a test, with `AndroidDisplay::flush` (`ed0a344`) | ✅ Each key at once: 7, 7+, 7+8, 15, 1, 1+, 1+2, 3 |
| `tst_e2e` from `ed0a344`, installed the next day | ✅ 11 of 11 in 41 s, Ready at 10.4 s |

### The installed window on the desktop (2026-12-02, same machine)

The window installed from `ed0a344`, launched by Hyprland on a workspace
of its own on a 2560×1440 monitor at scale 1, and driven like a user
with ydotool (the pointer placed with Hyprland's `cursor.move`), while
the maintainer was away. Screenshots of the window only (`grim -g`).

| Check | Result |
|---|---|
| The search, typed | ✅ "cal" left Calculator and Calendar ("Your apps 2"); Ctrl+A and Backspace cleared it |
| Start from the power button | ✅ Ready, Android on the window's socket |
| Android's screen | ✅ 2400×1334, the stage of the 2448×1378 window |
| Taps with the mouse | ✅ Each at once: 7, 7+, 7+8, then = gave 15 |
| Keys from the keyboard | ✅ "-6" typed into Calculator showed 15−6, and Enter gave 9: the desktop's scan codes reach Android |
| The wheel | ✅ Settings' list scrolled |
| A drag | ✅ With real motion while the button was down, Settings' list scrolled to its end. Hyprland's cursor warps while it was down sent no motion, so nothing scrolled, and the press was a long one |
| The rail's Back | ✅ The first press went to the search field of Settings' search page (its input method), the second left the page |
| The rail's volume keys | ✅ Android's volume panel inside the window, up then down |
| The rail's screenshot | ✅ A banner with the path, and a 2400×1334 PNG. The banner pushed the stage down, so Android's screen was scaled smaller while it showed |
| Fullscreen from the rail | ✅ Hyprland's fullscreen (state 2, 2560×1440), no top bar, the screen fit beside the rail. Leaving it from the rail gave Hyprland's state 1 (maximized), not 0 |
| Android home while fullscreen | ✅ The app tabs closed, the window left fullscreen (state 0), Home with its top bar |
| A tab's close button | ✅ Calculator closed in Android, and its tab went |
| Closing the window with an app open | ✅ "Stop Android?" first; "Stop and close" stopped Android and quit within 2 s, the socket removed |

### Play Store downloads over QUIC (2026-12-02, same machine)

Play Store downloads crawled (82 MiB in about 3 min) while other
downloads inside Android were fast. Measured while Play downloaded a
558 MB game, 434 MB of it one asset pack: Android's own
counters four times a second (`/proc/net/dev`, `/proc/net/snmp`,
`/proc/net/udp` through `adb shell`), Play's log (`logcat`, tag
`Finsky`), and a throwaway QUIC client of our own (Rust and quinn, one
static binary, run on the desktop and inside Android from
`/data/local/tmp`).

| Check | Result |
|---|---|
| Play over QUIC | ❌ Each connection starts fast, then takes in exactly 64 KiB (54 or 55 packets) every half second to a second: about 64 KiB/s per file, 52 MB of the asset pack in 200 s |
| Where it waits | Play's own QUIC client, the Cronet it carries ("Device is ineligible for platform Cronet and will use embedded Cronet instead"). It acknowledges each 64 KiB at once (a packet back for every eight in), then lets in nothing more until the next 64 KiB, so the server waits on Play's flow control, not on lost packets |
| Drops | ✅ None: Android's sockets (`RcvbufErrors` 0, no socket drops), its link, the host's uplink, connection tracking and ARP cache |
| The server | ✅ Play's own link for the asset pack, from the same server (a Google cache inside the ISP): 24 MB/s over TCP and over QUIC, from the desktop and from inside Android |
| QUIC through Waydroid's network | ✅ Our client inside Android: 33 MB/s from another of the ISP's cache servers, no packet lost |
| Play with UDP 443 blocked for Android | ✅ Play falls back to TCP: the rest of the asset pack (294 MB) in 53 s, 5.6 MB/s on average and 8 MB/s at the end |
| Android holding Play back | ✅ No: Play's processes are in the foreground group (`fg`) with the normal timer slack (50 µs) |

Not found: why Play's QUIC client lets so little in at a time here. The
workaround is a host rule that rejects UDP port 443 from Android, so
its apps fall back to TCP, as every QUIC client does. By hand, until a
reboot:

```fish
sudo nft add table inet zxtest
sudo nft add chain inet zxtest fwd '{ type filter hook forward priority -10; }'
sudo nft add rule inet zxtest fwd ip saddr 192.168.240.0/24 udp dport 443 reject
sudo nft delete table inet zxtest   # removes it
```

zx-player's Settings offer the same block, kept across reboots (§6.18).

Play's first request for the asset pack also got HTTP 503 from
Google's download server after four redirects, and Play retried 9 s
later. That was a passing server error, apart from the slowness.

### A second app, and a resize, with waydroid-nvidia's hwcomposer (2026-12-03, same machine)

On the desktop (DP-1, workspace 1, the maintainer away), the dev build of
the window against the installed daemon, Android on waydroid-nvidia's
glibc-shim (`/var/lib/waydroid/nv/guest/vendor/lib64/hw/hwcomposer.waydroid.so`,
not the image's own), adb's logcat running.

**A second app over an open one ends Android's display.** With Calculator
open, `zxctl launch` of Settings or of Clash of Clans, three times of
three:

```
hwcomposer: Making inactive window snapshot for 174
wayland-hwc: wp_viewport#34: error 2: source 0,0, 2400x1334 extends outside attached buffer 2400x75
hwcomposer: Wayland connection lost (protocol error: interface wp_viewport id 34 code 2); hwcomposer exits with status 75 so that init restarts it and SurfaceFlinger
```

The hwcomposer commits a surface whose viewport source is the whole
screen while its buffer is the 75-pixel navigation bar's. Qt Wayland
Compositor checks the source against the buffer at every commit
(`wp_viewport.out_of_buffer`) and ends the client. Android's framework
then restarts (`Android with user 0 is ready` again in the session's log),
every tab is gone, the window still says Running, and adb answers no more
until Android is restarted. That is what the maintainer saw as "the
display crashes" with Clash of Clans, whose Play Games sign-in is a second
task. Focus leaving the window and coming back, and a desktop toast over
it, did nothing to Calculator. Two apps open worked on 2026-12-01 with the
image's own hwcomposer (frontend.md, "F7: as built"), which has the same
snapshot (`snapshot_inactive_app_window` in both binaries), so the
difference is in the fork's, not looked into further. Not tried: the same
on Hyprland itself, without zx-player's window.

**Fixed in the window** the same day (`bc69802`): a viewporter of its
own that never checks the source against the buffer
(`frontend/src/viewporter.h`). A Qt Quick compositor creates Qt's
viewporter itself (`QWaylandQuickCompositor`'s constructor), whose global
comes after any other, and the hwcomposer uses the last one it sees: the
window's first try, with both globals up, changed nothing, so Qt's is now
deleted once it has joined the compositor's extensions. With that, on the
desktop: Calculator, then Settings, then Clash of Clans, each in its tab,
`Making inactive window snapshot` twice in the log and no connection
lost, and a click on Calculator's tab brought it back live. A headless
`cage` doesn't show the fault at all: there the hwcomposer makes no
snapshot, and the old build passes too.

**Deleting Qt's viewporter crashed the window when it closed** (found
later that day, from a core dump of every exit since `bc69802`): the
compositor owns it and deletes it again. Since then Qt's stays, and a
global filter on the display (`wl_display_set_global_filter`, which Qt
doesn't use) hides every `wp_viewporter` global but the window's own
from clients. Checked offscreen with `WAYLAND_DEBUG=server`: Android's
registry lists one `wp_viewporter`, it binds it and sets its sources
through it, and the window exits cleanly, with and without Android.
**Not checked again:** the second app's snapshot on the desktop, which
only shows there.

**A configure of another size doesn't resize Android.** The window sent
Android's toplevel a configure at the stage's new size (branch
`wip/resize-follows-window`). `waydroid.display_width` and `height`
followed, and Android's touch device was made anew, but `wm size` and
the buffers stayed 2400×1334, and a tap on Calculator's 7 no longer
reached it. The hwcomposer says why at its start:

```
hwcomposer: display resize: the Android display keeps the size it was calibrated with; ro.vendor.composer.safe_primary_reconnect is not set, so this vendor image's composer HAL is not known to survive a display reconnect while frames are in flight, and none is sent
```

Its binary also has "the Android display follows the window (…; settled
after persist.waydroid.resize_settle_ms…)" and
`persist.waydroid.display_modes`, so it can follow a window where that
property is set. Not tried: setting it (root, and the fork calls it
unsafe on this image), and the image's own hwcomposer. Android's own
`wm size 1552x856` over adb did lay Android out anew, drawn into the same
2400×1334 buffers.

**A launch right after boot can be lost (2026-12-03).** `waydroid app
launch` about 60 ms after `sys.boot_completed=1` exited 0 and Android
showed no window for the app in 3 of 7 boots (Calculator, headless, in
the window's own compositor); 3 s after the boot it never failed in 5,
and an app launched after the lost one opened normally. Why isn't known:
Android's home is still starting then. The daemon therefore waits until
2.5 s after the boot it saw before `LaunchApp` runs the CLI
(`BOOT_SETTLE`, `apps::launch`), not after a thaw; 14 of 14 boots since.

### After the maintainer's tests of `0e6178c` (2026-12-03, same machine)

Waydroid 1.6.3 with waydroid-nvidia, RTX 3090 Ti, Hyprland; the dev
daemon and window, Android on the free monitor.

| Check | Result |
|---|---|
| `RemoveApp` over adb | ✅ The maintainer, from the installed window: gone without Android's dialog |
| `zxctl adb test` | ✅ Android 13 answers through the daemon's server and key |
| `zxctl adb navbar-off` | ✅ No bar, `navigation_bar_height` 0, apps get the space; `navbar-on` brings three buttons back |
| `qemu.hw.mainkeys` through `SetTuning` | ❌ Never took; removed |
| The frame limit, 60 on a 165 Hz monitor | ✅ after a fix: Android reports 60 Hz, a `requestAnimationFrame` page reads 60.0 |
| The counter | ✅ 60 with that page, also while the window hasn't the keyboard |
| `zx-player --launch <pkg>` with Android off | ✅ after two fixes: Android starts, the app opens |
| A 3D game | ❌ none seen playing, see below |

* **Why the limit did nothing:** Qt's output kept a mode of its own
  beside ours (the window's first size at the monitor's rate, here
  `960×640@165000`), and waydroid-nvidia's hwcomposer took its rate from
  that one. With ours the only mode advertised, Android paces itself by
  it. The window also holds its frame callbacks to the limit.
* **Android's layers are subsurfaces** of its window's surface with this
  hwcomposer; the window's own surface is committed each frame as well.
* **3D games.** Three different failures, none of them the window's:
  * Honkai Star Rail (ARM, libndk) aborts inside
    `libndk_translation` with "Guest call didn't restore sp". Known
    upstream (Waydroid's issues 2081 and 2091), where libhoudini is the
    workaround named. **With libhoudini** (installed from `zxctl
    translation libhoudini` the same evening, venus mode): no abort,
    the title scene draws in 3D (25 frames a second on the counter
    while it downloads its resources), the process stays up. Not seen
    past the login, which is the maintainer's.
  * In the driver mode of the maintainer's own tests (00:06 to 00:46)
    the crashes were surfaceflinger aborting on `DEAD_OBJECT` in
    `HidlComposer::createLayer`: the hwcomposer service had died under
    it. Why it died isn't known; it wasn't reproduced.
  * In `venus` mode (set by the maintainer at 18:00) Clash of Clans
    (x86_64, ANGLE on Vulkan, "NVIDIA Virtio-GPU Venus") stays alive
    and commits 60 frames a second, all black, with
    `eglMakeCurrentImpl … error 3009 (EGL_BAD_MATCH)` in logcat.
  3DMark working fits the first and third: it is neither translated
  nor on ANGLE's path the same way. Still to try, each the
  maintainer's (the mode needs the password): libhoudini for ARM
  games, and the modes `nvidia-prolapse` and `glibc-shim` with an
  x86_64 game, watching `logcat` for the hwcomposer.
* **Both games play in glibc-shim mode** (the maintainer, the same
  evening, the installed window): Honkai Star Rail with libhoudini at
  60 frames a second, the game's most, with mapped controls; Clash of
  Clans at 60, the mouse as a finger. So the black screen belongs to
  venus mode and the abort to libndk; the night's hwcomposer deaths
  didn't come back. The D-pad felt "a little clunky" in both.
* **Android without a network, once.** On the first start after the
  switch to libhoudini Android took its DHCP lease and then answered
  neither ARP nor IPv6 on `waydroid0`; the game showed its network
  error and adb had no route. A stop and start cured it and it didn't
  come back in two more starts. Cause not known.

