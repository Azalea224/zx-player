# zx-player status (handoff)

Last updated 2026-12-20: **0.4.3 is tagged and pushed**, see "Handoff after 0.4.3" just below; before that 2026-12-06: 0.4.2 released and installed, "Handoff after 0.4.2". Before that, 2026-12-05 (the background mode and GameMode's try against the real service, roadmap 2.8; before it the density over adb and the device profile in Settings, and before them XAPK, APKS, APKM and OBB installs, all built after 0.4.1 and tried against Android that day: "Seen on a real Android, 2026-12-05"). 2026-12-04: **0.4.1 is tagged** (app stores: F-Droid, Aurora Store and Obtainium from Settings and Home, see "Stores" below), after **0.4.0** the same day (the 16:9 screen, fixed resolutions, the floating window's fit, the service's version and its restart banner, drawn touches, a wiki in `wiki/` and on GitHub; CHANGELOG.md has it all, and what is not proven yet). Before that, 2026-12-03, end of day: **0.3.0 is released and installed**; see "Handoff after 0.3.0" just below. Before that (job 2's display settings and job 5's themes built headless, see "The roadmap after 0.2.0"; ARM translation from Settings, built and not yet installed on hardware; control presets; Arch only, with packages for the AUR and an update check; a second app's crash fixed; 0.1.0 released; F8, button mapping, built;
the history rewritten without personal details and pushed to a private
GitHub repository). Read this first in a new session, then `CLAUDE.md`, `docs/api.md` and
`docs/waydroid-integration.md` (§6 has the design rules, §7 the hardware
verification log), and for the frontend `docs/frontend.md`.

## Handoff after 0.4.3 (2026-12-20)

**0.4.3 is tagged and pushed** (asked for by the maintainer that day),
with three things since 0.4.2:

- **The clipboard between the desktop and Android** (roadmap 6.3):
  text, both ways, with nothing to install. The window serves
  `wl_data_device_manager` in place of Qt's, with the desktop's
  clipboard behind it (`src/clipboard.h`; frontend.md, "The
  clipboard"). Unit-tested; seen in headless sway with the real daemon
  and Android (sway's text pasted in Settings' search field, also when
  copied before Android started, and text copied there read back from
  sway); found working on Hyprland by the maintainer.
- **Its switch:** Settings, Display, "Share the clipboard with
  Android", the setting `shareClipboard`, on unless turned off. Seen
  in the headless window with Android: off, neither way, and Android's
  own copies still paste; on again, both. Not tried on the desktop.
- **The daemon leaves with a failure when a signal forwarder dies**
  (GitHub issue 1): it left with 0, which `Restart=on-failure` doesn't
  restart, so windows went stale until something activated it again.
  `service::until_shutdown` holds both forwarders now. The properties'
  one ending at all is a failure; the images' one only with an error or
  a panic, since a backend without images ends it at once. Unit-tested,
  and SIGTERM seen to still leave with 0 on a private bus; a forwarder's
  death and systemd's restart after it not seen. The AppImage's own
  daemon has no unit and is not restarted.

**pyclip is not what the clipboard needs.** It was added to the
packages as an optional dependency on 2026-12-20 and taken out again
the same day (the maintainer: keep it out): images since March 2025
keep the clipboard in the hwcomposer, over Wayland, and never call the
session's Python service that pyclip is for; on the window's compositor
that service's `wl-paste` takes the keyboard from the open app
(integration doc §2.2).

**Not done:** the maintainer's machine has a build of 2026-12-20 from
`install.fish` that still calls itself 0.4.2, with the clipboard and
without its switch; the GitHub wiki was not pushed and lags `wiki/`
(Controls and Home changed); nobody has run the AppImage with the
clipboard. Next in the roadmap's order is still job 4 (controls).

## Handoff after 0.4.2 (2026-12-06)

**State.** 0.4.2 is tagged, pushed and published (source, the Arch
package, and for the first time the AppImage, which the release's
workflow starts in containers of Ubuntu 24.04, Debian 13, Fedora 44 and
Arch). `main` and the GitHub wiki are pushed and match `wiki/`. The
maintainer's machine has 0.4.2 from `install.fish`, Android stopped, no
window open, the image's own density and device profile, and
**waydroid-nvidia 0.4.0 in nvidia-prolapse mode** (its default, which
accepts driver 620 since 0.3.0; glibc-shim before 2026-12-05, venus on
that day). podman is installed; the AppImage's build cache is in its
volumes `zx-player-appimage-*` (about 10 GB, a cached build takes about
5 minutes: `packaging/appimage/podman.sh <outdir>`).

**Next, in the roadmap's order:** job 4 (controls) for 0.5.0, none of
4.1 to 4.10 started; it begins with the 4.1 spike.

**Open from before, each waiting for the maintainer:**

- Roadmap 0.3: the boot density (`zxctl tuning set --density <dpi>`,
  a start, `getprop ro.sf.lcd_density`; two password dialogs).
  Everything else of 0.3 is seen.
- Roadmap 3.3: the AppImage on the visible desktop against Android
  with hardware rendering. 3.7 (SteamOS) when it can be tried; 2.7 is
  parked; 1.5 is skipped by the maintainer's decision.
- Nothing but Android's own apps has run in nvidia-prolapse mode: no
  game, sound, video or translated app ("GPU buffers" below).

**Found and not fixed** (nobody has asked for them yet):

- The daemon says `running` and `ready` after Android's display
  service has died, and a window that finds Android "running outside
  this window" can still launch into it. It happens when the window
  Android draws into is killed and an app is launched from a new one:
  stop Android with `zxctl stop` before closing a test window.
- The AppImage's window has another icon set and smaller bar text
  than the installed one (no desktop theme plugin).
- A black strip of about 43 px under Calculator at 180 dpi, in venus
  and in nvidia-prolapse; not looked into.
- The maintainer is not in the group `gamemode`.
- clang-format complains about `windowplacement.cpp` and
  `tests/tst_controls.cpp`, from before this work.

## Handoff after 0.3.0 (2026-12-03)

**State.** 0.3.0 is tagged, pushed and published with its changelog as
the notes; `main` is pushed up to `ae13c31`, and this section's commit
is local. The maintainer's machine has the 0.3.0 build from
`install.fish` (`zx-player --version` says 0.3.0), Android stopped, no
window open, waydroid-nvidia in glibc-shim mode, libhoudini installed,
Android's navigation bar hidden (`androidNavbar` false), `followWindow`
true in the settings (it now only scales here, see below).

**Proven on hardware that day** (integration doc §7): Honkai: Star Rail
(libhoudini) and Clash of Clans at 60 frames a second with mapped
controls, uninstall over adb, the navigation bar over adb, the frame
limit and the counter, `--launch`.

**Built, and waiting for the maintainer's eyes in the installed
window:** the status strip at the bottom left, the navigation bar's
switch in Settings (seen only through `zxctl`), the light themes'
contrast, the rail's fullscreen button (the fix was seen in a bare Qt
window with the same handlers), a resize scaling instead of cutting.

