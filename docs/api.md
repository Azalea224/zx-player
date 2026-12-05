# zx-player daemon D-Bus API (v1)

Status: **approved with changes (2026-11-25)**. The design rationale is in
[`waydroid-integration.md` §6](waydroid-integration.md#6-design-consequences-decisions-for-the-daemon).

## Placement

| | |
|---|---|
| Bus | **session bus** (the daemon runs as `systemd --user` unit, part of `graphical-session.target`) |
| Well-known name | `io.github.Azalea224.ZxPlayer` |
| Object | `/io/github/Azalea224/ZxPlayer` |
| Interface | `io.github.Azalea224.ZxPlayer.Manager1` (versioned. A breaking change means `Manager2`, served alongside) |
| Standard ifaces | `org.freedesktop.DBus.Properties` (with `PropertiesChanged`), `Introspectable`, `Peer` |

The frontend talks **only** to this interface. It never sees Waydroid names or
paths, except icon file paths, which are plain files.

## Properties (read-only)

`State`, `Ready`, `LastError`, `Gpu`, `Display` and `Background` emit `PropertiesChanged`. `Backend`,
`Version` and `Capabilities` never change while the daemon runs (introspection annotates
them `org.freedesktop.DBus.Property.EmitsChangedSignal` = `const`).

| Name | Type | Meaning |
|---|---|---|
| `Backend` | `s` | `"waydroid"` (later `"redroid"`) |
| `Version` | `s` | The daemon's own version, e.g. `0.3.1`. A package update replaces the binary but restarts no user service, so a window can be newer than the daemon it talks to: it compares this with its own version and offers to restart the unit. Daemons up to 0.3.0 have no such property, which a client takes for "older". |
| `State` | `s` | One of `unavailable`, `uninitialized`, `stopped`, `starting`, `running`, `frozen`, `stopping`. See the state machine below. |
| `Ready` | `b` | Android has finished booting and the user is unlocked, so app calls will succeed. Only meaningful in `running` / `frozen`. **`frozen` is the normal idle state** (Android auto-suspends when no app window is open), so `Ready` must be known while frozen too. When a session is first seen (daemon start, adoption) it is inferred **without waking Android**: `true` if a `waydroid.*.desktop` file changed after the session started (the session rewrites them on unlock), otherwise `false` until polling while `running` confirms it. It survives `running ↔ frozen` and drops when the session goes down or is replaced. Details: integration doc §6.9. |
| `Capabilities` | `as` | Optional features this backend supports, e.g. `freeze`, `install`, `remove`, `props`, `launch`, `cached-list`, `display`. The frontend hides UI for anything missing. Waydroid reports `launch`, `install`, `remove`, `cached-list`, `display`, `images`, `network`, `translation`, `tuning`, `stores` and `background`, and `adb` where adb is installed. The daemon itself adds `update`, whatever the backend. |
| `LastError` | `s` | Human-readable reason for the most recent failed transition (empty if none), e.g. no Wayland socket, not initialized, session unit failed. |
| `Gpu` | `s` | How Android renders: `GetStatus`'s `gpu`, i.e. `hardware`, `software`, `mixed` or `unknown`, and `""` until known (it is fetched once per session, shortly after the session is first `running` and `Ready`). GUIs should warn on `software` and `mixed`: apps render on the CPU. |
| `Display` | `s` | The display Android draws on: `GetStatus`'s `wayland_display` for Waydroid, the session's Wayland socket as it was given (a name in the user's runtime directory, or a path), and `""` while there is no session. A window that started Android with `StartOn` sees whether the session draws on its own socket. |
| `Background` | `s` | How far Android is put to rest while its window isn't in use (`SetBackground`, since the version after 0.4.1): `""`, `muted` or `frozen`. It goes back to `""` by itself when an app is launched, when Android stops, and when the client that asked leaves the bus. Daemons up to 0.4.1 have no such property, which a client takes for `""`. |

`State` mapping for Waydroid. The checks are evaluated top to bottom, and the
root container service is **never** D-Bus-activated by a status check.

| Our state | Waydroid evidence |
|---|---|
| `unavailable` | `id.waydro.Container` is not owned **and** not in `ListActivatableNames`, or `waydroid` is not on `PATH` |
| `uninitialized` | `/var/lib/waydroid/waydroid.cfg` or `rootfs/` missing, or `GetSession` raised "Waydroid is not initialized" |
| `stopping` | we issued a stop and the session name/unit hasn't gone yet |
| `starting` | unit `zx-waydroid-session` is activating/active but `id.waydro.Session` has no owner yet, or LXC isn't RUNNING yet |
| `stopped` | `id.waydro.Container` not owned (no call made), or `GetSession()` returns `{}` |
| `running` | `GetSession().state == RUNNING` |
| `frozen` | `GetSession().state == FROZEN` |

| From | To | Trigger |
|---|---|---|
| `stopped` | `starting` | `Start` |
| `starting` | `running` | session up, LXC RUNNING |
| `starting` | `stopped` | session unit failed (`LastError` set) |
| `running` | `frozen` | `SetBackground("frozen")`, `Freeze`, `InstallApk`/`RemoveApp` freezing again what they woke, or *ext*: Android suspend (`suspend_action=freeze`) |
| `frozen` | `running` | `SetBackground` with another level, `Unfreeze`, implicit unfreeze before `LaunchApp`/`InstallApk`/`RemoveApp`, or *ext*: another Waydroid client |
| `running`/`frozen`/`starting` | `stopping` | `Stop` |
| `stopping` | `stopped` | session name and unit gone |
| `running` | `starting` | *ext*: Android reboot / OTA upgrade (LXC restarted) |
| `running`/`frozen` | `stopped` | *ext*: Android shutdown, suspend with `suspend_action=stop`, session killed, `waydroid session stop` elsewhere |
| `stopped` | `running` | *ext*: a session started outside zx-player (adopted) |
| any | `unavailable`/`uninitialized` | re-probe finds Waydroid missing or uninitialized |

Edges marked *ext* happen without any call to us. Waydroid's container
service performs them when Android asks it to (integration doc §2.4). Clients
must treat every state as possibly externally entered.

## Methods

The **Done** column marks what the daemon implements. Every other method exists
in the interface and returns `io.github.Azalea224.ZxPlayer.Error.NotSupported` until
it is implemented, except `InstallApkFd`, which isn't in the interface yet.

| Method | Signature | Done | Semantics |
|---|---|---|---|
| `GetStatus` | `() → a{sv}` | ✅ | Snapshot with a **fixed key set: every key is always present**, whatever the state. Core: `backend` s, `state` s, `ready` b, `last_error` s. Waydroid details, all `s` and `""` when unknown: `session_unit`, `session_owner` (`"zx-player"`/`"external"`), `session_user`, `session_pid`, `session_start_usec`, `wayland_display`, `xdg_data_home`, `waydroid_data`, `lcd_density`, `ip_address`, `gpu`, `gpu_egl`, `gpu_vulkan`. Meant for CLIs and debugging. GUIs should use properties. **GPU:** `gpu_egl`/`gpu_vulkan` are Android's runtime `ro.hardware.egl`/`ro.hardware.vulkan`. `gpu` is `hardware`, `software` (CPU rendering: `swiftshader`, `pastel`, `lavapipe` or `llvmpipe` on the GLES path; with `egl=angle` GLES runs on Vulkan, so the Vulkan driver decides), `mixed` (GLES on the GPU, Vulkan on the CPU) or `unknown`. They are fetched **once per session, the first time it is `running` and `Ready`**, never while frozen and never polled. So they stay `""` until then, e.g. for a session discovered frozen until something thaws it. Frontends should warn on `software`/`mixed`, from the `Gpu` property. |
| `Start` | `() → ()` | ✅ | Idempotent. If a session already exists, ours or external, it is adopted. Otherwise it starts the transient unit. Returns once `State == running` (Android may not be `Ready` yet), or errors after 90 s. |
| `StartOn` | `(s display) → ()` | ✅ | `Start`, with Android drawing on the Wayland socket `display` instead of the daemon's own display: a window that is a compositor shows Android inside itself (frontend.md, F7). `display` must be a plain name in the user's runtime directory (`XDG_RUNTIME_DIR`), there a socket and the user's, otherwise `InvalidArgument`. A session already on it is adopted; one on another display gives `Busy`, saying which. **The session belongs to the caller:** when the caller's bus connection closes, the daemon stops it if it still draws on `display`, since Android's display ends with the compositor (integration doc §6.16). A later successful `StartOn` takes the session over. Capability `display`. |
| `Stop` | `() → ()` | ✅ | Idempotent. Stops the session, ours or adopted, which also stops the container. Returns once `State == stopped`. |
| `Freeze` / `Unfreeze` | `() → ()` | | `ContainerManager.Freeze/Unfreeze`. |
| `ListApps` | `() → aa{sv}` | ✅ | One dict per app. Keys: `package` s, `name` s, `categories` as, `launchable` b, `icon` s (absolute path from the session's `waydroid_data`, empty if missing). Requires `running` or `frozen` (a frozen container is unfrozen for the duration by the CLI and re-frozen). Otherwise `NotRunning`. **If `running && !Ready`, it waits for `Ready` (up to 60 s, then `Timeout`)** instead of listing. Before boot completes, Android returns a partial list (seen on hardware: 1 app vs 15). If the state leaves `running` while waiting, the normal rules apply. Clients should raise their method timeout above 60 s. |
| `ListCachedApps` | `() → aa{sv}` | ✅ | The launcher apps as the backend last recorded them, **without asking Android**: it never wakes a frozen Android, and it answers in every state, also while Android is off. The keys of `ListApps`, with `categories` `["android.intent.category.LAUNCHER"]` and `launchable` true. For every package, launcher or not, use `ListApps`. Capability `cached-list`. **Waydroid:** the session's launcher entries, `<xdg_data_home>/applications/waydroid.<package>.desktop`, which outlive the session and which `AppsChanged` follows while a session exists. With no session, the entries under the daemon's own `XDG_DATA_HOME` (by default `~/.local/share`), the one the session it would start gets: the apps of the Android that `Start` would boot. No entries yet, no apps. Details: integration doc §6.11. |
| `LaunchApp` | `(s package) → ()` | ✅ | Requires `running`/`frozen` with a live session process, otherwise `NotRunning`. **Never spawns a session.** **Unfreezes first** if frozen, and doesn't freeze again. If `running && !Ready`, waits for `Ready` like `ListApps` (60 s, then `Timeout`). `InvalidArgument` if `package` isn't a valid package name or isn't installed. Returns once Android has been asked to start the app. The window appears shortly after. |
| `InstallApk` | `(s path) → s package` | ✅ | `path` must be an **absolute** path to a regular file the daemon can read, and an APK whose manifest declares a valid package name. Otherwise `InvalidArgument`, before anything is queued. Then the same rules as `LaunchApp`: `NotRunning` without a live session, **unfreezes first**, waits for `Ready`. If it had to unfreeze, it **freezes again** when done, whatever the result, unless an app window is open or a `LaunchApp` overlapped it (Android wouldn't suspend again by itself, integration doc §6.5). Serialized internally: concurrent calls queue, in arrival order, together with `RemoveApp` calls. Waydroid ignores Android's install result, so the call **confirms** it (up to 30 s): a new package must appear in the app list, and an updated launcher app must get its launcher entry rewritten. `Failed` without that evidence (e.g. incompatible APK, update signed with another key). A reinstall of a package without a launcher entry can't be confirmed and counts as success. `Timeout` if `waydroid app install` takes over 3 min (Android may still finish). Returns the package name from the APK's manifest, the name `ListApps` and `LaunchApp` use. Long-running, so clients should raise their method timeout (≥ 5 min, more when several installs queue). Details: integration doc §6.13. **An app that comes as several APKs** (since the version after 0.4.1): `path` may also be a zip archive of one app's base APK and split APKs at its top level, which is what an `.xapk`, `.apks` or `.apkm` file is (told by its content, not its name), with the app's expansion files under `Android/obb/<package>/` if it has any. It is unpacked into the daemon's cache, installed as one app through Android's package manager over the adb channel (`adb install-multiple`, within 10 min), its expansion files are copied to Android's `Android/obb/<package>/` (each within 20 min), and the unpacked files are removed however it ends. Of the splits with native code only the ones for the best ABI Android reports go in; every screen and language split does. It needs the capability `adb`: `Unavailable` without adb or where the channel can't be opened, saying which. `InvalidArgument` for an archive that isn't one app (no base APK, two apps, a split twice), that is too large (16 GiB unpacked), that is a bundletool APK set, or that has a member whose name points outside it (`..`, an absolute path), before anything is unpacked for the last three. `NotRunning`, the unfreeze, the wait for Ready, the freeze afterwards and the queue are as for an APK; the result is Android's own, so nothing is confirmed by looking: `Failed` with the package manager's words (`Failure [INSTALL_FAILED_…]`), and `Failed` saying so when the app went in but a data file didn't. Clients should raise their method timeout further for these (the frontend's is 90 min). Details: integration doc §6.24. |
| `InstallApkFd` | `(h fd) → ()` | later | For sandboxed clients. |
| `RemoveApp` | `(s package) → ()` | ✅ | **With the capability `adb`** (adb is installed) the daemon removes the package through Android's package manager (`pm uninstall` over its adb channel, integration doc §6.21): no dialog, it returns when done, `Failed` with Android's words when it refuses (system apps), and **the frontend asks the user first**. Where that channel can't be opened after all, and without the capability, the rest of this row holds: **the user confirms it in Android's own uninstall dialog**, so the frontend shouldn't ask first (with the capability and no channel the user is asked twice). `InvalidArgument` if `package` isn't a valid package name. Then the same rules as `LaunchApp`: `NotRunning` without a live session, **unfreezes first**, waits for `Ready`. `InvalidArgument` if the package isn't in the app list. Then it shows the dialog ("Do you want to uninstall this app?", Cancel, OK) and **waits for the answer**. **Where:** with an Android app window open, inside that window (the app on top in Android, wherever its window is, so the frontend should point the user to it); with none open, over the app's **App info** page, in a new Android window. Ok once the app is gone. **`Cancelled`** once the dialog has closed and the app is still installed 5 s later: Cancel, BACK, or anything that closed it, and also an OK that Android couldn't carry out (e.g. for a system app). **`Timeout`** if there's no answer within 5 min: the dialog stays up, and a later OK still removes the app, which `AppsChanged` reports. `Failed` if the dialog doesn't come up. App info, if opened, closes itself after a removal and stays open after a Cancel. If it had to unfreeze, it freezes again like `InstallApk`, so not while App info is open. Queued with `InstallApk` calls, in arrival order: one dialog at a time, and installs wait while it is up. Where the daemon can't see Android's processes (`/proc` mounted with `hidepid`), a Cancel ends in `Timeout` too. Clients should raise their method timeout (≥ 7 min, more when installs queue ahead). Details: integration doc §6.15. |
| `GetImages` | `() → a{sv}` | ✅ | Android's images, from the backend's own records, without asking Android or the network. Every key is always present: `initialized` b, `system_type` s (`VANILLA`, `FOSS` or `GAPPS`, without or with Google apps), `rom_type` s (`lineage`), `system_channel` s and `vendor_channel` s (the update servers), `default_system_channel` s and `default_vendor_channel` s (the backend's own, which a fresh setup uses), `vendor_type` s (`MAINLINE`), `system_datetime` x and `vendor_datetime` x (when the installed builds were made, in seconds since the epoch, 0 if unknown), `preinstalled` b (the images come with the system's packages and can't be changed), `official` b (Waydroid's own update servers, which need no password), `nvidia_setup` b (waydroid-nvidia's setup is installed), `nvidia_mode` s (its driver mode, `""` with Waydroid's own vendor image), `nvidia_native_gl` b, and `job` s (the step of a change in progress, `""` when none). Capability `images`. Details: integration doc §6.17. |
| `CheckImages` | `() → a{sv}` | ✅ | What the update servers offer, read from the network (each file within 30 s): `system` aa{sv}, the newest build of each system type the system channel has; `vendor` a{sv}, the newest build of the installed vendor type; `installed` a{sv}, the installed system build, if the channel still lists it; `update` b, a newer build of the installed system or vendor image exists. A build: `type` s, `version` s (LineageOS's, such as `20.0`), `android` s (such as `13`, `""` if unknown), `datetime` x, `size` t (the download's bytes). `vendor` and `installed` are empty dicts when unknown. `NotInitialized` before Waydroid has images, `Unavailable` for preinstalled ones, `Failed` or `Timeout` when a server can't be read. Capability `images`. |
| `ChangeImages` | `(a{sv} options) → ()` | ✅ | Changes the images, **stopping Android first**, and **returns once the change has started**: `ImagesProgress` and `ImagesFinished` follow it. Options, all optional: `system_type` s, `system_channel` s and `vendor_channel` s (http or https URLs), `update` b (also get newer builds of what is kept), `nvidia_mode` s (a waydroid-nvidia mode, `nvidia-prolapse`, `glibc-shim` or `venus`, or `official` for Waydroid's own vendor image) and `nvidia_native_gl` b. **Waydroid:** the system part goes through Waydroid's initializer (`id.waydro.Initializer.Init`), which downloads and checks the images, keeps Android's apps and data, and asks for an admin password (polkit) for update servers other than its defaults. The driver part runs waydroid-nvidia's setup as root through `pkexec`, which always asks for the password; after a system change with a waydroid-nvidia mode in use, the setup runs again to put its vendor image back. `InvalidArgument` for an unknown option, type or mode, a bad URL, waydroid-nvidia's options without it installed, or nothing to change; `Unavailable` for preinstalled images; `Busy` while a change runs. `Start` and `StartOn` give `Busy` until it ends, and Android isn't started again. Capability `images`. Details: integration doc §6.17. |
| `CancelImages` | `() → ()` | ✅ | Stops the change in progress, which `ImagesFinished` reports as `cancelled`. Waydroid's initializer stops, and the images stay as they were. `NotRunning` without a change, `Busy` during waydroid-nvidia's setup, which runs as root and can't be stopped. Capability `images`. |
| `GetNetwork` | `() → a{sv}` | ✅ | Android's network options, from the backend's own records. Every key is always present: `supported` b (QUIC can be blocked on this machine), `reason` s (why not, in a few words, such as `it needs nftables (nft)`; `""` when it can), `quic_blocked` b (QUIC is blocked for Android, so its apps download over TCP), and `busy` b (a `SetQuicBlocked` is underway). Capability `network`. Details: integration doc §6.18. |
| `SetQuicBlocked` | `(b blocked) → ()` | ✅ | Blocks QUIC (UDP port 443) for Android, so its apps download over TCP, or stops blocking it, and **returns once done**. Play Store downloads crawl over QUIC inside Waydroid (integration doc §7). It needs root, so **it asks for the password** through `pkexec`. **Waydroid:** a drop-in for Waydroid's container service adds an nftables table that rejects UDP port 443 from Waydroid's bridge, now and whenever the service starts. Already as asked: nothing runs, and no password is asked. `Cancelled` when the password dialog was dismissed, `Unavailable` where QUIC can't be blocked (`GetNetwork`'s `reason`), `Busy` while another change runs, `Timeout` without an answer within 5 min, and `Failed` with nft's or systemctl's message, after which nothing has changed. Clients should raise their method timeout (≥ 6 min). Capability `network`. Details: integration doc §6.18. |
| `GetTranslation` | `() → a{sv}` | ✅ | ARM translation for Android on x86: the native bridge that runs ARM-only apps and makes stores offer them. Every key is always present: `supported` b (a layer can be installed here), `reason` s (why not, in a few words; `""` when it can), `installed` s (the installed layer's id, `""` when none), `recommended` s (the layer for this machine's processor), `android` s (Android's version, read from its system image; `""` if unknown), four lists in the same order, `layers` as (ids: `libndk`, `libhoudini`), `names` as, `sources` as (where each is downloaded from, such as `github.com/owner/repository`) and `sizes` at (the downloads' bytes), and the change underway: `job` s (`stopping`, `downloading`, `unpacking` or `installing`; `""` when none), `done` t and `total` t (the download's bytes, 0 otherwise). Capability `translation`. Details: integration doc §6.19. |
| `SetTranslation` | `(s layer) → ()` | ✅ | Installs the layer `layer` in place of any other, or removes the installed one when `layer` is `""`, and **returns once done**. Android is **stopped** first. Installing **downloads** the layer's archive from the source `GetTranslation` names (proprietary software the daemon never ships; checked against a pinned SHA-256), then **asks for the password** through `pkexec` to copy it into the backend's system overlay and set Android's properties; ARM apps run from Android's next start. `GetTranslation`'s `job`, `done` and `total` tell how far it is: poll them. Removing with nothing installed does nothing. `InvalidArgument` for an unknown layer, `Unavailable` where no layer can be installed (`GetTranslation`'s `reason`), `Busy` while another change runs, `Cancelled` when the password dialog was dismissed (nothing has changed), `Timeout`, and `Failed` with the reason (the download, a wrong checksum, or the backend's own message). Clients should raise their method timeout (≥ 45 min: the download may take 30). Capability `translation`. Details: integration doc §6.19. |
| `ListStores` | `() → aa{sv}` | ✅ | The app stores the daemon can add to Android, for images without the Play Store: F-Droid (`fdroid`), Aurora Store (`aurora`) and Obtainium (`obtainium`). One dict a store, every key always present: `id` s (what `InstallStore` takes), `name` s, `package` s (its app's package), `summary` s (what it is, in a line), `source` s (where its APK is downloaded from, such as `f-droid.org`), `installed` b (its app is among the launcher apps, as `ListCachedApps` has them), `reason` s (why it can't be installed on this machine, such as `it needs curl`; `""` when it can) and `job` s (the step of its install in progress: `downloading`, `checking` or `installing`; `""` when none). Answers in every state, asks neither Android nor the network. A store installed or removed shows after `AppsChanged`. Capability `stores`. Details: integration doc §6.23. |
| `InstallStore` | `(s id) → s package` | ✅ | Downloads the store's APK from its project's own address (`curl`, HTTPS only, within 10 min), **checks who signed it**, installs it as `InstallApk` does, and **returns the installed package once done**. The check: the APK must declare the store's package, and every signer its v2 and v3 signatures name must have the certificate the project publishes (its SHA-256 is pinned in the daemon); Android then verifies the signature against that certificate, as for every install. Anything else is `Failed` with what was found, and nothing is installed. The pin is the certificate and not the file, so a store's newer release installs too. `InvalidArgument` for an id `ListStores` doesn't list, `Unavailable` where a tool is missing (`reason`), `NotRunning` unless Android is up (asked before anything is downloaded; nothing is started), `Busy` while another store is being installed, `Timeout` when the download takes too long, then `InstallApk`'s errors. The download is deleted afterwards. Capability `stores`. |
| `GetAdb` | `() → a{sv}` | ✅ | The daemon's adb channel into Android, its way to do what the backend has no interface for. Every key is always present: `supported` b (adb is installed), `reason` s, `address` s (adbd's `address:port` while a session is up, `""` otherwise: also what the user's own tools connect to) and `authorized` b (the daemon's key is among the ones Android takes without asking). Starts and thaws nothing. Capability `adb`. Details: integration doc §6.21. |
| `TestAdb` | `() → s` | ✅ | Opens the channel and returns Android's version as it answers, e.g. `13`: the whole way in, for checking it by hand. The first call makes the daemon's key and lists it in Android's. `NotRunning` unless Android is running, awake and Ready (nothing is started or thawed), `Unavailable` without adb, where Android's key list can't be written, or when Android doesn't take the key, `Timeout`, `Failed`. Capability `adb`. |
| `SetShowTouches` | `(b shown) → ()` | ✅ | Draws every finger on Android's screen, or stops: Android's developer options "Pointer location" and "Show taps", set over the adb channel, at once. For seeing what an app's controls touch. Android keeps it across restarts. Errors as `SetNavigationBar`'s. Capability `adb`. |
| `SetNavigationBar` | `(b shown) → ()` | ✅ | Shows or hides Android's own navigation bar, **at once and without the password**, over the adb channel: hidden, apps get its space and a swipe from the screen's edge is no Back gesture. Android keeps it across restarts. `NotRunning` unless Android is up and Ready, `Unavailable` where the channel can't be opened, `Failed` with Android's words. Capability `adb`. Details: integration doc §6.21. |
| `GetDensity` | `() → a{sv}` | ✅ | The density Android says it draws with now, asked over the adb channel (`wm density`): `physical` u (the one it booted with, which is `GetTuning`'s `density` where that is set) and `override` u (the one set over it at run time, by `SetDensity` or anyone's `wm density`; 0 for none). `NotRunning` unless Android is up and Ready, `Unavailable` where the channel can't be opened, `Failed` when Android's answer isn't understood. Capability `adb`. Details: integration doc §6.25. |
| `SetDensity` | `(u dpi) → ()` | ✅ | Sets the density Android draws with, **at once, without the password and without stopping Android**, over the adb channel: `wm density <dpi>` for 72 to 640, `wm density reset` for 0, which leaves the one Android booted with. Android keeps it across restarts, and **it wins over `SetTuning`'s `density`**, which only decides what Android boots with: a client that offers both shows the override where there is one, and takes both out for "Android's own" (`SetDensity(0)`, then `SetTuning` with `density` 0 if `GetTuning` has one). Android is asked first and sent nothing when it already has the density, so telling it again costs one question. `InvalidArgument` for a density out of range, `NotRunning` unless Android is up and Ready, `Unavailable` where the channel can't be opened, `Failed` with adb's words, or when Android says afterwards that it hasn't taken it. Capability `adb`. Details: integration doc §6.25. |
| `SetBackground` | `(s level) → ()` | ✅ | The background mode, for a window that isn't in use (since the version after 0.4.1): `muted` silences Android, `frozen` puts it to sleep, and `""` undoes both, **awake first, then audible**. **Returns once done**, and the `Background` property says where Android is. **`muted`:** Android's media volume is set to 0 over the adb channel, and the volume it had is written down first (a file in the daemon's data directory, since Android keeps a volume across restarts): `NotRunning` unless Android is up and Ready, `Unavailable` without adb or where the channel can't be opened. An Android that is silent already is left as it is. From `frozen`, it wakes Android and leaves it muted. **`frozen`:** the container is frozen, app windows open or not, as Android's own suspend freezes it with none open; a mute stays, and none is made (a client that wants both asks for `muted` first). **`Busy`, and nothing frozen, while something needs Android awake:** an `InstallApk`, a `RemoveApp` or an `InstallStore` underway (its download included), a `LaunchApp` underway, or Android still starting. `NotRunning` without Android. An Android that is asleep already is left asleep. It needs no adb. **`""`:** unfreezes what `frozen` froze, then gives Android its volume back if the volume is still 0 (one the user changed meanwhile stays). Where Android can't be told now (it stopped, or sleeps by itself), the volume is given back the next time it is up and awake, by this daemon or the next. **The level is the caller's and ends by itself:** when the caller's bus connection closes; when a `LaunchApp` comes, before the app is launched, so an app always opens in an Android that is awake and audible; and with Android, when it stops. A daemon that starts and finds what an earlier one left (a frozen container, a volume owed) undoes it. `InstallApk`, `RemoveApp` and `InstallStore` wake a frozen Android for themselves as always, and leave one that was frozen for the background frozen again. `InvalidArgument` for any other level, `Timeout`, `Failed`. Clients should raise their method timeout (the frontend's is 90 s: an unfreeze, the adb channel, two calls). Capability `background`; muting also needs `adb`. Details: integration doc §6.26. |
| `GetTuning` | `() → a{sv}` | ✅ | Android's properties that zx-player sets for the user. Every key is always present: `supported` b (they can be changed here), `reason` s (why not; `""` when they can), `density` u (the screen's density in dpi that Android boots with, 0 for the image's own; one set at run time with `SetDensity` is not in here), `device` s (the device profile's id: `""` for the image's own, `custom` for values someone set by hand), two lists in the same order, `devices` as (the profiles' ids) and `device_names` as, `reconnect` b (the hwcomposer re-plugs its display when the window's size changes), `reconnect_known` b (this backend's hwcomposer reads that property at all: waydroid-nvidia's; upstream's re-plugs anyway) and `busy` b. Capability `tuning`. Details: integration doc §6.20. |
| `SetTuning` | `(a{sv} options) → ()` | ✅ | Changes them, only the options given: `density` u (0, or 72 to 640), `device` s (a profile's id, or `""`), `reconnect` b. **Returns once done.** Android is **stopped** first, then the daemon **asks for the password** through `pkexec` to write the backend's configuration; Android reads the properties at its next start. Options that change nothing do neither. `InvalidArgument` for an unknown option, a wrong type, a density out of range or an unknown profile (`custom` can't be set), `Unavailable` where they can't be changed (`GetTuning`'s `reason`), `Busy` while this or ARM translation's change runs, `Cancelled` when the password dialog was dismissed (nothing has changed), `Timeout`, and `Failed` with the backend's message. Clients should raise their method timeout (≥ 11 min, the password dialog's limit). Capability `tuning`. Details: integration doc §6.20. |
| `CheckUpdate` | `() → a{sv}` | ✅ | Whether a newer zx-player is out: asks GitHub for the newest release (`api.github.com/repos/Azalea224/zx-player/releases/latest`, through `curl`, nothing sent but the request) and compares it with the daemon's own version. Nothing is downloaded or installed. Every key is always present: `current` s (this daemon's version), `latest` s (the newest release's, without a leading `v`), `newer` b (`latest` is newer, by their dotted numbers), `url` s (the release's page), `install` s (how this zx-player was installed, which decides how it is updated: `pacman` when a pacman package owns the daemon's binary, `appimage` when it runs from an AppImage (`APPIMAGE` is set), otherwise `source`), and `package` s (that pacman package, such as `zx-player-git`, or `""`). `Failed` with a message to show as it is when GitHub can't be reached, refuses for now (its rate limit), or has no release; `Timeout` after 30 s. Clients should raise their method timeout (≥ 40 s). The daemon's own, whatever the backend. Capability `update`. |
| `GetProp` | `(s key) → s` | | Runtime Android property. |
| `SetProp` | `(s key, s value) → ()` | | Runtime only. `persist.*` keys survive restarts, others don't. |

### Signals

| Signal | Args | When |
|---|---|---|
| `AppsChanged` | `()` | The installed apps may have changed: the client re-calls `ListApps`. Debounced: one signal per burst of changes, 300 ms after the last one (at most 2 s after the first). It may come twice for one change. **Waydroid:** the session keeps a launcher entry, `<xdg_data_home>/applications/waydroid.<pkg>.desktop`, for every launcher app, and writes or deletes it when a launcher app is installed, updated or removed, by us or by anyone else (an app store inside Android, `waydroid app install`). The session rewrites all entries when Android unlocks the user at boot, so **expect one signal per boot**, around the time `Ready` turns true. `InstallApk` and `RemoveApp` also emit it for packages without a launcher entry. Changes to apps without a launcher entry made outside zx-player go unseen. Details: integration doc §6.14. |
| `ImagesProgress` | `(s step, s message, t done, t total)` | During `ChangeImages`: `step` is `stopping`, `preparing`, `downloading`, `checking`, `installing`, `configuring` or `driver`, `message` says what happens in words, and `done` and `total` count a download's bytes, 0 otherwise. Waydroid's initializer reports a download every 2 s. |
| `ImagesFinished` | `(s result, s message)` | `ChangeImages` ended: `result` is `changed`, `cancelled` (`CancelImages`, or a password dialog dismissed or refused) or `failed`, with why in `message`. The client reads `GetImages` again. |
| (`PropertiesChanged`) | std | `State`, `Ready`, `LastError`, `Gpu`, `Display`, `Background` transitions |

## Errors

All in the `io.github.Azalea224.ZxPlayer.Error.*` namespace. The message is
human-readable.

| Name | When |
|---|---|
| `NotSupported` | Method is not implemented by this backend or milestone |
| `Unavailable` | Backend is not installed or not reachable |
| `NotInitialized` | Waydroid is not initialized (`waydroid init` needed) |
| `NotRunning` | Operation needs a running session |
| `Busy` | Conflicting transition in progress (e.g. `Start` while `stopping`) |
| `Timeout` | Backend did not reach the expected state in time |
| `InvalidArgument` | Bad package name or path, or the package is not installed |
| `Cancelled` | The user declined in a dialog the backend showed (`RemoveApp`, or a password dialog) |
| `Failed` | Anything else. The message includes the backend's error text |

## Daemon-internal `Backend` trait

This sits behind the D-Bus layer, so Redroid can be a second impl without API
changes.

```rust
#[async_trait::async_trait]
pub trait Backend: Send + Sync {
    fn id(&self) -> &'static str;                            // "waydroid"
    fn capabilities(&self) -> Vec<String>    { Vec::new() } // "launch", "install", …
    fn detail_keys(&self) -> &'static [&'static str] { &[] } // always in GetStatus

    /// Live status; the D-Bus layer turns changes into PropertiesChanged.
    fn subscribe(&self) -> tokio::sync::watch::Receiver<Status>;
    /// A counter bumped (debounced) when the app set may have changed; the
    /// D-Bus layer emits AppsChanged. The default never changes.
    fn subscribe_apps(&self) -> tokio::sync::watch::Receiver<u64> { … }

    async fn status(&self) -> Result<Status>;    // fresh probe: State + ready + details
    async fn start(&self) -> Result<()>;
    async fn stop(&self) -> Result<()>;
    async fn list_apps(&self) -> Result<Vec<AppInfo>>;

    async fn list_cached_apps(&self) -> Result<Vec<AppInfo>> { Err(Error::NotSupported) }
    async fn start_on(&self, display: &str) -> Result<()>    { Err(Error::NotSupported) }

    // default impls return Error::NotSupported
    async fn freeze(&self) -> Result<()>                     { Err(Error::NotSupported) }
    async fn unfreeze(&self) -> Result<()>                   { Err(Error::NotSupported) }
    async fn launch_app(&self, pkg: &str) -> Result<()>      { Err(Error::NotSupported) }
    async fn install_apk(&self, p: &Path) -> Result<String>  { Err(Error::NotSupported) }
    async fn remove_app(&self, pkg: &str) -> Result<()>      { Err(Error::NotSupported) }
    async fn get_prop(&self, k: &str) -> Result<String>      { Err(Error::NotSupported) }
    async fn set_prop(&self, k: &str, v: &str) -> Result<()> { Err(Error::NotSupported) }

    // Android's images (capability "images"); change_images returns once
    // started, and subscribe_images reports the rest.
    async fn images(&self) -> Result<Images>                 { Err(Error::NotSupported) }
    async fn check_images(&self) -> Result<ImageOffer>       { Err(Error::NotSupported) }
    async fn change_images(&self, c: ImageChange) -> Result<()> { Err(Error::NotSupported) }
    async fn cancel_images(&self) -> Result<()>              { Err(Error::NotSupported) }
    fn subscribe_images(&self) -> tokio::sync::broadcast::Receiver<ImagesEvent> { … }

    // Android's network options (capability "network"); set_quic_blocked
    // returns once done, after the password dialog.
    async fn network(&self) -> Result<Network>              { Err(Error::NotSupported) }
    async fn set_quic_blocked(&self, blocked: bool) -> Result<()> { Err(Error::NotSupported) }

    // ARM translation (capability "translation"); set_translation returns
    // once done: Android stopped, a download, then the password dialog.
    async fn translation(&self) -> Result<Translation>      { Err(Error::NotSupported) }
    async fn set_translation(&self, layer: &str) -> Result<()> { Err(Error::NotSupported) }

    // The adb channel (capability "adb").
    async fn adb(&self) -> Result<Adb>                      { Err(Error::NotSupported) }
    async fn test_adb(&self) -> Result<String>              { Err(Error::NotSupported) }
    // Android's density at run time, over that channel.
    async fn density(&self) -> Result<Density>              { Err(Error::NotSupported) }
    async fn set_density(&self, dpi: u32) -> Result<()>     { Err(Error::NotSupported) }

    // The background mode (capability "background"): "muted", "frozen",
    // or "" to undo both; subscribe_background is the Background property.
    async fn set_background(&self, level: &str) -> Result<()> { Err(Error::NotSupported) }
    fn subscribe_background(&self) -> tokio::sync::watch::Receiver<String> { … }

    // Android's properties we set (capability "tuning"); set_tuning returns
    // once done: Android stopped, then the password dialog.
    async fn tuning(&self) -> Result<Tuning>                { Err(Error::NotSupported) }
    async fn set_tuning(&self, change: TuningChange) -> Result<()> { Err(Error::NotSupported) }
}
```

Waydroid implementation:
* **status**: `NameHasOwner(id.waydro.Container)` → (if owned)
  `ContainerManager.GetSession` (system bus) + `id.waydro.Session` owner +
  `zx-waydroid-session.service` `ActiveState` (user systemd). If not owned:
  `ListActivatableNames` decides `stopped` vs `unavailable`. A monitor task
  watches `NameOwnerChanged` for both Waydroid names and polls `GetSession`
  (2 s) only while the container name is owned.
* **start**: if `id.waydro.Session` is already owned, adopt it. Otherwise call
  `StartTransientUnit("zx-waydroid-session.service", "fail", …)` with
  `ExecStart=waydroid session start` and an explicit Wayland/XDG environment
  (after `ResetFailedUnit`, so a failed unit keeps its `Result` until the next
  start), then wait for the owner and
  `state == RUNNING`. On unit failure, `LastError` is set from the unit `Result`
  and the journal hint.
* **start_on**: checks the socket (a plain name, a socket under the daemon's
  `XDG_RUNTIME_DIR`, the user's, not a symlink), then as **start**, with
  `WAYLAND_DISPLAY=<display>` in the unit's environment, and `Busy` if the
  session that is up (`GetSession`'s `wayland_display`) is on another
  display. The tie to the caller is the D-Bus layer's (`service.rs`): it
  watches the caller's unique name with `NameOwnerChanged` and calls `stop`
  once it is gone, if the session is still on that display.
* **stop**: `id.waydro.SessionManager.Stop`. Fallback when the unit is ours:
  `StopUnit`. Then wait for the name and unit to go.
* **list_apps**: `waydroid app list`, own process group, 15 s timeout, parsed.
  Icon roots come from the `GetSession` dict.
* **list_cached_apps** (`daemon/src/waydroid/entries.rs`): no CLI and no
  D-Bus call, only the files. Every `waydroid.<package>.desktop` under
  `<xdg_data_home>/applications` with a valid package name (so not GLib's
  temporary files), `Name` from its `[Desktop Entry]` group, `NoDisplay`
  entries included, `Hidden=true` ones left out. Icons as for `list_apps`.
  The paths from the `GetSession` dict while a session exists, otherwise
  Waydroid's defaults for the daemon's `XDG_DATA_HOME` and `HOME`
  (`<xdg_data_home>/waydroid/data` for the icons). Off the async runtime.
* **ready**: a single poller runs `waydroid prop get sys.boot_completed` (3 s
  timeout, process group killed on timeout) every 2 s, only while `running &&
  !ready`. Inotify on `<xdg_data_home>/applications` while not ready triggers an
  immediate poll.
* **launch_app**: validate the name, then prepare (`daemon/src/waydroid/apps.rs`):
  `id.waydro.Session` must be owned, `ContainerManager.Unfreeze` if frozen
  (`no_autostart`, only while the container name is owned), wait for Ready.
  The package must have a `waydroid.<pkg>.desktop` file or appear in
  `waydroid app list`. Then `waydroid app launch <pkg>` with the session's
  `XDG_DATA_HOME` and `WAYLAND_DISPLAY=/dev/null/zx-player-no-session`, so the
  CLI can never turn into a session (integration doc §6.8). 20 s timeout.
* **install_apk**: read the package name from the APK (`apk.rs`, off the
  async runtime), then wait for the change queue (a tokio `Mutex`, shared
  with removals), prepare as above, list once, and run
  `waydroid app install <path>` with the session's `XDG_DATA_HOME` (180 s
  timeout). Then confirm it, polling every 1 s for up to 30 s (integration
  doc §6.13). If preparing unfroze the container, call
  `ContainerManager.Freeze` afterwards, but only while it is still `running`,
  no `LaunchApp` overlapped (a counter bumped when one starts and ends), and
  `waydroid prop get waydroid.open_windows` prints `0` (§6.5).
* **install_apk, an app in several APKs** (`daemon/src/waydroid/bundle.rs`):
  the archive's directory is read with the APK reader's own zip code
  (off the async runtime) before the package-name step above, and an
  archive without a manifest and with APKs at its top level goes this
  way instead: wait for the change queue, `NotRunning` unless a session
  is up, unpack into `<cache>/zx-player/bundles/unpacked` under names
  of the daemon's own, read each APK's `package` and `split` from its
  manifest, prepare as above, open the adb channel, read
  `ro.product.cpu.abilist`, `adb install-multiple -r` (600 s), `adb
  push` for each expansion file (1200 s each), freeze again as above,
  and remove the directory (integration doc §6.24).
* **remove_app**: validate the name, wait for the change queue (held until
  the answer), prepare as above, and list once (the package must be there).
  Then it reads `waydroid prop get waydroid.open_windows`. With an app
  window open, it runs only `waydroid app intent android.intent.action.DELETE
  package:<pkg>`, and the dialog shows inside that window. Otherwise (none
  open, or the count unknown) it first runs `waydroid app intent
  android.settings.APPLICATION_DETAILS_SETTINGS package:<pkg>` and, 1.5 s
  later, the `DELETE` intent. Both intents run like `app launch` (the
  session's `XDG_DATA_HOME`, the `WAYLAND_DISPLAY` guard, 20 s timeout).
  `waydroid app remove` is broken on Android 12+ images (integration doc §3)
  and no longer used. Every 0.5 s it looks at the package installer's process
  in `/proc` (`daemon/src/waydroid/procs.rs`: its `oom_score_adj` is `0`
  while the dialog is Android's foreground activity): the dialog must come up
  within 10 s and be answered within 5 min, and once it has closed the
  removal must show within 5 s, confirmed as before (deleted launcher entry,
  or gone from `app list`, asked only while `running`). Then it freezes again
  like an install (integration doc §6.15).
* **set_background** (`daemon/src/waydroid/background.rs`): one change
  at a time. `muted`: the adb channel, `cmd media_session volume --stream 3 --get`,
  the answer written to `<data home>/zx-player/background`, then `cmd
  media_session volume --stream 3 --set 0`. `frozen`: `ContainerManager.Freeze`
  (`no_autostart`, only while the container name is owned), refused
  while the change queue is held, a store's job runs, a `launch_app` is
  underway or Android isn't `running` and Ready. `""`:
  `ContainerManager.Unfreeze` if this froze it, then the volume back
  if it reads 0. A task follows the status: with Android gone the level
  is `""`, and with no level what the file still holds is undone as
  soon as Android is `running` and Ready. `launch_app` ends the level
  before it prepares; `install_apk`, `remove_app` and a store's install
  freeze again afterwards if the level still is `frozen`. The tie to
  the caller is the D-Bus layer's, as for **start_on**: it watches the
  caller of the last successful call with a level and calls
  `set_background("")` once it is gone (integration doc §6.26).
* **AppsChanged** (`daemon/src/waydroid/apps_changed.rs`): inotify on
  `<xdg_data_home>/applications`, following the `GetSession` dict and retried
  every 2 s while it fails. Changes to `waydroid.*.desktop` entries, and
  requests from install_apk/remove_app for packages without an entry, bump
  the counter once nothing changed for 300 ms (at most 2 s after the first
  change). `service.rs` emits the signal for every bump it sees.

The Rust zbus proxy definitions for Waydroid and systemd interfaces are
hand-written from their published signatures. No Waydroid code is copied.

## Manual-test CLI (`zxctl`)

`zxctl status | start [--timeout <s>] [--display <name>] | stop | apps [--json] [--cached] |
launch <package> | install <apk> | remove <package> | watch | images [check | cancel] |
images change [--type <type>] [--system-channel <url>] [--vendor-channel <url>]
[--nvidia <mode>|official] [--native-gl on|off] [--update] | network [block | unblock] |
translation [libndk | libhoudini | remove] | adb [test | navbar-on | navbar-off | touches-on | touches-off |
density [<dpi>]] | background [off | muted | frozen] |
tuning [set [--density <dpi>] [--device <id>|none] [--reconnect on|off]] | update`. It is a thin
zbus client of the interface above, with no backend logic. `apps --cached`
lists with `ListCachedApps` instead of `ListApps`. `start` returns once Android is
**Ready**, not merely `running`. Its default `--timeout` is 60 s. On timeout it
exits 1 with "Android may still be booting". `start --display <name>` calls
`StartOn` and then stays until interrupted, since the session is zxctl's: it
stops when zxctl exits. `install` makes a relative path
absolute before sending it, because the daemon runs in another directory, and
prints the package name the daemon returns; the file may be an APK or an
XAPK, APKS or APKM archive, as `InstallApk` takes them. `remove` says on stderr that it
waits for the answer in Android's uninstall dialog. It sets no method timeout
of its own, so it waits for the daemon's. `watch` prints `State`, `Ready`,
`LastError`, `Gpu`, `Display` and `Background` (the current values first, then each change) and every
`AppsChanged`, one line each, prefixed with the seconds since it started,
until interrupted. `images` prints `GetImages`, `images check` the builds
`CheckImages` reports, one line each, and `images change` calls
`ChangeImages` with its options, then prints each `ImagesProgress` until
`ImagesFinished`, exiting 1 unless the result is `changed`. `network`
prints `GetNetwork`, and `network block` and `network unblock` call
`SetQuicBlocked`, saying on stderr that they wait for the password dialog.
`translation` prints `GetTranslation`, and `translation libndk`,
`translation libhoudini` and `translation remove` call `SetTranslation`.
`adb` prints `GetAdb`, `adb test` calls `TestAdb`, and `adb navbar-on`
and `adb navbar-off` call `SetNavigationBar`, `adb touches-on` and
`adb touches-off` `SetShowTouches`. `adb density` prints `GetDensity` in
a sentence, and `adb density <dpi>` calls `SetDensity` first (0 for
Android's own again).
`background` prints the `Background` property in a sentence;
`background muted` and `background frozen` call `SetBackground` and then
stay until interrupted, since the level is zxctl's and ends when zxctl
exits (on `^C` it asks for `""` itself first); `background off` calls
`SetBackground("")`.
`tuning` prints `GetTuning`, and `tuning set` calls `SetTuning` with the
options given (`--density 0` and `--device none` for the image's own).
`update` prints `CheckUpdate`.

## Resolved questions

| Question | Decision |
|---|---|
| Bus name | `io.github.Azalea224.ZxPlayer`, object `/io/github/Azalea224/ZxPlayer`, iface `io.github.Azalea224.ZxPlayer.Manager1` |
| Apps/props transport in M1 | `waydroid` CLI. libgbinder possibly later |
| External sessions | Adopted. `Stop` stops them too |
| Install API | `InstallApk(s path) → s package` now, `InstallApkFd(h)` later |
| `InstallApk` result | The installed package's name (approved 2026-11-28) |
| XAPK, APKS, APKM and OBB files | `InstallApk` takes them, told by content: no new method, so the window's file dialog, drop, queue and messages serve them as they are. Over the adb channel, so with capability `adb`; unpacked by the daemon's own zip reader, so no `bsdtar` (the roadmap's 2.11, built 2026-12-05, not yet run against Android; integration doc §6.24) |
| `RemoveApp` on Android 12+ | Android's uninstall dialog over App info; the call waits for the answer, with a new `Cancelled` error (approved 2026-11-29). Inside the open app window instead when there is one, since App info's window outlived App info over an open app (2026-11-30) |
| Session process | systemd transient user unit `zx-waydroid-session.service`, logs in the journal |
| GPU info for GUIs | A read-only `Gpu` property (`s`: `GetStatus`'s `gpu`, empty until known) with `PropertiesChanged` (approved 2026-11-30) |
| Apps without waking Android, also while it is off | `ListCachedApps() → aa{sv}`, the launcher apps from Waydroid's launcher entries, with capability `cached-list`; with no session, the entries under the daemon's `XDG_DATA_HOME`. `ListApps` unchanged (approved 2026-11-30, frontend.md "F6") |
| Android in the window | `StartOn(s display)`: the session on the caller's Wayland socket, stopped when the caller leaves the bus, with capability `display` and a `Display` property (frontend.md, F7; decided 2026-12-01 with F7's answers) |
| Slow Play Store downloads | `GetNetwork() → a{sv}` and `SetQuicBlocked(b)`, with capability `network`: QUIC blocked for Android by a drop-in for Waydroid's container service, written as root through `pkexec` (asked for 2026-12-02; integration doc §6.18) |
| ARM-only apps | `GetTranslation() → a{sv}` and `SetTranslation(s)`, with capability `translation`: a native bridge the user asks for, downloaded from the source the reply names and never shipped, installed as root through `pkexec` (asked for 2026-12-03; integration doc §6.19) |
| A way into Android beyond Waydroid's interfaces | `GetAdb() → a{sv}` and `TestAdb() → s`, with capability `adb`: adb with a key and a server of the daemon's own, no root (the roadmap's third foundation, approved 2026-12-03; integration doc §6.21) |
| The density without the password | `GetDensity() → a{sv}` and `SetDensity(u)`, with capability `adb`: `wm density` over the daemon's adb channel, beside `SetTuning`'s property and winning over it (the roadmap's 2.4, built 2026-12-05 and not yet run against Android; integration doc §6.25) |
| Android while its window isn't in use | `SetBackground(s level)` with the property `Background` and the capability `background`: muted over the adb channel (Android's own media volume, the one it had written down), then frozen (`ContainerManager.Freeze`), refused with `Busy` while something needs Android awake, and undone for a launch, with Android, and with the caller. The window decides when (frontend.md, "The background mode"); the daemon knows what must not be frozen. No root (the roadmap's 2.8, built 2026-12-05 and not yet run against Android; integration doc §6.26) |
| Android's properties from Settings | `GetTuning() → a{sv}` and `SetTuning(a{sv})`, with capability `tuning`: the density, a device profile and the hwcomposer's reconnect, written into the backend's configuration as root through `pkexec` (the roadmap's second foundation, approved 2026-12-03; integration doc §6.20) |
