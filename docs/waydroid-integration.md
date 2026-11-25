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
  **Any method call auto-starts the container service.** That is not the same
  as starting the LXC container.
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

### 2.3 What Waydroid does *not* expose on D-Bus

* There is no state-change signal on either bus. The only events are
  name-owner changes. We **poll `GetSession`** (cheap) and watch
  `NameOwnerChanged` for `id.waydro.Session` and `id.waydro.Container`.
* There is no "Android booted / user unlocked" event. That is an internal binder
  callback into the session process (`tools/services/user_manager.py:133-152`,
  via `IUserMonitor`). Only one process can register it, and the session
  already does. See the readiness heuristics in §6.
* No app or prop operations (see §4).

---

## 3. CLI commands

Entry point dispatch: `tools/__init__.py:57-144`. Argument definitions:
`tools/helpers/arguments.py`.

**Global caveats for parsing:**
* Most failures **still exit 0**. Actions catch `DBusException` and only log
  (e.g. `app_manager.py:37-38`, `prop.py:21-22`). The "not initialized" check
  prints and `return 0` (`tools/__init__.py:52-55`). Only uncaught exceptions
  give exit 1 (`:151-169`). **We must parse output, not exit codes.**
* Log lines at INFO and above go to **stdout** as `[HH:MM:SS] message`
  (`tools/helpers/logging.py:17-29,69-70`). Use `-q`/`--quiet` (`arguments.py:156`)
  to suppress them when only data output is wanted. But then errors become
  invisible, so for milestone 1 we keep logs on and match known error strings.
* Every invocation is a full Python startup that imports dbus, gi and gbinder.
  Expect about 200–500 ms per call.

| Command | Root? | Ref | Behaviour that matters to us |
|---|---|---|---|
| `waydroid status` | no | `actions/status.py:8-26` | Human-readable. Calls `GetSession`. Prints `Session:\tRUNNING/STOPPED`, `Container:\t<state>`, IP, user, display. **We use D-Bus directly instead.** |
| `waydroid session start` | no (**must not** be root) | `__init__.py:66-68`, `session_manager.py:40-110` | **Blocks for the session's lifetime.** It calls `ContainerManager.Start` itself. |
| `waydroid session stop` | no | `session_manager.py:118-122` | Calls `SessionManager.Stop`. If that fails it falls back to `ContainerManager.Stop(true)`. |
| `waydroid container start\|stop\|restart\|freeze\|unfreeze` | **yes** (`__init__.py:74-75`) | `__init__.py:74-88` | `container start` *is the system service* (blocks). The others are local lxc calls. Use D-Bus `Stop/Freeze/Unfreeze` instead (no root needed). |
| `waydroid app list` | no | `app_manager.py:92-116` | Output per app: `Name: <n>\npackageName: <p>\ncategories:\n\t<cat>…` (`:105-109`). It drops `action`, `launchIntent` and `component*` fields. Unfreezes, then refreezes if frozen. On no session it prints `[..] WayDroid session is stopped`, exit 0. |
| `waydroid app install <apk>` | no | `app_manager.py:14-38` | Copies to the **fixed path** `~/.local/share/waydroid/data/waydroid_tmp/base.apk`, then `IPlatform.installApp("/data/waydroid_tmp/base.apk")`, then deletes it (`:23-33`). **Concurrent installs race on that file, so the daemon must serialize them.** The result code of `installApp` is not checked. |
| `waydroid app remove <pkg>` | no | `app_manager.py:40-60` | Logs `Failed to uninstall package: <pkg>` on non-zero (`:52-53`). |
| `waydroid app launch <pkg>` | no | `app_manager.py:62-90` | Sets `waydroid.active_apps`, `launchApp`, and `policy_control` (immersive mode depends on `persist.waydroid.multi_windows`). ⚠ **If no session is running, the CLI process *becomes* the session** (`maybeLaunchLater`, `:70-72`, `background=False`) and blocks forever. The daemon must make sure the session is up before calling it. |
| `waydroid app intent <action> <uri>` | no | `app_manager.py:134-153` | Same "becomes the session" hazard. |
| `waydroid prop get <key>` | no | `actions/prop.py:6-22` | Prints the value, or nothing if empty. Runtime prop through binder. |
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

### Per-user (`$XDG_DATA_HOME`, default `~/.local/share`)

| Path | Ref | Use |
|---|---|---|
| `~/.local/share/waydroid/` | `config/__init__.py:71` | User state. |
| `~/.local/share/waydroid/data/` | `config/__init__.py:72`, bind-mounted as Android `/data` (`lxc.py:213-214`) | |
| `~/.local/share/waydroid/data/icons/<pkg>.png` | `user_manager.py:22,120` | **App icons**, so the frontend can show them without binder. |
| `~/.local/share/waydroid/data/waydroid_tmp/base.apk` | `app_manager.py:23-33` | APK install staging (fixed name). |
| `~/.local/share/applications/waydroid.<pkg>.desktop` | `user_manager.py:18,99,117-131` | Created for every app with category `android.intent.category.LAUNCHER`. Synced on user unlock (`:133-152`) and on package changes (`:154-162`). `NoDisplay=true` for a hardcoded list of system apps (`:24-40,124-125`). **This is a usable offline app list and an inotify-able change signal.** |

---

## 6. Design consequences (proposed changes to the architecture)

1. **"Container start/stop" isn't a real user-level operation.** The LXC
   container only starts through a session's `ContainerManager.Start`, and
   that call checks the caller's pid (§2.1). The container *service* is
   D-Bus-activated by any call. So our API exposes **session start/stop** as
   the main verbs, plus `Freeze`/`Unfreeze` and a "stop container" that maps
   to `ContainerManager.Stop(true)`.
2. **The daemon spawns `waydroid session start` as a detached child**
   (`setsid`, so it isn't exposed to SIGHUP, and stdout goes to a log file). It
   tracks liveness **by the `id.waydro.Session` bus-name owner**, not by the
   child pid. That way a session started from a terminal, or one that outlives
   a daemon restart, is still seen correctly. Stopping always goes through
   `SessionManager.Stop`.
3. **The daemon must run as a systemd user service in the graphical session**,
   for `WAYLAND_DISPLAY` and `XDG_RUNTIME_DIR`. If the env is missing, the
   daemon must report that clearly instead of letting the session exit 0.
4. **Hybrid transport inside the Waydroid backend:** zbus proxies for state and
   lifecycle; the `waydroid` CLI (with timeouts and output parsing) for apps
   and props in milestone 1; libgbinder later if needed. None of this leaks
   into our API.
5. **Guard the CLI hazards:** never run `app launch/intent` without a live
   session, serialize `app install`, put a timeout on every CLI call (binder
   wait loop), and treat known log strings (`WayDroid session is stopped`,
   `Failed to access IPlatform service`, `Waydroid is not initialized`) as
   errors.
6. **Readiness ≠ running.** A session can be RUNNING while Android is still
   booting, and then app calls block. Heuristic for milestone 1:
   `waydroid prop get sys.boot_completed` == `1`. Expose it as a separate
   `Ready` property.
7. **App list fallback:** when the session is down, the backend can list apps
   from the `.desktop` files (launcher apps only, last-known state) and mark
   the result as cached.
8. **Redroid fit:** Redroid has no Wayland session, no D-Bus and no
   freeze-by-session. It is driven through docker/podman + adb. The `Backend`
   trait therefore talks in generic terms (`start`, `stop`, `state`, `apps`)
   with optional capabilities (`freeze`), not in Waydroid's session/container
   split.