**Next, in the roadmap's order** (`docs/ROADMAP.md`): job 2 for 0.4.0.
Moved there from 0.3.0 by the maintainer: 0.3 (density and device
profile on hardware) and 1.5 (following the window with
waydroid-nvidia's reconnect property, `zxctl tuning set --reconnect
on`, the maintainer's password, then a game resized: "leave it for a
later update").

**After 0.3.0, not released** (2026-12-04, from a user's report on
CachyOS): a package update left the 0.2.0 daemon running under the
0.3.0 window. The daemon has a `Version` property now, and the window a
banner with "Restart the service" (frontend.md, "A daemon of another
version"). Checked with unit tests and the property over a private
bus; the banner and the restart through systemd not yet seen in the
installed window. Needs a changelog entry at the next version. The same
user's waydroid-nvidia refused glibc-shim on driver 620.85.02 (its
shim lacks `sched_getscheduler`; 0.2.0 was its newest release), so
venus was the only mode there. waydroid-nvidia 0.3.0 (2026-12-05) has
ABI profiles for 620 and 621 in its default mode: see "GPU buffers"
below.

**Controls, 2026-12-04** (from the maintainer's play of Star Rail;
frontend.md, F8): the mouse's movement no longer reaches Android as a
second device, which cancelled the D-pad's finger; controls keep the
screen's shape they were set on and move to fit another; `zxctl adb
touches-on` draws every finger on Android's screen. All three built
and unit-tested; the first was then seen working in Star Rail by the
maintainer in 0.4.0 (the same day), and 16:9 at 1440p put the controls
on the game's buttons windowed and fullscreen. Android's screen not resizing in
fullscreen is 1.5 as before: it scales until waydroid-nvidia's
reconnect property is on (Settings, Display, with the password).

**Later on 2026-12-04:** Settings' Apply never enabled in the built
app (Qt's QML compiler, see frontend.md's Display section) and does
now; the reconnect property is on on this machine and Android's screen
does follow the window; Star Rail doesn't cope with its screen
changing shape while it runs, so Android's screen is 16:9 by default
now (`screenShape`), scaled to the window. Not seen in a game yet.

**Stores, 2026-12-04, after 0.4.0's tag** (roadmap 2.10; asked for by
the maintainer for the image without Google apps): F-Droid, Aurora
Store and Obtainium can be installed with one button, from an "App
stores" section in Settings and from an offer on Home that shows while
Android has no store. The daemon downloads the APK from the project's
own address and refuses it unless every signer it names has the
project's published certificate; Android checks the signature
(`ListStores`, `InstallStore`, `zxctl stores [<id>]`; integration doc
§6.23, frontend.md "Stores"). The maintainer chose the three stores,
that check, and where it shows. Unit-tested on both sides; the five
real files were downloaded and passed the check; the development
daemon on a private bus listed them on this machine; the built window
showed the offer headless against the stand-in daemon. **Installed and
seen the same day**, headless in sway with Android running: Obtainium
by `zxctl stores obtainium`, Aurora Store by a click on Settings'
"Install", both opening in a tab; the offer's button against the
stand-in daemon; the real APKs refused under another certificate, and
Android refusing one with a byte changed (frontend.md, "Stores").
**Not seen:** the offer against the real daemon (this machine's image
is GAPPS) and an image without Google apps. Aurora Store and Obtainium
are installed in the machine's Android since. Released as 0.4.1 the same day (a patch number by the maintainer's choice: 0.5.0 is job 4's). `cargo test -- --ignored the_real` asks the
projects' servers again, for when a store moves its APK or changes its
certificate.

**XAPK, APKS, APKM and OBB, 2026-12-05, after 0.4.1's tag** (roadmap
2.11): `InstallApk` takes an app that comes as several APKs in one zip
archive, told by its content, so `zxctl install` and the window's
dialog, drop, queue and messages serve it with no new method; the
button is "Install app…" now. The daemon reads and unpacks the archive
with its own zip reader (no `bsdtar`) into
`<cache>/zx-player/bundles/unpacked`, under names of its own, installs
the base and its splits with `adb install-multiple` over its adb
channel, pushes the expansion files to `/sdcard/Android/obb/<package>/`
and removes what it unpacked however it ends. Splits with native code
are narrowed to the best ABI Android reports; screens and languages
all go in. An archive with a member pointing outside it is refused
whole. Without adb it is `Unavailable`; a plain APK is untouched
(api.md, `InstallApk`; integration doc §6.24; frontend.md, "Install").
**Seen:** unit tests on both sides (a base with splits, with OBB, a
traversal, no adb, a refusal and every other end leaving nothing
unpacked), the reader on archives made by `bsdtar` and Python, and
through the development daemon on a private bus with Android off: the
refusals' words and `NotRunning`. **NOT seen, and so unproven:** any
such install into a running Android. That is `adb install-multiple`
through the daemon's channel at all, what it prints, whether the shell
user may write `Android/obb` on this image and the game then finds its
data, whether one ABI's splits are what Android wants, and a real
XAPK, APKS or APKM file (the tests' archives are synthetic). Nor the
dialog and a drop in the window. First thing to try by hand: `zxctl
install <some>.xapk` with Android up, then the game. Needs a changelog
entry at the next version.

**The density at run time, and the device profile, 2026-12-05, after
0.4.1's tag** (roadmap 2.4 and 2.6). The daemon has `GetDensity` and
`SetDensity`: `wm density` over its adb channel, at once, no password,
Android not stopped (`zxctl adb density [<dpi>]`, 0 for Android's own;
integration doc §6.25). Settings' "Screen density" is one control over
both ways: with adb a pick is the setting `androidDensity`, told to
Android at once and each time it comes up, as the navigation bar is;
without adb it is the property with "Apply", as before. The override
wins over the property inside Android, so "Android's own" resets the
override at once and offers the property's removal through Apply
(frontend.md, "One density control, two ways"). And Display has a
"Device profile" list from the daemon's four profiles, applied with
the other picks through `SetTuning`. **Seen:** unit tests on both sides
(the stand-in adb: the words sent, nothing sent for the same density
again, a reset, a density that didn't take, an unreadable answer; the
view: at once with adb, pending without, Android's own both ways, the
profiles, one set by hand; the client's `SetDensity`), the generated
C++ of "Apply"'s three picks, and through the development daemon on a
private bus with Android off: `zxctl adb density` and `adb density
320` say `NotRunning`, `adb density 5` `InvalidArgument`, `zxctl
tuning` lists the four profiles. **NOT seen, and so unproven:**
anything against a running Android, and anything in a window. That is
`wm density` over the channel at all (whether the shell user may call
it here, and what it prints: the daemon reads two labels written from
memory of Android's source), the picture following at once in
zx-player's window and what a running game makes of it, the override
surviving a restart of Android, `reset` falling back to the property's
density, and telling Android again at each start disturbing nothing.
For the device profile nothing at all is known beyond the file being
written: **the roadmap's 0.3 is still open**, no profile and no density
has been set by the property on hardware, so whether Waydroid's
`[properties]` win over the image's `ro.product.*` is a guess, and the
control's own text says it hasn't been seen to take. First things to
try with Android up: `zxctl adb density`, then `zxctl adb density 320`
and back with `0`; then Settings, Display. Needs a changelog entry at
the next version.

**GameMode against the real service, and the background mode,
2026-12-05, after 0.4.1's tag** (roadmap 2.8). *GameMode:* the window's
own `GameMode` class was run against gamemoded 1.8.2 on the session
bus: wanted, `gamemoded -s` says active, `ClientCount` 1 and
`QueryStatus` of our pid 2; unwanted, and again with the object
destroyed while registered, inactive, 0 and 0. No password was asked.
The journal showed gamemoded's own helpers refused (`pkexec …
cpugovctl set performance: Not authorized`): the maintainer's user is
not in the group `gamemode`, so GameMode registers and changes nothing
that needs rights. The row in Settings says so now (`lacksGroup`).
gamemoded was stopped again afterwards. *The background mode:* the
daemon has `SetBackground` (`""`, `"muted"`, `"frozen"`) and the
property `Background`, capability `background` (`zxctl background
[off|muted|frozen]`; api.md, integration doc §6.26). Muted is Android's
media volume read, remembered and set to 0 over the adb channel
(`cmd media_session volume --stream 3`); frozen is Waydroid's own `Freeze`, on top
of the mute where adb is there. What was changed is written to
`<XDG_DATA_HOME>/zx-player/background`, so a daemon that restarts, or
an Android that comes up again, gets its volume back. The level ends
when the caller leaves the bus and before a launch; an install, a
removal or a store's download wakes Android for its length and leaves
it at the level again; a freeze is refused (`Busy`) while one of those
or a start is underway. The window
(frontend.md, "The background mode") asks for it with "Rest Android
while this window isn't in use" in Settings, Performance, off by
default: not in use means the application isn't the active one
(another window has the keyboard) while an app's tab is open and
Android is in this window; muted after 60 s, frozen after 300 s
(`backgroundMuteAfter`, `backgroundFreezeAfter` in the settings file,
seconds), undone at once on return. **Seen:** unit tests on both sides
(the daemon's with a fake host: the order both ways, a volume that was
already 0, no adb, busy, a restart with the file, Android stopped
under it; the window's with the stand-in daemon), the development
daemon on a private bus with Android off (`zxctl background muted`
says `NotRunning: Android isn't up and awake: nothing to mute`,
`frozen` `NotRunning: Android is stopped: nothing to freeze`, a wrong
level `InvalidArgument`), and the window
headless against the stand-in daemon with short waits: the row and its
numbers, the switch, `SetBackground("muted")` then `("frozen")` once
another window had the focus, "Frozen now." in Settings, `""` on the
click back and when the app closed. **NOT seen, and so unproven:**
anything against a running Android, which could not start on this
machine that day. That is `media volume` over the channel at all (its
words and the line `volume is <n> in range […]` are from memory of
Android's source; an answer the daemon can't read leaves Android
unmuted and only frozen), whether stream 3 is what a game is heard
on, `Freeze` with an app's window open (Waydroid itself only freezes
with none), how long a thaw takes and whether picture and sound come
back whole, what a game's server makes of five frozen minutes, and on
the desktop: whether Hyprland's focus changes, a file dialog or
fullscreen count as "not in use" the way the headless sway's did.
First things to try with Android up: `zxctl adb test`, `zxctl
background muted` with something playing and `off`; `zxctl background
frozen` and ^C; then the switch in Settings. CPU and memory limits:
looked into and not built, there is no way without root (integration
doc §6.26). Needs a changelog entry at the next version.

**Known and open:**
* After a daemon restart the session started with `StartOn` is adopted
  but no longer the window's: closing the window may leave Android up
  until the window starts it again. Not checked.
* Twice the game's picture went black in the window after a resize
  while Android's own screenshot showed it; not reproduced with only
  the window resized (frontend.md, "A resize where Android keeps its
  size").
* Android came up once without a network after the switch to
  libhoudini; a restart cured it (integration doc §7).
* The hwcomposer died under surfaceflinger in the night's tests
  (`DEAD_OBJECT`); not seen again in glibc-shim.
* venus mode: Clash of Clans stayed black once. Not looked into since
  glibc-shim works; it may be the first point above and not venus.
* Star Rail ignores a held D-pad key after a loading screen; the
  game's, left alone.
* `tst_e2e`'s uninstall step still expects Android's dialog; old
  `zx-player-<pid>` sockets are left in `$XDG_RUNTIME_DIR`; at 606
  pixels wide the tabs run into the state pill.

**Testing on the maintainer's desktop:** resize or move only
zx-player's own window (start it floating and name it by address);
never open helper windows on a workspace with theirs, and never run a
window command without a window named.

**The AppImage, 2026-12-05, after 0.4.1's tag** (roadmap job 3: 3.1,
3.2, 3.4, 3.6 and −1.6; packaging.md, "The AppImage"). One AppImage for
every system but Arch is back in `packaging/appimage`, and the release
workflow builds it and holds it back unless it starts on every base.
**Qt's private API held:** Qt 6.12.1 from Qt's own builds (aqtinstall)
has Qt Wayland Compositor's private headers, so the viewporter is in it
as on Arch and the roadmap's fallback wasn't needed. Built in an
`ubuntu:24.04` container (glibc 2.39), about 50 MB, with the AppImage
project's static runtime (no libfuse2), the daemon inside (`AppRun`
starts it only where none runs or can be started), Qt SVG, and Rubik and
PromptFont inside the window's binary. **No font file is in the
repository:** the build fetches both from their projects, pinned by
sha256, with their licences (SIL OFL 1.1); the maintainer may still
choose to put them in the tree instead. The Arch packages are unchanged.
**Seen**, all by hand with `packaging/appimage/podman.sh` on this
machine, from a clean export of the commit:

| Container | glibc | Libraries all found | Window beside the stand-in daemon | `AppRun` starts the daemon inside, `zxctl` reaches it | Daemon's tests |
|---|---|---|---|---|---|
| `ubuntu:24.04` | 2.39 | yes | starts, stays up | yes | pass |
| `debian:13` | 2.41 | yes | starts, stays up | yes | pass |
| `fedora:44` | 2.43 | yes | starts, stays up | yes | pass |
| `archlinux:latest` | 2.44 | yes | starts, stays up | yes | pass |

Each start is offscreen and unpacked (no FUSE in a container), with no
font installed, and the window says Rubik and PromptFont are inside it
and "Qt's viewporter hidden from clients". On this Arch machine itself,
on a private bus against the stand-in daemon and never on the real one:
the AppImage mounted through FUSE (`fusermount3`) and unpacked, both
offscreen, and drawn in the headless sway, where Home, Settings and the
install dialog (Qt's own, no portal on that bus) showed with every icon.
`AppRun`'s three ways of asking the bus (`busctl`, `dbus-send`, `gdbus`)
each saw this machine's installed zx-player when asked by hand.
**NOT seen, and so unproven:** Android in the AppImage, anywhere (3.3:
GPU buffers through its Qt, the viewporter with a second app, the daemon
inside starting the session unit, a password dialog from it); the
release workflow's jobs on GitHub (nothing is pushed; they call the same
scripts); a real desktop session of Debian, Ubuntu or Fedora, their
Wayland, X11 or portal; `AppRun` started beside an installed zx-player.
First thing to try by hand, with no zx-player window open (Android
starts and stops with it):

```fish
/path/to/zx-player-0.4.1-x86_64.AppImage --launch com.android.calculator2
```

With the installed zx-player's service running or activatable, as on
this machine, that is the AppImage's window against the **installed**
daemon. For the daemon inside as well, the installed one must be out of
the way first (`systemctl --user stop zx-playerd` isn't enough while
its D-Bus activation file is installed). Needs a changelog entry at the
next version. Also noticed: `clang-format --dry-run` reports
`src/windowplacement.cpp` and `tests/tst_controls.cpp`, from before this
work.

## Where things are

- `daemon/`: Rust daemon `zx-playerd` and test client `zxctl` (one crate, lib
  `zxplayer`). The Waydroid backend is in `daemon/src/waydroid/`: `mod.rs`
  (probe, lifecycle, status merge, `Host` impl), `apps.rs` (LaunchApp,
  InstallApk and RemoveApp behind a small `Host` trait, unit-tested with a
  fake), `apps_changed.rs` (AppsChanged: inotify on the launcher entries,
  debounced), `apk.rs` (reads an APK's package name: zip + binary XML),
  `entries.rs` (ListCachedApps: the launcher entries, never asking
  Android), `readiness.rs` (Ready inference + poller), `gpu.rs`, `cli.rs` (safe
  `waydroid` CLI runner + parsers), `procs.rs` (sees Android's uninstall
  dialog in `/proc`), `proxies.rs`. The D-Bus interface is in
  `daemon/src/service.rs`.
- `install.fish [--uninstall]`: user install of the daemon (cargo install
  into `~/.cargo`, user unit, D-Bus activation file) and the frontend
  (`cmake --install` into `~/.local`, data files into `$XDG_DATA_HOME`).
- `frontend/`: the Qt 6 app `zx-player`, built on the design in
  `docs/frontend.md` (proposed; its open questions answered and F6
  approved 2026-11-30, F7's on 2026-12-01). F1 to F7, and the
  window's cleanup after F7's review, are done and installed:
  `src/daemonclient.*` (the D-Bus client: properties, AppsChanged,
  asynchronous calls with per-method timeouts),
  `src/applistmodel.*` (the app list, from the launcher entries or
  `ListApps`, its search, and launching, also while Android is off),
  `src/changequeue.*` (installs and removals, one at a time),
  `src/desktopstyle.*` (the Qt Quick style that gives the window the
  desktop's look), `src/androidwindows.*` (Android's windows, one tab
  each) and `src/androiddisplay.*` (Android's screen, seat, keys and
  screenshots), `qml/` (the window, also Android's display through
  `AndroidCompositor.qml`: a top bar with the tabs, Android's state and
  its power button, notices, banners, Home with the app grid, its search,
  launching and a tile menu to uninstall, installing from a file dialog or
  by drag and drop, the changes panel, and an app's tab with Android's
  screen and the control rail), `data/` (the desktop entry's template and
  the icon), and `tests/`
  (Qt Test against a mock daemon on a private bus, Qt Quick Test for the
  views, `zx-fake-daemon` to run the frontend without Waydroid, and
  `tst_e2e`, the window end to end on hardware, by hand).
- Build/test commands: the daemon's in `CLAUDE.md`, the frontend's in
  `docs/frontend.md`. Unit tests use fakes, except that the
  AppsChanged watcher's use real inotify on temp dirs and the CLI runner's run
  `/bin/sh` as a stand-in `waydroid`. Anything involving a live Waydroid is
  verified by hand with `zxctl`.

## Done and verified on real hardware

| Feature | Commits |
|---|---|
| Waydroid integration map + API design | `925f479` `5de1bc6` `0411ae9` `1acc983` `51314be` `0b5a06a` |
| M1 daemon: status (without D-Bus-activating the root container service), start via transient unit `zx-waydroid-session.service`, stop, app list, `zxctl` | `4b34c9d` `ce2f625` `d90c975` `4a0c41d` `3698795`, verified `baff91e` |
| `ListApps` waits for Ready (avoids the partial list before boot) | `2956df8` |
| `install.fish` install / reinstall / uninstall, D-Bus activation; reinstall keeps the session running | `e0163d0` |
| Ready inference for discovered/adopted sessions (no thaw) + poller driven by the status channel | `7d9667c` `d29c708`, refactored in `974e5b4` |
| `GetStatus` always returns every key | `787a37c` |
| `zxctl apps` aligned table | `7a9e2c8` |
| `zxctl start --timeout` (waits for Ready, "Android may still be booting") | `a86dad0` |
| GPU info in `GetStatus` (`gpu`, `gpu_egl`, `gpu_vulkan`) | `0b6682f`, verified `8056ae4` |
| CLI parsing: unprefixed "not initialized" print, `ERROR:` line as the exit-1 detail, `Starting waydroid session` and binder failures as errors | `0ca1578` `70e6edb` `385d740` |
| CLI parsing: **Waydroid logs to stderr**, so known errors are read from both streams (before, none was ever detected) | `3b52855`, verified 2026-11-27 (§7) |
| `LaunchApp`: live session process required, unfreeze first, wait for Ready, installed check (`.desktop` or `app list`), `WAYLAND_DISPLAY` guard so the CLI can't become a session (integration doc §6.8) | `385d740`, verified 2026-11-26 (§7) |
| `InstallApk`: absolute path, package name read from the APK, fair queue, same prepare rules, confirmation by app list / `.desktop` rewrite (§6.13); the rewrite is detected by inode/mtime change, not by the clock. Returns the package name | `430f4e1` `b8e75ae` `6536c25` `9cdd821` `0904a95`, verified 2026-11-26 to 2026-11-28 (§7) |
| `zxctl launch <pkg>`, `zxctl install <apk>` (relative paths made absolute) | `f35dfd3` |
| `AppsChanged`: inotify on the launcher entries, debounced (300 ms quiet, 2 s max), plus requests from InstallApk/RemoveApp for packages without an entry; retried until the directory exists (§6.14). One signal per boot and per install, also for changes outside zx-player | `2ea6bed`, verified 2026-11-27 (§7) |
| `RemoveApp` through Android's own uninstall dialog, inside the open app window or, with none open, over the app's App info page, waiting for the answer (Ok, `Cancelled`, `Timeout`), the dialog seen through the installer's `oom_score_adj` in `/proc` (§6.15); `remove` back in `Capabilities`. Same prepare rules, must be in `app list`, shares the install queue, confirmation by deleted entry / app list (§6.13). It replaces `waydroid app remove`, which can't remove anything on Android 12+ (proven and reported as [android_vendor_waydroid#64](https://github.com/waydroid/android_vendor_waydroid/issues/64)) | `8c3a6ef` `3b6cc49` `b06dadd`, then `1e6bafe`, `041243a` (the dialog in the open app window). The dialog flow verified by hand 2026-11-29, the daemon's own run and `041243a` 2026-11-30 (§7) |
| `zxctl remove <pkg>` (says it waits for the dialog), `zxctl watch` (property changes and AppsChanged) | `dc69b8e` `40989b6`, used throughout 2026-11-27 |
| Frontend F1 to F4 on the proposed design: Qt project, `DaemonClient`, the window with Android's state, notices, banners and Start/Stop, the app list model and grid with launching, the change queue, installing (file dialog, drag and drop), uninstalling (tile menu) | `83877e0` (design), `5161697` `d310d44`, `e052e09` `2d205b3` `c7a2bc0`, `161aa91` `bd927a7`, `e9244c4`, then `29dd26e` (end-to-end test) and `276b4b6` (desktop entry). `tst_e2e` passed on hardware 2026-11-30 against the dev daemon, 8 of 8: the window's Start, launching Calculator, Uninstall from a tile menu (Cancel, then OK, the dialog inside Calculator's window), reinstalling F-Droid, Stop (`docs/frontend.md`). On 2026-12-01 the maintainer installed an APK from the installed window by hand, which worked |
| Frontend F5: the daemon's `Gpu` property and the window's GPU warning, error texts that say what happened (daemon messages for any client, shown as they are, and a failed app list with Try again), the app icon, `install.fish` installing the frontend (its desktop entry with the binary's full path), Qt 6.8 as the minimum | `6bb15ef` `47eabc7` `163257f` `4416b31` `296ea85` `62db00b` `eb3c563`, `ed83c20` (the GPU step in `tst_e2e`). Installed with `./install.fish` and verified 2026-11-30 against the installed daemon: `tst_e2e` 9 of 9 in 34 s, `Gpu` `software` 0.2 s after Ready and `""` again on stop (`zxctl watch`), and the installed `zx-player`, headless in `cage`, with "Software rendering" and the 15 apps (`docs/frontend.md`). Not on hardware: a failed app list, and the app launcher's entry (valid, not looked at) |
| Frontend F6: apps while Android is off. `ListCachedApps` (daemon: the launcher apps from their entries, without asking Android, capability `cached-list`, `zxctl apps --cached`), the grid listing with it in every state, and a click while Android is off starting it, then opening the app | `74e8183` (design), `d78ba04` `5e3c709` `e6e4d93` `2b34c3a`. Checked with unit tests, and with the dev daemon on a private bus while Android was off: `zxctl apps --cached` and the window, headless, listed the 15 launcher apps. Installed with `./install.fish` from `8af0dfc` and verified 2026-11-30: the installed window, opened with Android off, showed the 15 apps and started nothing; `tst_e2e` passed 11 of 11 in 47 s, its new step clicking Calculator with Android off: Start, Ready 9.3 s later, and Android asked to launch it 9 ms after Ready (the daemon's log) |
| Frontend, from the review: the desktop's look. The app is a `QApplication` and takes the Qt Quick style the environment chooses, otherwise KDE's `org.kde.desktop`, in which the desktop's widget style draws the controls (Darkly here), otherwise Fusion (frontend.md, Look) | `846b61c`. Checked 2026-12-01 with unit tests, the view tests in both styles, and headless with the machine's own environment (`cage`, offscreen): the window, tile menu, tooltip, banner and changes panel drawn by Darkly, and `QT_QUICK_CONTROLS_STYLE` and qtengine's `quickStyle` still deciding. Installed with `./install.fish` from `aabe13d` the same day: the installed window, headless, picked `org.kde.desktop`, and the maintainer confirmed the look |
| Frontend F7: Android in the window. The window is a Wayland compositor (Qt Wayland Compositor) that the daemon starts Android's session on (`StartOn`, capability `display`, the session stopping as the window leaves the bus); Android's windows in tabs, the mouse as a finger, the wheel, Ctrl and the wheel to pinch, the keyboard | `f9263bb` `8776ea5` `ed792f4` `f50e01d` `45daefa`. Checked on hardware offscreen with the dev daemon (frontend.md, "F7: as built"), installed from `81debd4` on 2026-12-01. The maintainer's look the same day: it works, but the window looked bare, the resolution low, controls were missing, and Android's home was out of reach, hence the cleanup |
| Frontend, the window after F7's review: one top bar (tabs with icons, the current one in a rounded outline, Android's state, a power button), Home with a heading, the count, a search and Install APK, smaller tiles, the control rail (Back, Android home, volume, screenshot, fullscreen), Android's screen matching the window, and the keyboard focused once Android's window shows (frontend.md, "The window after the review") | `682275b` `2cdc2f5`. Checked 2026-12-01 with unit tests and on hardware, offscreen against the installed daemon: the screen fixed at the stage's 1052×656, a tap, a screenshot, the search, Android focused before any input, the rail's Back and Android home (§7). Then `ed0a344`: a test's taps reached Android late, and now go at once. Installed from `2f963f6` on 2026-12-01 and from `ed0a344` the next day, and checked with the screen locked, headless and offscreen (§7): `tst_e2e` 11 of 11 twice, the volume keys, Ctrl and the wheel, fullscreen with an app, "Restart it here". On the desktop on 2026-12-02, driven with ydotool (§7) |
| Freeze again after an `InstallApk`/`RemoveApp` that woke Android, whatever the result, unless an app window is open (`waydroid.open_windows`, Android's own suspend condition) or a `LaunchApp` overlapped (§6.5) | `8de4537`, verified 2026-11-28 (§7) |

## Environment (the maintainer's machine)

- Arch Linux, Hyprland on **Nvidia**. Waydroid **1.6.3** with **GApps**. The
  image is LineageOS 20.0 (**Android 13**, SDK 33).
- **Software rendering:** `egl=angle`, `vulkan=pastel` → `gpu=software`.
  Waydroid's GPU detection skips Nvidia (`refs/waydroid/tools/helpers/gpu.py:6`).
- Warm boot ≈ **10–13 s**. The first boot after `waydroid init` took ≈ 1 min.
  `ListApps` waits up to 60 s for Ready.
- **Android suspends to `frozen` when its 60 s screen-off timeout runs out
  and no app window is open** (`waydroid.open_windows` is `0`, §6.5), e.g. 60 s
  after boot. `frozen` is the normal idle state. Never call anything that runs
  `waydroid prop get` (or other CLI calls) just to read state while frozen,
  because it thaws the container.
- A session is often up on this machine (the tests from 2026-11-26 to
  2026-11-30 left it stopped). Don't `stop`/`Freeze` it or replace the
  installed daemon without being asked. Read-only `zxctl status` is fine.
- Starting a session D-Bus-activates `waydroid-container.service` (root). It
  stays active afterwards. Stopping it needs root.
- Install tests: F-Droid (`org.fdroid.fdroid`) is installed in Android
  (reinstalled on 2026-11-30, after the RemoveApp tests removed it). Copy
  its APK from Android's data instead of downloading it:
  `~/.local/share/waydroid/data/app/*/org.fdroid.fdroid-*/base.apk`.
  Copy it out (to the scratchpad) before a test that removes F-Droid: the
  uninstall deletes it. Stripping its `META-INF/` gives an APK Android rejects.
- App windows have the Wayland class `waydroid.<package>`. `hyprctl clients
  -j` shows them (filter by class; don't dump other windows). The maintainer
  keeps the screen unlocked during sessions, so Android's UI can be checked
  with `grim -g "<x>,<y> <w>x<h>"` on a Waydroid window's geometry. That grabs
  the screen area, not the window: first check that the window's workspace is
  visible (`hyprctl monitors -j`, `activeWorkspace`), or you capture whatever
  else is there.
- **Input:** `ydotool` (`ydotoold` runs as `ydotool.service`) moves the
  maintainer's real cursor and types on their keyboard. Use it only after they
  say they're away; otherwise ask first. Hyprland can send a key to one window
  without moving the cursor (keyboard focus goes to that window for the key,
  then back): `hyprctl dispatch 'hl.dsp.send_shortcut({ mods = "", key =
  "Return", window = "class:waydroid.<package>" })'` (`key`: an xkb name or
  `code:<n>`; `window`: a regex on the class). It can't click at a position.
  A `mouse:272` key always lands at pixel (1,1) of the window, and
  `hl.dsp.cursor.move` moves the real cursor (`Actions::pass` in Hyprland
  0.57.2). For taps, adb's `input tap` runs inside Android (see adb below).
  Any test that opens an Android window (LaunchApp, a dialog) still puts it on
  the maintainer's screen, so ask first while they're working. Starting a
  session flashes a `Waydroid` window too (§7, 2026-11-29). The maintainer
  wants a heads-up before such a run, so they can step away: prepare
  everything, say what will open, and start on their go.
- Hyprland **0.57** takes Lua dispatchers: `hyprctl dispatch
  'hl.dsp.window.close(…)'`. `hl.dsp` has `window` (close, move, fullscreen,
  pin, …), `workspace`, `cursor`, `focus`, `send_shortcut`, …. List a table's
  names with `hyprctl dispatch 'function() … error(names) end'`.
- `inotifywait` (inotify-tools) is installed, handy for watching the launcher
  entries. Stop background loggers by PID: `pkill -f` also matches the shell
  whose command line holds the pattern, and kills it.
- **adb:** Waydroid's adbd runs (`init.svc.adbd=running`) and listens on
  `<ip_address>:5555`, with `ro.adb.secure=1` and `ro.debuggable=0` (shell
  user, no root). The host has `adb` (android-tools 37). Its key,
  `~/.android/adbkey.pub`, was authorized on 2026-11-28 with the maintainer's
  OK by writing it to Android's `/data/misc/adb/adb_keys`
  (`~/.local/share/waydroid/data/misc/adb/adb_keys`, mode 0640, uid 1000, gid
  2000), with no prompt. Once the session is Ready: `adb connect
  <ip_address>:5555`; afterwards `adb disconnect` and `adb kill-server`.
  `adb_allowed_connection_time` is `0` since 2026-11-28 (the maintainer's OK),
  so Android keeps the key. If adb ever says `unauthorized`, check that
  `adb_keys` still holds the key before connecting again: an unknown key opens
  Android's "Allow USB debugging?" dialog on the maintainer's screen. Useful:
  `dumpsys power` / `activity` / `window`, `logcat`, `dumpsys SurfaceFlinger`
  (the HWC layers with their `TID:` names, §6.15), and `service call
  waydroidplatform <code> …`, which reaches Waydroid's platform service
  (integration doc §4; it doesn't check its caller). To answer a dialog,
  `uiautomator dump /sdcard/<f>.xml` gives its buttons' bounds for `input
  tap` (`android:id/button1` is OK, `button2` Cancel); `input keyevent
  KEYCODE_BACK` cancels it, and `KEYCODE_HOME` puts the launcher on top,
  which closes every Waydroid window. `logcat -c` fails while frozen.
- **Idle:** the Caelestia shell locks the screen after 210 s idle and turns
  the displays off after 240 s (`~/.config/caelestia/shell.json`,
  `general.idle`), and `hypridle` also turns them off after 240 s. Both
  honour Wayland idle inhibitors. Caelestia's toggle
  (`qs -c caelestia ipc call idleInhibitor isEnabled` / `enable` /
  `disable`) attaches its inhibitor to an invisible panel window with no
  screen set, which lands on DP-1. **When DP-1 is turned off, it drops off
  DisplayPort and takes that window with it, and the shell doesn't make
  it again:** the toggle still says on, but nothing inhibits, and the
  screen locks (found 2026-12-02: DP-1 dropped at 21:20:40 the day
  before, and `hyprctl layers -j` showed no such window on either
  monitor). Restarting the shell (`caelestia shell -d`) brings it back
  until DP-1 drops again. So for an unattended run, start a throwaway
  inhibitor with a window on every screen: a Quickshell config with an
  `IdleInhibitor` on a 1×1 transparent `PanelWindow` per
  `Quickshell.screens`, run with `qs -p <file> -n -d`, stopped with
  `qs -p <file> kill`. Since 2026-12-02 one runs as a stand-in, at the
  maintainer's request: `~/.config/quickshell/idle-inhibit/shell.qml`,
  started with `qs -c idle-inhibit -n -d` (not at login), switched with
  `qs -c idle-inhibit ipc call inhibitor toggle`, stopped with `qs -c
  idle-inhibit kill`. **It doesn't hold the session awake while the screen
  is locked:** with it on, a throwaway idle monitor honouring inhibitors
  went idle in 3 s on the locked screen (2026-12-02). Whether it holds the
  lock off while unlocked is still to check (the same probe, 10 s without
  input on an unlocked screen). The screen locked again that morning with
  it on, maybe by hand.
- **Monitors:** DP-3 (left, 2560×1440) stays connected when turned off;
  DP-1 (right, ASUS PG27AQDM) drops off, and Hyprland moves its
  workspaces to DP-3. The maintainer turns both off when away. Run test
  windows on a free workspace (3, 4, …; there are 15), never 1 or 2,
  which hold the maintainer's windows.
- Android's `/data` is `~/.local/share/waydroid/data`, and Android's system
  uid is 1000, the maintainer's uid. So `data/system/packages.xml` and
  `users/0/package-restrictions.xml` are readable (Android Binary XML).
- **Qt theming:** `QT_QPA_PLATFORMTHEME=qtengine` everywhere (the shell,
  the systemd user manager, the Caelestia shell that launches apps). Its
  config (`~/.config/qtengine/config.json`) gives Qt apps Caelestia's
  colors (dark, `caelestia.colors`), the Darkly widget style, Papirus-Dark
  icons, `Sans Serif` 12 (Noto Sans) and LXQt's dialogs. It sets no Qt
  Quick style (`theme.quickStyle`), so a Qt Quick app that picks none gets
  Fusion in those colors. zx-player picks `org.kde.desktop`
  (qqc2-desktop-style 6.32 is installed), in which Darkly draws the
  controls (frontend.md, Look). `QTENGINE_CONFIG=<file>` points qtengine
  at another config, e.g. one with a `quickStyle` to test. To see what a
  Qt app gets, a probe run with `QT_QPA_PLATFORM=offscreen` needs
  `QT_FORCE_STDERR_LOGGING=1`, or its output goes to the journal;
  `QT_LOGGING_RULES="qt.quick.controls.style.debug=true"` shows how the
  Qt Quick style was chosen.
- The systemd user manager's `PATH` lacks `~/.local/bin` (the shell's has
  it), hence the full path in the installed desktop entry.
- Qt 6.12, and no podman, docker or distrobox: an older Qt (the 6.8
  minimum) can't be tried here without installing one of them.
  `qt6-wayland` (Qt Wayland Compositor) installed by the maintainer on
  2026-12-01, for F7.

## Next

1. **F8, button mapping** (frontend.md, "F8: as built"): built on
   2026-12-02 (`5416720` `12bf6d4`), checked with unit and QML tests and
   offscreen on hardware, and installed the same day with F9 (below).
   The maintainer's try on 2026-12-03, in Clash of Clans on the desktop
   with real keys: W, A, S and D each moved the view as a finger's swipe
   would, and a tap key tapped. **Not checked:** a d-pad in a game that
   has one, swipe and repeat keys (no x86_64 game with a d-pad was found:
   most games are ARM only, see 7).
2. **GitHub:** `Azalea224/zx-player`, private, created on 2026-12-02 with
   `gh` at the maintainer's request; `origin` points at it. The same day,
   at their request, the history was rewritten to keep personal details
   out (Decisions, 2026-12-02) and `main` pushed. `origin` is HTTPS, and
   this repository's git config has gh's login as the only credential
   helper for github.com (`credential.https://github.com.helper`), so
   pushes need no SSH key and open no browser; the global helpers are
   untouched. Otherwise CLAUDE.md's rule stands: push only when the
   maintainer asks.
3. **The window after F7's review** (frontend.md, "The window after the
   review"): built from the mockup the maintainer approved on
   2026-12-01 (`682275b` `2cdc2f5`, then `ed0a344`), installed, checked
   offscreen on hardware and, on 2026-12-02, on the desktop, driven with
   ydotool while the maintainer was away (integration doc §7, "The
   installed window on the desktop"). Two small things seen on the
   desktop: a banner shrank Android's screen while it showed, **fixed
   on 2026-12-03** (the banners lie over an app's tab, opaque, and
   still push Home and Settings down; seen headless on Home only, not
   over a running app), and leaving fullscreen from the rail leaves the
   window maximized in Hyprland, **still open**: it wants a look on the
   visible desktop before a fix. How F7 came about: proposed after the first
   review, its questions answered,
   Qt Wayland Compositor chosen after `docs/compositor.md`, and the spike
   F7a (compositor.md, F7a results; integration doc §6.16, §7).
4. **GPU buffers (dmabufs)** (frontend.md, "GPU buffers"): offered by the
   window since 2026-12-02, at the maintainer's request, and checked
   headless with a GPU client on this machine's Nvidia card. **Android on
   the GPU in the window works:** the same day the maintainer installed
   waydroid-nvidia (github.com/Shiro836/waydroid-nvidia, AUR
   `waydroid-nvidia-bin` 0.2.0, the third-party Waydroid build with
   Nvidia drivers inside Android that Bazzite's Nvidia images ship) and
   picked its glibc-shim mode in the Settings tab; 3DMark's Steel Nomad
   then ran in the window, "faster than 99% of devices" (Android reports
   `egl=angle`, `vulkan=nvidia`, `gpu=hardware`). Its default mode,
   nvidia-prolapse, refuses driver 620 until a release has its ABI
   profile (waydroid-nvidia issue #41, fix proposed in
   Shiro836/nvidia-prolapse#1, unmerged as of 2026-12-02); glibc-shim and
   venus work on 620. **Since waydroid-nvidia 0.3.0 (2026-12-05) it
   doesn't:** its notes list profiles for 620.70.06 up to 621.73.03, and
   on 2026-12-06 the maintainer updated to 0.4.0 and switched this
   machine (driver 620.85.02) to nvidia-prolapse; `waydroid.cfg` has
   `nvidia_driver_mode = nvidia-prolapse`. Seen the same day in a
   headless sway window (1280x720, software Qt Quick) against the real
   daemon: Android ready 10 s after the window opened, `gpu=hardware`,
   `egl=angle`, `vulkan=nvidia`, SurfaceFlinger's renderer "ANGLE
   (NVIDIA, Vulkan 1.4.354 (... RTX 3090 Ti (NVK NV172)), NVK-26.2.5)";
   Calculator took clicks (7 + 8 = 15); Settings opened as a second app
   and its tab switched back and forth with SurfaceFlinger's pid
   unchanged; the picture filled the window after the output went to
   1600x900 (`wm size` stayed 2560x1440, with the reconnect property
   on). The black strip under Calculator is there in this mode too.
   **Not seen in this mode:** any game, sound, video decoding, a
   translated (ARM) app, the visible desktop, glibc-shim or venus with
   0.4.0. Everything seen before that date was in glibc-shim or venus
   with 0.2.0. Not checked on an Intel or AMD machine.
5. **F9, Android's images in Settings** (frontend.md, "F9"; api.md;
   integration doc §6.17): asked for on 2026-12-02, its mockup and three
   choices approved the same day, and built: `GetImages`, `CheckImages`,
   `ChangeImages`, `CancelImages` in the daemon, `zxctl images`, and a
   Settings tab in the window. Checked with tests and, read-only, against
   this machine's Waydroid and `ota.waydro.id`, and installed the same
   day (below). On the desktop the same day, the maintainer switched
   waydroid-nvidia to glibc-shim from the tab: the daemon ran
   `waydroid-nvidia-setup --mode glibc-shim` through `pkexec`, the
   password dialog came from the desktop's polkit agent although the
   daemon is a systemd user service, and the change took 19 s. **Not
   checked:** a system image change (it downloads and replaces the
   installed images: the maintainer's call), and the password dialog for
   other update servers. **Seen:** Play Store downloads are slow (82 MiB
   in about 3 min, while 3DMark's own download inside Android ran at
   24 MiB/s). Diagnosed the same day (integration doc §7, "Play Store
   downloads over QUIC"): Play's own QUIC client lets each connection
   take in only 64 KiB every half second to a second. Waydroid's network
   and the servers are fine, and with UDP port 443 blocked for Android,
   Play falls back to TCP and downloads at 5.6 to 8 MB/s. The maintainer
   asked for that block as a setting the same day, and it is built:
   Settings, Network, "Download apps over TCP" (frontend.md, F9;
   `GetNetwork`, `SetQuicBlocked` and `zxctl network` in api.md;
   integration doc §6.18). Checked with tests, `systemd-analyze verify`
   and a read-only `GetNetwork` on this machine, and installed the same
   day (below). The maintainer turned it on in the installed window: the
   password dialog came up, the change took 4 s, and QUIC from inside
   Android was refused while TCP ran at 25 MB/s (integration doc §6.18).
   **Not checked:** the block coming back after a reboot, and a Play
   download with it.
6. **Arch only since 2026-12-03** (Decisions; docs/packaging.md,
   `c867fcf`): the workflow builds the Arch package alone, and what
   follows about the AppImage, .deb and .rpm is 0.1.0's history. The
   changed workflow hasn't run yet.
   **Release 0.1.0** (docs/packaging.md): asked for on 2026-12-02, a
   GitHub Actions workflow that builds an AppImage, a .deb, an .rpm and an
   Arch package (with its PKGBUILD) and publishes them as a release when a
   version tag is pushed, and the version set to 0.1.0 everywhere. Six
   runs by hand found and fixed the deb's QML-module check, the AppImage's
   Qt libraries and Wayland plugin, the packages' use of Qt's private API
   (they build without ahead-of-time QML now), the AppImage's GPU buffers
   (Qt 6.12.1 and the compositor's dmabuf plugins) and its blank icon-only
   buttons (an installed icon theme, QtSvg). The sixth, run 46961923197,
   passed at `42cb78f`. At the maintainer's word the tag `0.1.0` was pushed
   at `42cb78f` the same day, and its release run, 46964840702, passed
   and published the release: the AppImage, .deb, .rpm, .pkg.tar.gz,
   PKGBUILD, source tarball and SHA256SUMS
   (`gh release view 0.1.0`). The AppImage looked at the same day: the
   sixth run's artifact (the same commit, not the release's own file),
   extracted to a scratch directory, its `AppRun` run in a headless `cage`
   with `QT_QUICK_BACKEND=software` and no `QT_QPA_PLATFORMTHEME`, against
   the installed daemon with Android off. The window came up in Fusion
   with the app grid, and the settings and power buttons drawn; nothing
   was started. **Not checked:** the release's own AppImage, any package
   installed on its distribution, and the AppImage on a machine without
   the daemon installed. GitHub's log and artifact downloads were
   throttled that
   evening ("Egress is over the account limit", then 50 KiB/s); `gh api
   --allow-escape-sequences repos/Azalea224/zx-player/actions/jobs/<id>/logs`
   got the logs. Left for later: GPU buffers with Qt older than 6.12 (the
   .deb's 6.8, the .rpm's 6.11), e.g. falling back to Qt's
   `linux-dmabuf-unstable-v1`, which needs a check on hardware first.
8. **Packages for the AUR, updates, and Qt updates** (asked for on
   2026-12-03; docs/packaging.md, frontend.md "zx-player's own updates,
   and another Qt", api.md `CheckUpdate`): three PKGBUILDs
   (`zx-player`, `zx-player-git`, `zx-player-bin`), a pacman hook that
   asks for a rebuild after a Qt upgrade, the window's own check for
   another Qt (Qt's viewporter then, and a pill in the top bar), a daily
   workflow that rebuilds the release's package for Arch's Qt
   (`rebuild.yml`), and Settings' zx-player section, which asks GitHub
   for the newest release. **Not done, on purpose:** publishing to the
   AUR (later, the maintainer's account), an updater (for AppImages,
   once there is a way to build them with Qt's private API), and an
   exact Qt dependency in `zx-player-bin` (it would block system
   upgrades until the rebuild reached the AUR; packaging.md).
   **Not checked:** either workflow on GitHub (nothing was pushed),
   `zx-player-git`'s build (it clones `main` from GitHub, which doesn't
   have these commits yet), the hook in a real pacman transaction, and
   the update section in the window against the real daemon. Not
   installed.
7. **From the maintainer's use, 2026-12-03** (integration doc §7, "A
   second app, and a resize, with waydroid-nvidia's hwcomposer"):
   * **A second app over an open one ended Android's display**, with
     waydroid-nvidia's hwcomposer: it commits a viewport larger than its
     buffer, and Qt's viewporter ended its connection. Every tab went,
     and Android needed a restart; the maintainer saw it with Clash of
     Clans. **Fixed** in `bc69802`: a viewporter of the window's own,
     through Qt's private API, that doesn't check the source against the
     buffer (`frontend/src/viewporter.h`). Checked on the desktop the
     same day: Calculator, Settings and Clash of Clans open in three
     tabs, two snapshots made, no connection lost, and Calculator's tab
     live again on a click. Installed on 2026-12-03.
   * **Android's screen doesn't follow the window.** Built as asked,
     and parked on the branch `wip/resize-follows-window` (`23d220f`,
     tests pass): the window configures Android's windows at the
     stage's new size once a resize settles. On this machine Android
     keeps its size, because waydroid-nvidia's hwcomposer sends no
     reconnect unless `ro.vendor.composer.safe_primary_reconnect` is
     set, and taps then miss, so it isn't on `main`. **Next:** the
     maintainer's call whether to try that property (root, in
     Waydroid's config; the fork doesn't vouch for this image), then
     the branch again with it. **Since 2026-12-03 on `main`, off by
     default** (`"followWindow": true` in
     `~/.config/zx-player/settings.json`; frontend.md, "Foundations
     after 0.2.0"), with every open window configured, overlays too.
     The property can be set with `zxctl tuning set --reconnect on`
     (the password; Android stops). To try: both together.
   * **ARM apps:** few apps run without an ARM translation layer.
     **Built** the same day at the maintainer's request (item 9).
   * **Button mapping's profile for Calculator** has a d-pad from the
     maintainer's try: theirs to remove.

9. **ARM translation from Settings** (asked for on 2026-12-03;
   integration doc §6.19, api.md, frontend.md "ARM apps"): `3928bbf`
   and `f22e6b6`. Settings, "ARM apps", offers
   libndk_translation (recommended on this AMD machine) and libhoudini.
   On the click the daemon stops Android, downloads the archive
   waydroid_script names (a third party's GitHub repositories; pinned
   by SHA-256; proprietary, never shipped), and after one password
   dialog copies it into Waydroid's system overlay, sets the properties
   and runs `waydroid upgrade -o`. The ABI list among those properties
   is what makes stores offer ARM-only apps. `zxctl translation
   [libndk | libhoudini | remove]` does the same by hand. **Not checked
   on hardware:** nothing has been installed yet, since it needs the
   maintainer's password. So unknown: whether ARM games run with
   waydroid-nvidia's glibc-shim (nobody has reported one), and whether
   Play offers them at once or only after its data is cleared (the
   window says to clear it if not). **Next:** the maintainer installs
   it from Settings and tries an ARM-only game.
11. **Control presets** (asked for on 2026-12-03, "if possible";
   frontend.md, "Control presets: as built"): `0a645b0`. The controls
   editor's Presets button loads a ready-made layout: five templates,
   and thirteen well-known games that start from a template and say
   so (Clash of Clans too: the layout in the maintainer's profile was
   only a quick try, not one to ship). Seen offscreen in the window
   against the real daemon. **Not checked:** any layout in its game
   (most need item 9 first). Real per-game layouts
   can replace a `"template"` with a `"profile"` once a game runs here.
12. **The window's own look** (asked for on 2026-12-03; frontend.md,
   "The look"): a Qt Quick Controls style of our own instead of the
   desktop's, after Material You, Catppuccin and Luciole: Catppuccin
   Mocha surfaces in layers, a green accent, rounded cards and pills,
   Rubik. Seen offscreen only, against the real daemon. **Next:** the
   maintainer's eyes on it; the accent and a light variant are open.
13. **Checks before the next release** (2026-12-03, headless against
   the real daemon and Android, `tst_e2e` without its install steps,
   run repeatedly): three faults found and fixed.
   * An app launched within about 60 ms of Android's boot got no window
     in 3 of 7 boots (a click on an app while Android is off does
     that). The daemon now gives Android 2.5 s after its boot before
     `LaunchApp` starts the app (`BOOT_SETTLE`); 14 of 14 since.
   * A click on an app in the moment Stop had changed the state but not
     yet answered left the app waiting for three minutes: the Start was
     skipped. It is now sent once Stop is back (`AppListModel`).
   * The Google app's `GoogleDiscoverWindow#…` window got a tab of its
     own. Windows whose app id has a `#` get none (`AndroidWindows`).
   Also seen passing there: a second app beside the first, both tabs
   kept, and the window's process exiting cleanly. **Still not
   checked:** a translation layer installed (needs the password) and an
   ARM game; install and uninstall in this pass (`tst_e2e`'s steps 3
   to 5 need a person at Android's dialog); anything on the visible
   desktop, the new look included.
14. **0.2.0, tagged 2026-12-03** (asked for: tag and push once every
   check passes). Before the tag, from a clean export: the daemon's 144
   tests, clippy and fmt; the frontend's 17 ctest suites, qmllint and
   the formatters, also built without the QML cache as the packages
   are; `packaging/arch/build.sh` making the package, whose window
   started offscreen; and item 13's pass against Android four more
   times on the installed build. Released with item 13's "still not
   checked" list as it stands, the ARM layer above all (the changelog
   says so).
10. **Stores to add, for 0.3.0** (asked for on 2026-12-03; a plan.
   Built on 2026-12-04 with three of the stores and an offer on Home in
   place of the tile, see "Stores" at the top; what follows is the plan
   as it was): other app stores and APK sources as optional
   one-click installs, since Play alone doesn't cover everything.
   * **In the window:** an "Add stores" tile that is always on Home
     (not an Android app; it opens Settings at a "Stores" section),
     and that section: one row a store with what it is, where its APK
     comes from, and "Install". Installed ones show as installed (the
     package is in the app list).
   * **In the daemon:** `ListStores() → aa{sv}` and `InstallStore(s
     id)`, with a capability `stores`. It downloads the store's APK
     from the store's own address as the user, checks it, and installs
     it the way `InstallApk` does (`waydroid app install`; no adb
     needed, and Android must be running). No root.
   * **Checking the download:** by the APK's signing certificate
     (SHA-256 pinned per store), not the file's checksum, so a store's
     newer release still installs. `apk.rs` reads only the package
     name today, so it needs the APK Signature Scheme v2/v3 block read
     and verified, or `apksigner` as a dependency: to decide.
   * **Which stores** is the maintainer's call. Candidates, each from
     its own site: F-Droid (free software only), Aurora Store (Play's
     catalogue without a Google account), Obtainium (APKs straight
     from projects' releases), APKMirror's installer (for the split
     APKs its site serves) and Uptodown. Left out unless asked for:
     APKPure and Aptoide (APKPure's own client shipped malware in
     2021; Aptoide's catalogue is less curated).
   * **With it:** stores decide what a device may install from its ABI
     list, so ARM translation (item 9) comes first for games.

## The roadmap after 0.2.0

**It is `docs/ROADMAP.md`**: every job in order as a checklist, each item
with the release it is for, approved by the maintainer on 2026-12-03 from
a plan made of what they asked for that day. The goal: someone with a
card of an RX 580's or GTX 1060's power plays the hardest ARM mobile
games at 30 fps, with BlueStacks' features and none of its adverts.

* **Arch first** (the maintainer, 2026-12-03): the one base the
  maintainer can test is the one supported (tier 1; 26 % of Steam's
  Linux users, 48 % once a stable SteamOS has binder, which joins it
  then). The Debian/Ubuntu and Fedora bases are tier 2, "on paper": one
  AppImage with its own Qt 6.12, started in a container of each by the
  release workflow and otherwise untested, and nothing else, ever (no
  other packages, no code per distribution). That AppImage is job 3
  (0.4.0), blocks no Arch release, and isn't built. **Job −1** is only
  the rules that keep new code from assuming Arch (CLAUDE.md,
  "Portability"). All of the code was looked at against them on
  2026-12-03 (ROADMAP −1.5): the window got its own icons for where no
  icon theme is installed, `qt6-svg` became a dependency, two notices
  stopped naming `install.fish`, and a missing curl or pkexec is said as
  such. Tested headless only; the installed window still has the
  desktop's icons, which come first. The README says how to build from
  source (into `/usr/local`, checked into a staging directory on Arch).
* **Job 0, the foundations, built on 2026-12-03** and on no hardware yet
  (frontend.md, "Foundations after 0.2.0"; integration doc §6.20,
  §6.21): the window's settings store, Android's properties in one root
  step (`GetTuning`, `SetTuning`), the daemon's adb channel (`GetAdb`,
  `TestAdb`), one window and `zx-player --launch`. `zxctl tuning` and
  `zxctl adb` read fine against this machine; `zxctl tuning set` (the
  password), `zxctl adb test` (Android running, with the new daemon) and
  `--launch` against Android are the maintainer's to try or to ask for.
  Not installed.
* **Job 1, proving what shipped:** the push and the release notes (the
  permission check refused them twice: the maintainer's to run), libndk
  and an ARM game, the look on the desktop. Following the window is on
  `main` behind a setting (item 7), a banner no longer shrinks Android's
  screen (item 3), fullscreen leaving the window maximized is open.
* **Built ahead on 2026-12-03, headless, while the maintainer was away**
  (told to go on into the later jobs, to skip whatever needs hardware or
  a weighty choice, and to pick the small choices). None of it is
  installed or was seen on the desktop or against Android; each has its
  "Not checked" in frontend.md, "After the foundations".
  * Job 2: Settings' Display section (density and the reconnect
    property through `SetTuning`), Android's resolution, a frame rate
    limit and a frame counter, the compatibility list with PUBG Mobile
    and CoD Mobile as not supported, the install hint by system, and
    GameMode while an app is open (off unless asked for). The limit
    (2.3) and the counter (2.5) stay unticked until seen with Android:
    the limit may need frame callbacks held back, and the counter counts
    the surface's commits, which hwcomposer may make on subsurfaces only.
  * Job 5: themes (`docs/themes.md`): fifteen built in with accents,
    files of one's own reloaded live, System and Caelestia. 5.5 and 5.6
    stay unticked until seen following the real desktop; the settings
    portal's colors and a Caelestia importer aren't built.
  * Left alone on purpose: the device profile (2.6), the GPU-name
    override (2.7), stores (2.10, the certificate pins need downloads),
    split APKs (2.11), the background mode of 2.8, Rubik inside the
    binary (−1.6, a download), all of job 3 and job 4 (4.1 is a spike on
    the real compositor, and the rest stands on it), and job 6 (each
    item needs Android running or the desktop).
* **Then** stores (0.4.0), the AppImage (0.4.0), controls and
  gamepads (0.5.0), the rest of everyday comforts (0.7.0), and 1.0.0
  once a tester's card of that class shows 30 fps.

**Versions moved by one** against the first plan (which had the
foundations in 0.2.1 and stores in 0.3.0, as item 10 above still says):
the foundations add D-Bus methods and a command-line option, so by
semantic versioning they are 0.3.0, and each later job is one minor
release later.

The review on 2026-12-01, of the installed F1 to F6: the app launcher's
entry is fine; the window looked like Qt's default instead of the
desktop, fixed in `846b61c`, installed and confirmed; installing an APK
from the window works (the maintainer, by hand); the design as a whole
isn't approved: the maintainer asked for Android inside the window, with
button mapping, and with taps and drags (F7 and F8). Their look at the
installed F7, the same day: it works, but the window looked bare, the
resolution low, controls were missing, and Android's own home was out of
reach (zx-player's Home is just a tab away). They approved a cleanup
from a mockup: the control rail on the right, Android's screen matching
the window, zx-player's Home as the home screen, the same design
tightened, the current tab in a rounded outline.

**The maintainer's tests of `0e6178c`, and what followed** (2026-12-03;
integration doc §7 has the table). Uninstalling works. Fixed after
them and seen on hardware with the dev build: the frame limit, the
counter (now a cell), `--launch`, the navigation bar (now over adb, at
once). Fixed and seen only in tests: the changes panel at the bottom
left, the light themes' contrast. **Since then both games play** at 60 frames a second in glibc-shim
mode, Star Rail with libhoudini (the maintainer, the same evening);
the D-pad felt a little clunky, and its finger now glides instead
of jumping, which the maintainer found fine. Before that no
3D game played, for three different reasons outside the window (libndk's
abort with Star Rail, the hwcomposer dying in one driver mode, a black
screen under ANGLE in venus mode); what to try next is in §7 and is
the maintainer's. Also open: `tst_e2e`'s uninstall step still expects
Android's dialog; old `zx-player-<pid>` sockets are left in
`$XDG_RUNTIME_DIR`. Fullscreen leaving the window maximized (1.7) is
fixed, and so is a resize cutting Android's picture where the
hwcomposer keeps its size (frontend.md).
Machine state left: driver mode venus (the maintainer's change),
`wd-venus.service` started and not enabled, Android's navigation bar
hidden with `androidNavbar` false in the settings to match.

**0.3.0 is prepared** (2026-12-03, at the maintainer's word to get the
next release out): the version is set in every place, the changelog
has its section, and roadmap items 0.3 and 1.5 moved to 0.4.0. `main` and
the tag `0.3.0` were pushed the same day at the maintainer's word, and
the release is published (the package, both PKGBUILDs, the source and
checksums).

Installed on 2026-12-03 from `ae13c31` (0.3.0's code), at the
maintainer's request, with Android off and no window open.

Installed before that on 2026-12-03 from `acd8af3`, with Android off and no window
open: the fullscreen and resize fixes.

Installed before that on 2026-12-03 from `8f3b1a2`, at the maintainer's word with
their window open and Android running: the D-pad's glide and the two
games in the compatibility list. Android stayed up through it.

Installed before that on 2026-12-03 from `9a6ff2d`, with Android off and no window
open, for the maintainer's next tests. Checked after it: `zxctl status`
and `zxctl adb` answer (supported). The installed window wasn't opened.

Installed before that on 2026-12-03 from `0e6178c`, at the maintainer's request for
their tests, with Android off and no window open: the foundations, job
2's display settings, themes, removal through adb and the navigation
bar's switch. Checked after it: `zxctl tuning` (supported, `navbar`
true) and `zxctl adb` (supported, the key not listed yet, which needs
Android up). Android wasn't started and the window wasn't opened.

Installed before that on 2026-12-03 from `f22e6b6`, at the maintainer's request,
with Android off and no window open: the second app's fix, the update
check, ARM translation and the presets. Checked after it: the daemon's
capabilities (with `translation` and `update`), and `zxctl translation`
(supported here, Android 13 read from the image, libndk recommended,
nothing installed). The installed window wasn't opened.

The install before it, with `./install.fish`,
on 2026-12-02 from `bc2c1d6`, at the maintainer's request, with
Android off and no window open: the QUIC switch in the daemon
(capability `network`) and the window (Settings, Network). The installer
restarted the running daemon. Checked after the install: the daemon's
capabilities, `zxctl network` (this machine can block QUIC; it isn't
blocked), and the installed window headless in `cage`, starting cleanly
with nothing started. The install before it, of `51522b4` the same day,
brought F8's button mapping, the window's GPU buffers, and F9's images
(capability `images`), and was checked with `zxctl images` and `images
check` against this machine's Waydroid and `ota.waydro.id`, and the
installed window headless, with the gear in its top bar, a GPU client's
dmabufs drawn in a tab, and nothing started. Before that, the install
of `ed0a344` (the window after the cleanup) was checked with `tst_e2e`
against the installed daemon. Reinstall after changes
that should reach the window (the maintainer's call). Left for later in
the design: one instance of the window only, a setting to start Android
with the window, and `InstallApkFd` for sandboxed clients.

**What the frontend must get right** is in `docs/api.md`: raise method
timeouts (`ListApps` waits up to 60 s for Ready, `InstallApk` ≥ 5 min,
`RemoveApp` ≥ 7 min), treat `frozen` as idle (not "off"), re-list on
`AppsChanged`, hide features missing from `Capabilities`, don't ask before
`RemoveApp` (Android's dialog does, maybe in the open app's window: point the
user to it) and take `Cancelled` as a normal answer, and warn on
`gpu=software`. F1 to F6 cover all of it.

## Decisions since the API's approval

- 2026-11-28: InstallApk returns the package name; InstallApk and RemoveApp
  freeze again; the adb key never expires.
- 2026-11-29: RemoveApp goes through Android's own uninstall dialog over App
  info and waits for the answer, with a new `Cancelled` error, and `remove`
  is back in `Capabilities` (`1e6bafe`, integration doc §6.15).
- 2026-11-30: with an app window open, the dialog shows inside that window
  instead (`041243a`, integration doc §6.15). The daemon's own RemoveApp run
  that day (§7) went as specified, except that with an app open every
  removal left App info's window behind, showing its last frame, and the
  maintainer asked for a fix. Bringing the launcher up afterwards would not
  do: it closes every Waydroid window, the user's app included. Checked on
  hardware the same day (§7): with Calculator open, the dialog came up
  inside its window and nothing was left behind, after Cancel and OK alike.
  With no window open, App info is still used.
- 2026-11-30: the frontend's open questions (frontend.md, Resolved
  questions), all as proposed except the look (Fusion with the desktop's
  colors, not Material) and the minimum Qt (6.8, not 6.5). The API gets a
  `Gpu` property (F5), and the list from the launcher entries comes with
  launching while Android is off (F6).
- 2026-11-30: F6's design, as proposed: `ListCachedApps` as a new method
  (`ListApps` unchanged), the daemon's `XDG_DATA_HOME` while there is no
  session (the one exception to session paths from `GetSession`, now in
  CLAUDE.md), and the entries as the grid's source in every state.
- 2026-12-01: on review, the window takes the desktop's style instead of
  Fusion with the desktop's colors (frontend.md, Look; `846b61c`).
- 2026-12-01: the design isn't approved as a whole: the maintainer wants
  Android inside the window, with button mapping, and with taps and drags.
  Proposed as F7 and F8 (frontend.md), with open questions.
- 2026-12-01: F7's answers as proposed (closing the window stops Android,
  tabs only, 1280×720, the mouse as a finger, the four first controls),
  and, after an assessment (compositor.md), Qt Wayland Compositor to host
  Android's display, to be checked by the spike F7a.
- 2026-12-01: after the look at F7, a cleanup from an approved mockup:
  the control rail on the right, Android's screen matching the window
  when Android starts (instead of 1280×720), zx-player's Home as the
  home screen (Android's own stays hidden), and the current tab in a
  rounded outline rather than a shadow (frontend.md, "The window after
  the review").
- 2026-12-02: the history rewritten at the maintainer's request,
  with `git filter-branch`, to keep personal details out. The old D-Bus
  identifier, on the maintainer's personal domain, became
  `dev.example.ZxPlayer` in `docs/api.md`'s two versions that had it
  (`1acc983` added it, `0b5a06a` renamed it), and the six commits that
  had a personal email address as their author's got the GitHub noreply
  address the others use. Every commit got a new hash; five commit
  messages and the docs cite the new ones. The files at the tip are
  unchanged. A bundle of the history before the rewrite is in
  `.git/zx-player-before-rewrite-2026-12-02.bundle`, never pushed: delete
  it once it isn't needed. Further rewrites are the maintainer's call.
- 2026-12-02: the maintainer chose GPL-3.0 for zx-player, recorded as
  GPL-3.0-or-later as proposed: `LICENSE` (the GPL's text), the daemon's
  `Cargo.toml` and the README. It fits Qt Wayland Compositor, which the
  frontend links under GPL-3.0's terms (compositor.md, A, License), and
  Waydroid, which is GPL-3.0-or-later.
- 2026-12-02: releases are built by GitHub Actions from one source
  tarball, as an AppImage (Qt 6.12.1 bundled), a .deb (Debian 13), an .rpm
  (Fedora's latest) and an Arch `.pkg.tar.gz` with its PKGBUILD, as the
  maintainer asked; tags are the bare version (`0.1.0`), and
  `packaging/version.sh` holds every place that names it to the daemon's.
- 2026-12-03: Arch only until the project is somewhat mature, the
  maintainer's decision: the AppImage, .deb and .rpm are dropped
  (`c867fcf`), no other system is a target, and the frontend may use
  Qt's private API (first for the viewporter, `bc69802`).
- 2026-12-03: three Arch packages, as other projects have them
  (`zx-player` from the tagged release, `-git`, `-bin`), ready for the
  AUR but not published: the project is too immature yet (the
  maintainer). The repository is public since that day, by the
  maintainer's hand. Settings checks for a newer release; how updates
  are offered on Arch is still open (for now: the release's page,
  2026-12-04; nothing is in the AUR), and an
  updater is meant for other systems' builds later.
- 2026-12-03: no exact Qt dependency in `zx-player-bin`, the
  maintainer's decision: a Qt update gets a new `pkgrel` and a new
  binary (`rebuild.yml`), as is customary for Arch packages.
- 2026-12-03: nothing is reported to waydroid-nvidia, whose developer
  seems away: zx-player is made to work with it as it is, as far as the
  window can, and if it stays unmaintained, forking it to patch it is an
  option for later (the maintainer's words).
- 2026-12-02: slow Play Store downloads come from Play's own QUIC client
  inside Waydroid (integration doc §7), so the maintainer asked for a
  setting that blocks QUIC for Android: a root-owned drop-in for Waydroid's
  container service with an nftables table of ours, written through
  `pkexec` from the Settings tab (integration doc §6.18).

## How changes are checked off hardware

- **Each commit, before committing:** stage it, then build and test the
  staged tree from a clean export (CLAUDE.md): `git archive $(git
  write-tree)` into a fresh directory, the daemon with a `CARGO_TARGET_DIR`
  of its own (`CARGO_NET_OFFLINE=true` works: every crate is cached), the
  frontend in a build directory of its own (ctest, `all_qmllint`,
  `clang-format`, `qmlformat`, as in frontend.md). `Nothing to do for
  target zxplayer_core_qmllint` is normal lint output.
- **The dev daemon without touching the installed one:** run it on the
  tests' private bus, `dbus-run-session
  --config-file=frontend/tests/session.conf`. It reads Waydroid's state on
  the system bus as usual, without starting anything, so e.g. `zxctl apps
  --cached` with Android off, or the window against it, headless in `cage`
  (frontend.md), work there.
- **How the views look, without the daemon:** `tst_qml -input <file>.qml`
  runs a scratch `TestCase` (with `visible: true`: a `TestCase` is
  invisible by default) that creates the views from
  `file:<repo>/frontend/qml` with plain inputs, behind a `Rectangle` in
  `SystemPalette`'s window color, and saves `grabImage(testCase)`, popups
  (menus, tooltips) included. `QT_QUICK_CONTROLS_STYLE` picks the style.
- **install.fish without touching the machine:** a throwaway `HOME`, stub
  `systemctl` and `busctl` first on `PATH` that only log, `RUSTUP_HOME` and
  `CARGO_HOME` pointing at the real ones, `CARGO_NET_OFFLINE=true`, and
  `TMPDIR` in the scratchpad; then `--uninstall` the same way.

## How hardware runs are driven

- **Dialogs** (the RemoveApp runs): run the dev daemon in the background
  with `RUST_LOG=info,zxplayer=debug` after `systemctl --user stop
  zx-playerd`, run `zxctl remove` in the background (it blocks until the
  answer), poll `adb shell dumpsys activity activities` until
  `topResumedActivity` is `…UninstallerActivity`, then press Cancel or OK
  with `uiautomator dump` and `input tap` (adb bullet above). To start from
  `frozen`, wait: Android suspends 60 s after the last input (adb key
  events count) once no window is open. When done, kill the dev daemon by
  PID and `systemctl --user start zx-playerd`.
- **End to end** (`tst_e2e`, three times on 2026-11-30): against the installed
  daemon when it is current, otherwise the dev daemon swapped in as for
  the dialogs. `tst_e2e` run with `ZX_E2E=1 ZX_E2E_APK=<copy of F-Droid's
  APK> QT_QPA_PLATFORM=offscreen`, `zxctl watch` logging in the background,
  and a script that waited for Ready (`zxctl status`), connected adb and
  answered the two uninstall dialogs (Cancel, then OK) with `uiautomator
  dump` and `input tap`. Every time, after Android stopped, `adb
  kill-server` hung: kill the adb server process by PID.
- **The window with Android, offscreen** (F7 and its cleanup,
  2026-12-01): a throwaway Qt Quick Test run by `tst_e2e`'s binary,
  `tst_e2e -input <file>.qml`, with `ZX_E2E=1 ZX_E2E_APK=/nonexistent.apk
  QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software
  QT_FORCE_STDERR_LOGGING=1`. It creates `Main` from
  `file:<repo>/frontend/qml`, starts Android with the window's power
  button against the installed daemon (it has `StartOn` since
  `81debd4`), and saves `grabImage` screenshots. Android draws on the
  window's own socket, so nothing shows on the maintainer's screen; stop
  it at the end and wait for `stopped` before the next run, or two runs
  stop each other's Android. `findChild` doesn't reach into the tabs'
  pages: search `children` (`tst_e2e`'s `findItem`). Under
  `dbus-run-session --config-file=frontend/tests/session.conf` the same
  runs without any daemon or Android, for the window's own behavior.
  Screenshots from the rail go to `~/Pictures/zx-player`: delete them
  afterwards. Before `ed0a344`, a tap from such a test reached Android
  only with the next tap or screenshot (frontend.md, "Sending at once").
- **The desktop** (2026-12-02): before driving it with ydotool, check that
  the screen is unlocked (`qs -c caelestia ipc call lock isLocked`) and the
  display on (`hyprctl monitors -j`, `dpmsStatus`). On a locked screen
  ydotool would type into the lock screen. Never unlock it: tell the
  maintainer and run what can run offscreen instead. Launch the window
  on a free workspace with `hyprctl dispatch 'hl.dsp.exec_cmd("<script>",
  { workspace = 3 })'` (or move it there, `hl.dsp.window.move({ workspace
  = 3 })`), and show it with `hl.dsp.focus({ workspace = 3 })`; screenshot
  only its geometry (`grim -g`). Position the pointer with
  `hl.dsp.cursor.move({ x =, y = })` (layout coordinates) and click with
  `ydotool click 0xC0`. **Check every click first:** screen unlocked, the
  same monitors as at the start, the window's workspace showing, the
  point inside the window with nothing floating over it, and zx-player
  focused afterwards. On 2026-12-02 DP-1 dropped mid-run, the window's
  workspace moved behind the maintainer's, and a click computed from the
  window's new place landed in Firefox, which opened a file upload
  dialog (cancelled, nothing uploaded). Keys and text only while
  zx-player is focused. A drag needs real motion while the button is
  down (`ydotool mousemove -x 0 -y -40`): Hyprland's cursor warps send
  none. Afterwards, show the maintainer's workspace again.
- **Android in a compositor of our own** (the spike F7a, 2026-12-01): a
  throwaway Qt Wayland Compositor nested in a headless `cage`, so nothing
  shows on the maintainer's screen, commands and screenshots through a
  FIFO, the session as a transient unit of its own with
  `WAYLAND_DISPLAY` set to the compositor's socket (compositor.md, "F7a:
  how it runs"). Android's pointer location overlay (`settings put system
  pointer_location 1` over adb, then `settings delete`) shows the touches
  Android gets.
- The 2026-12-01 and 12-02 sessions left the machine as they found it,
  apart from the reinstalls (from `aabe13d`, `81debd4`, `2f963f6`, then
  `ed0a344`) and `qt6-wayland`: Android stopped, the daemon running, no
  adb server, Caelestia's idle inhibitor toggle as it was (on, without
  its window), the throwaway inhibitor stopped, workspace 2 showing on
  DP-3, Android's pointer location off again, F-Droid installed,
  nothing left in `~/Pictures`. The
  spike's quit test left
  `~/.local/share/waydroid/data/waydroid_hwc_wayland_error.txt` behind,
  the hwcomposer's own log of lost compositors.

## Known limits

- **RemoveApp through adb isn't proven** (2026-12-03): with adb
  installed the daemon removes with `pm uninstall` and the window asks
  first; it has run against fakes only. Without adb, or where Android
  doesn't take the daemon's key, the dialog's way below still runs.
- **RemoveApp without adb** (§6.15) needs the user's answer in Android's dialog. With an
  app window open, it shows inside that window, wherever it is (maybe out of
  the user's sight). With none open, it shows over the app's App info page,
  which stays open after a Cancel. Removing the very app the dialog shows
  over, while another app is open beneath it, leaves the removed app's window
  behind, and with that app's notification prompt up, a package installer
  window too (§7, 2026-11-30). `Cancelled` also covers an OK that leaves the
  package installed (system apps). The dialog is seen through the installer's
  `oom_score_adj` in `/proc`, so with `hidepid` a Cancel ends in `Timeout`.
  Installs wait while a dialog is up.
- **Awake after an unfreeze without a window** (§6.5): a failed LaunchApp
  leaves the container `running`. InstallApk and RemoveApp freeze it again,
  but an app launched outside zx-player in the moment between their
  `waydroid.open_windows` read and the freeze is frozen with Android.
- **Early Ready:** inference runs once per session. If the daemon restarts
  *while Android is rebooting inside a session that had already unlocked*, the
  old `.desktop` mtimes make it report Ready early (§6.9).
- GPU keys stay empty for a session discovered `frozen` until something thaws it
  (by design: no thaw just to read props).
- **ListCachedApps** (§6.11): with no session it reads the entries under
  the daemon's `XDG_DATA_HOME`. After a session started outside zx-player
  with another `XDG_DATA_HOME`, the window lists, while Android is off,
  the apps of the Android that zx-player would start, not that one's. An
  entry's name is Android's label as of when the session wrote it.
- **AppsChanged** (§6.14): changes to apps without a launcher entry made
  outside zx-player go unseen. One change can give two signals, and every boot
  gives one.
- **Install confirmation** (§6.13): a reinstall of a package without a launcher
  entry can't be confirmed (accepted with a warning). If Android suspends before
  a new non-launcher package is listed, the install is reported as unconfirmed.
  After an install CLI timeout, Android may still be reading `base.apk` when the
  next queued install overwrites it.
- **Google developer verification** may block apps from unverified developers
  on GApps images from January 2027 (a 24-hour wait to opt out). `InstallApk`
  would then report `Failed`, and ADB installs are reportedly exempt (§6.13).
  It was not active here on 2026-11-26.
- One `LaunchApp` from frozen showed no window: the first Settings launch of
  the first session. Android recorded the launch, then logged a second user
  unlock 10 s later. Not reproduced (§7). It may be related to the state an
  outside unfreeze leaves Android in (§6.5). A lead, not checked: until the
  user is unlocked, Android's home is Settings' `FallbackHome`, which the
  hwcomposer blacklists like the launcher (§6.15).
- `ip_address` comes from the dnsmasq lease file and may be stale after the
  container stops.
- The user unit hardcodes `ExecStart=%h/.cargo/bin/zx-playerd` (matches
  `install.fish`). The frontend's desktop entry gets the binary's full path
  from `CMAKE_INSTALL_PREFIX` as configured, so `cmake --install --prefix`
  somewhere else leaves it pointing at the old place.
- **Back** on an app's first screen does nothing on this Android 13
  image (adb's `input keyevent 4` neither), so the rail's Back can't leave
  an app; the tab's close button can. Android home closes every app tab,
  as any return to the launcher does (§6.15).
- `tst_e2e` stops Android 0.2 s after its launch-while-off step, so it
  doesn't see whether that app's window shows. (The earlier launch in the
  same run leaves Calculator on top in Android, under both uninstall
  dialogs.)
- Not implemented: `Freeze`/`Unfreeze`/`GetProp`/`SetProp` (return
  `NotSupported`), `InstallApkFd`, libgbinder transport and the Redroid
  backend.

## Open questions

- **Upstream fix:** android_vendor_waydroid#64 includes the one-flag fix.
  Fixed images would make silent removals possible again (the frontend would
  then confirm itself). A pull request with it (both patch files) might land
  sooner, but it would be a contribution from the maintainer's account, so
  it's their call.

## Seen on a real Android, 2026-12-05 (waydroid-nvidia in venus mode)

What the three items built that day did once Android could start again,
through the installed daemon and `zxctl`, the window headless:

- **Density at run time (2.4):** `zxctl adb density 320` and back to
  `0`: Android drew larger at once (Calculator, in a screenshot) and
  read back 320 over the 180 it booted with; `50` is `InvalidArgument`.
  In the window, Settings' row says "It changes at once while Android
  runs", and picking 240 dpi there set it (read back with `zxctl adb
  density`), and "Android's own" reset it.
- **Bundles (2.11):** an XAPK made of 3DMark's own five APKs (the base
  and four splits, pulled from this Android) and a 20-byte OBB:
  `zxctl install` put all five in with `install-multiple` and the OBB
  under `/sdcard/Android/obb/<package>/`. No split was left out: the
  app has one ABI split only, so the narrowing by ABI is still unseen.
- **The background mode (2.8), the daemon's side:** the mute failed
  first, this image has no `media` command; with `cmd media_session
  volume` (fixed that day) `zxctl background muted` took the volume
  from 4 to 0 and ^C gave 4 back, with `volume=4` in the state file
  meanwhile; `frozen` froze the container (`state frozen`,
  `frozen=1`) and ^C thawed it; `zxctl launch` into a frozen Android
  woke it, ended the level and launched.
- **The background mode in the window:** with the setting on and the
  waits shortened to 5 s and 12 s in a scratch settings file, an app
  open and another window given the focus: muted after 5 s, frozen
  after 12 s (`volume=4`, `frozen=1` in the state file), and a click
  back in the window woke Android and gave the volume back within a
  second; the click after it reached the app.
- **The device profile (2.6):** `zxctl tuning set --device
  rog-phone-7` (one password dialog, Android stopped), and at its next
  start Android said brand `asus`, maker `asus`, model
  `ASUS_AI2205_C`, with `ro.product.device`, `ro.product.name` and the
  fingerprint's own parts left as the image's. `--device none` (one
  more dialog) and a start: `waydroid` / `Waydroid` / `WayDroid x86_64
  Device` again. Whether a game offers more for it is unseen.
- **Not seen:** the background mode's waits at their real lengths, a
  game's sound, a game after a thaw, the device profile picked in
  Settings with Apply, and all of it on the visible desktop.
- **Found on the way:** the window that Android draws into was ended
  with a signal while Android ran, and the next app launched from a
  new window took Android's display service down for good
  (surfaceflinger aborts on a dead hwcomposer, `DEAD_OBJECT`, and
  never comes back; apps die with `DeadSystemException`). The daemon
  still said `running` and `ready`. Only stopping Android and starting
  it again mends it. Open: whether the daemon can tell, and whether a
  window that finds Android "running outside this window" should
  launch anything.
