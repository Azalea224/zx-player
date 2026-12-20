# zx-player frontend design (v1)

Status: **proposed (2026-11-30)**, not yet approved as a whole. Its open
questions were answered on 2026-11-30 (Resolved questions, at the end). On
review, on 2026-12-01, the maintainer asked for Android inside the window,
with button mapping, and with taps and drags: proposed as F7 and F8
(below), which would replace "What it is". It builds on the D-Bus API in
[`api.md`](api.md), the only thing the frontend talks to.

## What it is

A desktop app, `zx-player`, that manages Android apps through `zx-playerd`.
It shows the installed apps as a grid of icons, launches them, installs
APKs, uninstalls apps, and starts or stops Android. It is **not an emulator
screen**: every Android app opens in a native window of its own (Wayland app
id `waydroid.<package>`, integration doc §7), placed by the compositor like
any other window. The frontend never shows Android's screen.

It talks **only** to `io.github.Azalea224.ZxPlayer` on the session bus, never
to Waydroid (CLAUDE.md). The one Waydroid-side thing it touches is an app's
icon file, whose path `ListApps` returns.

## Stack

| | |
|---|---|
| Toolkit | Qt 6.8 or later, the LTS (6.12 on the development machine): Qt Quick, Qt Quick Controls, QtDBus, Qt Widgets for the desktop's widget style, and Qt Wayland Compositor for Android's display (F7, compositor.md) |
| Look | A style of our own since 2026-12-03, `ZxPlayer.Style` (`frontend/style/`, see "The look"): Catppuccin Mocha's colors as tonal layers, one filled accent, rounded cards and pills, in Rubik where it is installed and the system's font otherwise. `QT_QUICK_CONTROLS_STYLE` still picks another style (`org.kde.desktop` draws the controls with the desktop's widget style, which is why the app is a `QApplication`), but the window's own surfaces keep the theme's colors. The icon theme comes from the platform theme; without one that has the window's symbolic icons, it takes the first of Adwaita, Papirus and breeze installed with them (`src/desktopstyle.h`), and where none is installed its own, fourteen line icons inside the binary (`frontend/data/icons`, Qt's fallback theme, since 2026-12-03). Every icon is an SVG, so Qt SVG's plugins are needed at run time (`qt6-svg`) |
| Languages | C++20 for everything that talks to the daemon or holds state, QML for the views |
| Build | CMake (`qt_standard_project_setup`, `qt_add_qml_module`) with Ninja |
| Tests | Qt Test and Qt Quick Test, run by CTest under `dbus-run-session` |
| Binary | `zx-player`. Wayland app id and desktop file: `io.github.Azalea224.ZxPlayer` |

## Architecture

```
zx-player
 ┌───────────────────────────────────────────────────┐
 │ QML views: Main · StatusHeader · Notice · AppGrid │
 │            AppTile · ChangesPanel · Banner        │
 │        ▲ properties, signals, invokable methods   │
 │ C++:  DaemonClient   (QML singleton)              │
 │       AppListModel   (QAbstractListModel)         │
 │       ChangeQueue    (installs and removals)      │
 │        ▲ QtDBus, asynchronous calls only          │
 └────────┼──────────────────────────────────────────┘
          │ session bus
     zx-playerd ──► Waydroid
```

The views only present. Everything that can be tested without a screen is
C++, tested against a mock daemon.

### DaemonClient

One instance, a singleton in QML.

* **Calls.** Hand-written `QDBusMessage` calls through one helper, each with
  its own timeout (table below), always asynchronous: the GUI thread never
  waits for the daemon. Not a `qdbusxml2cpp` proxy: its property getters
  block, and it has one timeout for all methods, while ours range from
  seconds to a quarter of an hour. libdbus's default of 25 s would cut off
  `ListApps`, `LaunchApp`, `InstallApk` and `RemoveApp`.
* **Properties.** `GetAll` once the daemon is there, then
  `org.freedesktop.DBus.Properties.PropertiesChanged` keeps `state`,
  `ready`, `capabilities`, `lastError`, `backend` and `gpu` current. QtDBus
  doesn't do that by itself. An invalidated property is fetched again with
  `Get`.
* **The daemon coming and going.** A `QDBusServiceWatcher` follows the bus
  name. When the daemon appears (first start, restart, `./install.fish`),
  the client fetches everything again and the app list refreshes. While it
  is gone, the UI says so. The first call D-Bus-activates the daemon (its
  activation file comes with `install.fish`), so the frontend never starts
  it itself. If activation fails, the daemon isn't installed.
* **A daemon of another version.** A package update replaces both
  binaries, but nothing restarts a user service from pacman, so the new
  window can meet the old daemon still running (reported on 0.3.0: the
  Themes tab there, Settings saying 0.2.0, and the daemon's new features
  missing). The client compares the daemon's `Version` with its own
  (`versionState`: `older`, also for a daemon without the property,
  `newer`, or empty), and the window shows a banner. For `older` it
  offers "Restart the service": systemd's `TryRestartUnit` of
  `zx-playerd.service` on the session bus, which leaves a daemon
  started by hand alone and Android's session, a unit of its own,
  running. If the daemon is still the old one 8 s later, or systemd
  can't be asked, a banner says to log out and in or to restart it by
  hand. For `newer` (the window stayed open through an update) it says
  to open the window again. Settings shows the window's own version,
  and the daemon's beside it where they differ.
* **Errors.** A failed call gives the error's short name (after
  `io.github.Azalea224.ZxPlayer.Error.`) and its message, which is already
  human-readable. Bus errors become `NoService`, "the zx-player service
  isn't available" (no such name, activation failed), or `NoReply`, "the
  zx-player service didn't answer" (no reply, the bus's own timeout, a lost
  connection). Anything else is `Failed`.

| Method | Timeout | Why (the daemon's own limits) |
|---|---|---|
| `GetAll`, `GetStatus` | 30 s | `GetStatus` probes Waydroid again |
| `Start` | 2 min | returns at `running`, gives up after 90 s |
| `Stop` | 2 min | up to 30 s to ask, 30 s to wait, 15 s more as a last resort |
| `ListApps` | 2 min | waits up to 60 s for Ready, then a 15 s CLI call |
| `LaunchApp` | 2 min | the same wait, then up to 35 s of CLI calls |
| `InstallApk` | 90 min | an APK: about 5 min at most, plus the daemon's queue. An app in several APKs: its unpacking, 10 min over adb, and 20 min for each of its data files |
| `RemoveApp` | 15 min | about 7.5 min at most (5 for the answer), plus the queue |
| `SetBackground` | 90 s | an unfreeze (10 s), the adb channel (15 s), two calls of 20 s |

### AppListModel

A `QAbstractListModel` of the apps, with roles `packageName`, `name`,
`iconUrl` (a `file://` URL, or empty), `launchable`, `categories` and `busy`
(`""`, `starting` while the app waits for Android, or `opening`; removals
show in the change queue). In QML, `package` would be a reserved word and
`icon` is taken on buttons. Sorted by name
with `QCollator`. A filter (`showAll`) shows launcher apps only
(`launchable`), or every package.

* **Where from:** with `cached-list` in `Capabilities`, the launcher apps
  come from `ListCachedApps` in every state with apps (off, starting,
  booting, frozen, running), and never wake Android ("F6"). Every package
  ("All packages") comes from `ListApps`, which needs Android up and wakes
  a frozen one for a moment. With an older daemon, everything comes from
  `ListApps` once Android can answer.
* **When it refreshes:** when the way to list changes (the daemon appears,
  the switch, `Ready` for `ListApps`), on `AppsChanged`, and on demand. A
  refresh asked for while one runs runs once more afterwards, never once
  per signal (`AppsChanged` can come twice for one change, api.md).
* **How:** the new list is compared with the old one by package name, and
  rows are inserted, removed or changed, never reset. The grid keeps its
  scroll position and focus.
* **Never needlessly:** `running ↔ frozen` changes don't refresh the list:
  `ListApps` on a frozen container thaws Android (api.md), and the launcher
  entries don't change with Android's state. With an older daemon, opening
  the window while Android is frozen still lists once, which thaws it
  briefly.
* **Icons:** an update can change an icon while its path stays, and `Image`
  caches by URL. So the URL carries the file's modification time as a query
  (`?v=`), which changes when the file does.
* While nothing can list (an older daemon, or "All packages", with
  Android not up), the last list stays. `ListApps` would only answer
  `NotRunning`. The switch can only be turned on while Android is up.
* **Failures:** a failed listing leaves the list as it was, and its
  reason is `listError`. Before the first list, the main area says
  "Couldn't list your apps" with the reason and a Try again button; after
  it, a banner says it. `NotRunning` (Android went down meanwhile) isn't a
  failure.

### ChangeQueue

Installs and removals, one at a time, in the order asked. The daemon queues
them too (api.md), but then a call's time in the daemon's queue would eat
into its timeout, and the UI couldn't tell waiting from running. Each entry
has a kind, a target (an APK path or a package), a label, and a status:
`waiting`, `running`, then `done`, `cancelled` (a Cancel in Android's
uninstall dialog, an answer rather than a failure) or `failed` with a
message, the daemon's. It says what happened, which the error's name alone
doesn't: one `Timeout` means that Android may still finish the change,
another that Android wasn't ready and the change never began.
It is a model too: its rows are the changes panel at the bottom of the
window, where done and cancelled changes close by themselves after 5 s and
failures stay until dismissed.

## Views

One window: a header across the top, the app grid below, banners between
them.

### States

| `State` | `Ready` | Header | Main area | Button |
|---|---|---|---|---|
| (no daemon) | | "zx-player service not available" | how to start it (`systemctl --user start zx-playerd`; it is installed with the window by every way of installing, so the notice names no installer, since 2026-12-03) | |
| `unavailable` | | "Waydroid is not installed" | notice | |
| `uninitialized` | | "Waydroid is not set up" | notice: `sudo waydroid init` | |
| `stopped` | | "Android is off" | the apps from their launcher entries (with an older daemon the last list), or a prompt to start. A click starts Android and opens the app | Start |
| `starting` | | "Starting Android…" | the apps: a click opens the app once Android is ready | (busy) |
| `running` | false | "Android is booting…" | the same | Stop |
| `running` | true | "Android is running" | grid | Stop |
| `frozen` | either | "Android is idle" | grid (launching wakes it) | Stop |
| `stopping` | | "Stopping Android…" | dimmed | (busy) |

`frozen` is the normal idle state and never shows as off (api.md).
`LastError`, when set, shows as a banner. `Start` returns at `running`, so
the header then says "booting" until `Ready`.

### App grid

* A `GridView` of tiles, each the app's icon and name. The keyboard works
  like the mouse.
* Click or Enter: `LaunchApp`. The tile shows a spinner until the call
  returns. The app's window appears shortly after, from Waydroid.
* A tile's menu (right click, its "⋮" button on hover, or the Menu key) has
  Uninstall, when Android is up and `remove` is in `Capabilities`.
* An app just installed is scrolled to and shown for a moment once the list
  has it.
* While Android is off, a click starts it, and the app opens once Android
  is ready (the tile's `busy` is `starting` until then, at most 3 min).
  While Android is starting or booting, the click just waits. Clicks on
  other tiles meanwhile wait too, and open in the order clicked. A failed
  `Start` ends the waits (its banner says why), and so does a Stop. While
  Android is stopping, a click does nothing.

### Install

* An "Install app…" button opens a `FileDialog` for `*.apk`, `*.xapk`,
  `*.apks` and `*.apkm` files, or such files are dropped on the window.
  Several at once are queued. The last three are one app in several APKs
  (since 0.4.2), and go through `InstallApk` like an
  APK: the daemon tells them apart by content and installs them over
  adb (api.md). Which names the window takes is `ChangeQueue`'s
  `installable(url)`, and the dialog's filter its
  `installablePatterns()`; a drop with other files installs only those.
  Where the daemon can't install one (no adb, an archive that isn't one
  app), its row says so in the daemon's words, as for any failed
  install.
* Each install is a row while it waits or runs, then a short result: the
  new app's tile is highlighted (the call returns its package name), or the
  daemon's message. After a `Timeout` it may say that Android may still
  finish, and `AppsChanged` then shows the app if it does.
* Hidden without `install` in `Capabilities`.
* The files with several APKs are **checked** with `tst_changequeue`
  (the names taken, the same call, the daemon's reason shown),
  `tests/qml/tst_installable.qml` (the drop's test and the dialog's
  filter as QML calls them) and qmllint. **Not seen:** the dialog and a
  drop in the window itself, and any such install into Android.
* A store is installed the same way, from its project instead of a file
  ("Stores").

### Uninstall

* No confirmation of our own: Android's dialog asks (api.md).
* While the call runs, its row says to answer Android's dialog: in the open
  Android app's window if there is one, otherwise in a new App info window.
  The frontend can't tell which, so it names both.
* Ok: "Uninstalled", and the tile goes with the next refresh. `Cancelled`:
  "Kept". Anything else: the daemon's message, e.g. for a `Timeout` that
  nobody answered and the dialog is still open.

### Other notices

* GPU: with a `Gpu` of `software` or `mixed` (api.md), the header says
  "Software rendering" or "Vulkan on the CPU", and its tooltip that apps
  render on the CPU and may be slow. A word in the header rather than a
  banner, which would come back with every boot on a machine without a
  GPU that Waydroid supports. A daemon older than `Gpu` shows nothing.
* Errors from calls are banners that close themselves, except the ones that
  need the user (the daemon gone, Waydroid not set up).

## Life cycle

* Closing the window quits the frontend only. The daemon and Android keep
  running, and the next start shows them as they are.
* Opening the window doesn't start Android. A setting for it may come
  later.
* One instance only (a second launch raises the first): built on
  2026-12-03, see "Foundations after 0.2.0".

## Layout

```
frontend/
  CMakeLists.txt
  src/      main.cpp, desktopstyle.*, androiddisplay.* (F7), api.h, daemonclient.*,
            dbusvalue.*, applistmodel.*, changequeue.*, androidwindows.* (F7)
  style/    the ZxPlayer.Style module: Theme.qml (colors, corners, sizes) and
            one file per Qt Quick control the window uses
  qml/      Main.qml, StatusHeader.qml, Notice.qml, Banner.qml, AppGrid.qml,
            AppTile.qml, ChangesPanel.qml, and for F7 AndroidCompositor.qml,
            AndroidView.qml, AppTabs.qml
  data/     io.github.Azalea224.ZxPlayer.desktop.in (the desktop entry, which CMake
            gives the binary's full path) and .svg (the app icon)
  tests/    tst_daemonclient.cpp, tst_applistmodel.cpp, tst_changequeue.cpp,
            tst_desktopstyle.cpp, tst_androidwindows.cpp, mockdaemon.*, session.conf,
            fakedaemon.cpp (zx-fake-daemon),
            tst_qml.cpp with qml/, tst_e2e.cpp with e2e/
```

## Build, test, run (fish)

```fish
cd frontend
cmake -B build -G Ninja; and cmake --build build; and ctest --test-dir build --output-on-failure
cmake --build build --target all_qmllint      # prints nothing when clean
clang-format --dry-run -Werror src/*.{h,cpp} tests/*.{h,cpp}
for f in qml/*.qml tests/qml/*.qml; qmlformat $f | diff -q $f - >/dev/null; or echo "not formatted: $f"; end

./build/zx-player
QT_QPA_PLATFORM=offscreen ./build/zx-player   # no window, e.g. for a smoke test
# A screenshot without a window on the screen: a headless cage compositor.
env WLR_BACKENDS=headless WLR_RENDERER=pixman cage -- sh -c 'QT_QUICK_BACKEND=software ./build/zx-player & sleep 4; grim shot.png; kill $!'
# Headless tests: a headless sway nothing on the desktop sees, with
# screenshots and real clicks ("Headless tests" below).
tests/tools/headless.fish start
tests/tools/headless.fish run env QT_QUICK_BACKEND=software ./build/zx-player
tests/tools/headless.fish shot shot.png; tests/tools/headless.fish click 1213 24   # the gear
tests/tools/headless.fish stop
# The same without a daemon: on the tests' private bus.
dbus-run-session --config-file=tests/session.conf -- ./build/zx-player
# Without Waydroid: a stand-in daemon on that bus, with Android running and
# one app per PNG in the directory given.
dbus-run-session --config-file=tests/session.conf -- sh -c './build/tests/zx-fake-daemon ~/.local/share/waydroid/data/icons & sleep 1; ./build/zx-player'
# End to end on hardware, against the real daemon (see Tests). It boots
# Android, opens Calculator, and uninstalls and reinstalls F-Droid: answer
# its two uninstall dialogs, Cancel then OK.
env ZX_E2E=1 ZX_E2E_APK=/path/to/F-Droid.apk QT_QPA_PLATFORM=offscreen ./build/tests/tst_e2e
```

Verify each commit from a clean export (`git archive`) with a build
directory of its own, as for the daemon (CLAUDE.md). `-DZX_QML_CACHEGEN=OFF`
builds without compiling the QML ahead of time, as the packages do
(docs/packaging.md): the binary then uses no private Qt API.

`./install.fish` at the repository root installs the frontend with the
daemon: a release build without the tests, in a temporary directory, then
`zx-player` into `~/.local/bin` and its desktop entry and icon into
`$XDG_DATA_HOME`. `--uninstall` removes them again, and the install stops
if CMake installs a file that the uninstall wouldn't remove.

Format with `clang-format -i` and `qmlformat -i`. Three quirks of
`qmlformat` (Qt 6.12): it moves comments out of JS arrays, an object literal
returned from an `if` without braces takes it two passes to settle, in an
odd indentation, and `pragma ComponentBehavior: Bound` makes it fail
without a word. Avoid all three: e.g. a table of objects looked up by key
(`Main.qml`), and a delegate that reaches its view through the attached
`GridView.view` instead of an outer id (`AppGrid.qml`).


## Headless tests

**How the window is tried on this machine without the maintainer's
desktop** (asked for by the maintainer, 2026-12-05): in a headless sway,
never in a window on the desktop. `tests/tools/headless.fish` does all
of it; its head lists the commands.

* **What it is:** sway with wlroots' headless backend and the pixman
  renderer, one 1280 x 720 output, run as the user unit `zx-test-sway`
  (started from a shell, sway was killed within two seconds here, cause
  unknown). The window draws in software (`QT_QUICK_BACKEND=software`);
  Android in it still draws with the machine's GPU and shows.
* **Clicks:** sway's `seat cursor` commands reach nobody, since a
  headless seat has no pointer. `tests/tools/vpc.c` is a small client of
  wlroots' virtual pointer protocol (`virtual-pointer.xml` names its
  requests) that moves, clicks and turns the wheel; the script builds it
  into `$XDG_RUNTIME_DIR/zx-headless`. Coordinates are the output's
  pixels, read off a screenshot (`shot`, which is `grim` on sway's own
  display). `wtype` types keys the same way, with `WAYLAND_DISPLAY`
  from `headless.fish env`. Never `ydotool`: it works below every
  compositor and would move the desktop's own pointer.
* **Against the real daemon:** `run` the installed or built window,
  with `--launch <package>` to start Android in it. One zx-player a
  bus: with a window already open on the desktop, a second start hands
  over to it, so check first (`pgrep -x zx-player`) and don't test over
  the maintainer's own window. Closing the window stops Android.
* **Against the stand-in daemon** (no Android, e.g. Home's offer for an
  image without the Play Store): `run env XDG_CONFIG_HOME=<scratch>
  dbus-run-session --config-file=tests/session.conf -- sh -c
  'build/tests/zx-fake-daemon & sleep 1; exec build/zx-player'`. The
  private bus keeps it apart from the real daemon and from an open
  window, and the scratch config keeps the maintainer's settings out.
* **What it can't show:** anything a desktop decides (the floating
  window's fit, fullscreen, tiling), a monitor's refresh rate, the
  desktop's Qt theme, and a password dialog, which appears on the
  maintainer's screen, not in sway.
* `cage` (the screenshot recipe above) still does for a look without
  clicks.

## Tests

* **C++ against a mock daemon.** `MockDaemon` serves `Manager1`
  (properties, `PropertiesChanged`, `AppsChanged`, scripted replies, errors
  and delays) on its own connection to a private session bus. CTest runs
  each test under `dbus-run-session`, so tests never touch the real session
  bus. `DaemonClient`, `AppListModel` and `ChangeQueue` are tested through
  it, the way the daemon's app operations are tested through `Fake`. The
  bus has no service directories (`tests/session.conf`), so nothing on it
  can D-Bus-activate the real daemon, and the tests refuse to run on a bus
  where the daemon's name is taken or activatable.
* **The style** the window takes and its fonts (Stack, Look) with Qt Test
  (`tst_desktopstyle`).
* **Android's images** (F9): `ImagesModel` against `MockDaemon`
  (`tst_imagesmodel`), and the Settings page fed by plain values
  (`tst_imagessettings`). Android's network the same way:
  `NetworkModel` (`tst_networkmodel`) and its section
  (`tst_networksettings`).
* **Android's windows** as the tabs' model (F7), with stand-in toplevels
  (`tst_androidwindows`), and Android's screen, file names and
  screenshots (`tst_androiddisplay`).
* **The clipboard** against a Wayland client that plays Android's
  hwcomposer (`tst_clipboard`).
* **Button mapping** (F8): the profiles and their files (`tst_controls`),
  and the touches from keys on a fake clock: fingers, the D-pad, swipes,
  repeats, the limit of ten (`tst_touchmapper`). The editor is a QML test
  (`tst_controlsoverlay`), with the core's types linked in.
* **QML** with Qt Quick Test, the views fed by plain inputs, in the
  window's own style and, where `org.kde.desktop` is installed, again in that one
  (`tst_qml_desktop_style`).
* **The desktop entry and the icon** with `desktop-file-validate` and
  `xmllint`, where they are installed (`desktop_file` and `icon_file` in
  ctest).
* **End to end, on hardware:** `tst_e2e` creates the real window offscreen,
  in the style the app gives it, and drives it with simulated clicks
  against the real daemon on the session bus: Start, the GPU warning once
  the daemon knows the GPU, launching
  Calculator, uninstalling an app twice through Android's dialog (Cancel,
  then OK), installing it again from its APK, Stop, then opening Calculator
  with Android off, which starts it (F6), and Stop again. It needs a daemon
  with LaunchApp, InstallApk, RemoveApp, the `Gpu` property and
  `ListCachedApps`, someone
  or adb to answer the two dialogs, and runs only by hand, with `ZX_E2E=1`
  and `ZX_E2E_APK` (`ZX_E2E_PACKAGE` if the app isn't F-Droid). Not part of
  ctest.
* **By hand** against the real daemon, as for the daemon (STATUS.md).

## Milestones

Small commits, each building and passing its tests from a clean export.

1. **F1:** the CMake skeleton, `DaemonClient` with its tests, and a window
   with the header, the notices and Start/Stop. Done (`5161697`,
   `d310d44`).
2. **F2:** `AppListModel` and the grid, with launching. Done (`e052e09`,
   `2d205b3`), with `zx-fake-daemon` (`c7a2bc0`).
3. **F3:** installs: the queue, the file dialog, drag and drop. Done
   (`161aa91`, `bd927a7`).
4. **F4:** uninstalls. Done (`e9244c4`).
5. **F5:** polish: the daemon's `Gpu` property (`6bb15ef`) and the GPU
   warning (`163257f`), error texts (`4416b31`, `296ea85`), the app icon
   (`62db00b`), `install.fish` installing the frontend into `~/.local`
   (`eb3c563`), and Qt 6.8 as the minimum (`47eabc7`), after the desktop
   entry and `cmake --install` rules (`276b4b6`). Done, installed and
   checked on hardware (below).
6. **F6:** apps while Android is off. The daemon lists the apps from their
   launcher entries, so listing never thaws Android and works while it is
   off, and a click on a tile starts Android, then launches the app
   ("F6: apps while Android is off", below). Done (`d78ba04`, `5e3c709`,
   `e6e4d93`, `2b34c3a`), installed and checked on hardware (below).

Checked against the installed daemon on 2026-11-30, the frontend headless in
`cage` while `zxctl` started and stopped Android: "booting" with a spinner,
then the 15 launcher apps with their names and icons, then "Android is off"
over the same list, dimmed.

On 2026-11-30 `tst_e2e` passed on hardware against the dev daemon, 8 of 8
in 31 s: the window's Start booted Android, the Calculator tile launched
it, Uninstall from F-Droid's tile menu was answered Cancel ("cancelled",
the dialog inside Calculator's window) and then OK (the tile gone), F-Droid
came back from its APK and was shown, and Stop. Not covered on hardware:
the file dialog and drag and drop, which feed the same queue.

After F5, on 2026-11-30, `./install.fish` installed the daemon and the
frontend for real, and `tst_e2e` passed against the installed daemon, 9 of
9 in 34 s: `Gpu` was `software` 0.2 s after Ready (`zxctl watch`), the
header's warning showed, and `Gpu` went back to `""` on Stop. The installed
`zx-player`, headless in `cage` while Android ran, showed "Android is
running", "Software rendering" and the 15 launcher apps.

After F6, on 2026-11-30, `./install.fish` again, from `8af0dfc`. The
installed `zx-player`, opened headless while Android was off, showed the
15 apps from their launcher entries and started no session. `tst_e2e`
passed against the installed daemon, 11 of 11 in 47 s: after Stop, a
click on Calculator started Android, it was ready 9.3 s later, and the
daemon asked Android to launch Calculator 9 ms after Ready. The test
stopped Android 0.2 s later, so whether that window showed wasn't seen.

On review, on 2026-12-01, the window looked like Qt's default rather than
the desktop. The `qtengine` platform theme gives Qt apps the Darkly widget
style and Caelestia's colors, but a Qt Quick app gets only the colors, and
Fusion when nothing picks a Qt Quick style (qtengine would, with
`theme.quickStyle` in its config). So the window now takes the desktop's
style (Stack, Look): here `org.kde.desktop`, in which Darkly draws the
controls. Checked headless, in `cage` and offscreen: the window, the tile
menu, the GPU tooltip, a banner and the changes panel in that style, and
`QT_QUICK_CONTROLS_STYLE` and qtengine's `quickStyle` still deciding when
set. (Replaced on 2026-12-03 by a style of the window's own, see "The
look".)

After the cleanup of F7's window, on 2026-12-01, `./install.fish` from
`2f963f6`. The screen was locked, so the checks ran headless and
offscreen: the installed window, in `cage`, showed the tidied Home, and
`tst_e2e` passed against the installed daemon, 11 of 11 in 41 s, F7's
checks included (the window's display, Calculator's tab). The checks
around it found that a test's taps reached Android late, fixed in
`ed0a344` ("The window after the review", below), installed the next
day: `tst_e2e` passed again, 11 of 11 in 41 s. Then the installed window
ran on the desktop, on a workspace of its own, driven with ydotool and
Hyprland's dispatchers (integration doc §7).

## F6: apps while Android is off

Status: **approved (2026-11-30)** as proposed: a new method rather than a
change to `ListApps`, the daemon's `XDG_DATA_HOME` while there is no
session, and the entries as the grid's source in every state. Built on
2026-11-30 (Milestones), and checked with unit tests and with the dev
daemon on a private bus while Android was off: `zxctl apps --cached` and
the window, headless, listed the 15 launcher apps. On hardware after
`./install.fish` (Milestones): the installed window, opened while
Android was off, showed the apps at once and started nothing, and
`tst_e2e` opened Calculator with Android off.

Before F6 the grid stayed empty until Android had booted with the window
open, listing a frozen Android thawed it, and a tile did nothing while
Android was off. With F6 the window shows the launcher apps at once, in
every state, without waking Android, and a click on a tile starts Android
first when it is off (decided 2026-11-30, Resolved questions).

### The daemon: `ListCachedApps`

* **The method:** `ListCachedApps() → aa{sv}`, an API addition: the
  launcher apps as Waydroid last recorded them in its launcher entries
  (integration doc §5, §6.11), with the keys of `ListApps`: `package`,
  `name`, `categories` (`android.intent.category.LAUNCHER`, the one an
  entry implies), `launchable` (true) and `icon`. It never calls Waydroid,
  so it never wakes Android, and it answers in every state, also while
  Android is off: the entries outlive the session. `ListApps` stays as it
  is, the authority on every package. A new capability, `cached-list`,
  says that the method is there.
* **Whose entries:** while a session exists, those under its
  `xdg_data_home` (the `GetSession` dict, as for everything else). With no
  session, those under the daemon's own `XDG_DATA_HOME` (by default
  `~/.local/share`): the session the daemon would start gets that one, so
  these are the apps of the Android that a click would start. It is the
  one path taken from the daemon's environment, for the one state without
  a `GetSession` dict.
* **Reading:** every `waydroid.<package>.desktop` whose package is a valid
  name (so not GLib's temporary `….desktop.XXXXXX`), with `Name` from
  `[Desktop Entry]`, and the icon as for `ListApps`:
  `<waydroid_data>/icons/<package>.png` if it exists, `waydroid_data` from
  the dict or, with no session, `<xdg_data_home>/waydroid/data`. Entries
  with `NoDisplay=true` count: the window shows the stock apps. No
  directory, no apps. Off the async runtime.
* **Changes:** while a session exists, `AppsChanged` follows the entries
  already (integration doc §6.14). With no session, nothing writes them.
* `zxctl apps --cached` calls it.

### The frontend

* **The list:** with `cached-list`, the grid shows `ListCachedApps` in
  every state that has a list (off, starting, booting, frozen, running),
  so the apps are there as soon as the window opens, and opening it never
  wakes a frozen Android. It refreshes when the daemon appears and on
  `AppsChanged`, as now. "All packages" lists with `ListApps`, which needs
  Android: it wakes a frozen Android for a moment, as today, and is off
  while Android is. With an older daemon, without `cached-list`,
  everything stays as it is.
* **A click while Android is off:** `Start`, then, once `Ready`,
  `LaunchApp`. The tile's spinner runs from the click until `LaunchApp`
  returns, and the header shows the boot as usual. The wait for `Ready` is
  the frontend's own, up to 3 min: the first boot after `waydroid init`
  takes about a minute, and `LaunchApp` waits only 60 s. Clicks on other
  tiles meanwhile wait too, and launch in the order clicked. A failed
  `Start` ends every wait, and the banner says why. While Android is
  starting or booting, a click waits the same way, without a `Start`.
* **While Android is off,** the tiles look as when it is up, since they
  work. Uninstalling and installing still need Android up: the tile menu
  and the Install button stay off.
* Opening the window still doesn't start Android (decided).

### Checks

* Daemon: unit tests of reading the entries on temp dirs (names,
  `NoDisplay`, temporary files, a missing directory, icons), and of which
  directory is read with and without a session.
* Frontend: `AppListModel` against the mock daemon (which method in which
  state, the switch, an older daemon), the click while off (`Start`,
  `Ready`, `LaunchApp`, queued clicks, a failed `Start`), and a `tst_e2e`
  step after Stop: the grid still lists the apps, and a click on
  Calculator starts Android and opens it.

## F7 and F8: Android in the window

Status: F7 **built (2026-12-01)** and F8 **built (2026-12-02)**, as
answered (Questions, below). From the review: the maintainer wants Android inside zx-player's
window, with button mapping, and with taps and drags. That replaces "What
it is" above: the window becomes Android's screen, and apps no longer open
in windows of their own on the desktop. The facts it builds on are in the
integration doc, §6.16, and compositor.md.

### What it looks like

* Tabs across the window: **Home**, the app grid as now, then one tab per
  open Android app, with its icon and name. Opening an app from Home opens
  its tab, or goes to it. Closing a tab closes the app in Android.
  Android's own launcher never shows: when an app goes back to it, the
  app's tab closes, and Home shows.
* An app's tab is Android's screen, scaled to fit, with its aspect ratio
  kept.
* The header, the banners and the changes panel stay. Uninstall's dialog
  shows in the app's tab, or in a tab of its own for App info.

### How: the window is Android's display

* The window runs a Wayland compositor of its own (Qt Wayland Compositor)
  on a socket in `XDG_RUNTIME_DIR`, and Android's session starts on it. So
  Android's hwcomposer is a client of the window, and Android's windows
  are items in the window's scene.
* Android's display dies with that compositor (§6.16), so Android runs
  while the window is open. Closing the window stops Android, after asking
  while apps are open. Keeping Android running with the window closed is
  left for later: the window's process would have to stay.
* Android started elsewhere (`zxctl start`, `waydroid session start`)
  draws on the desktop as now. The window says so and offers to restart it
  inside.
* Android's screen size is fixed for a boot (§6.16). The compositor asks
  for 1280×720 at the start, light enough for software rendering, and the
  tab scales it.

### The daemon

* `StartOn(s display) → ()`: `Start`, with the session on the Wayland
  socket `display`, a name in the user's `XDG_RUNTIME_DIR` that must exist
  and be the user's (Waydroid requires both), instead of the daemon's own
  `WAYLAND_DISPLAY`. A session already on it is adopted. One on another
  display gives `Busy`, saying where. Capability `display`.
* The session belongs to its caller: when the caller's D-Bus connection
  goes, because the window closed or crashed, the daemon stops the session,
  which has lost its display anyway.
* A `Display` property, the session's socket, tells a window whether the
  session is its own (`GetStatus` already has `wayland_display`).

### Input

* **Taps and drags.** In an app's tab, the mouse is a finger: pressing,
  moving and releasing it is a touch going down, moving and up. So taps,
  long presses, drags and swipes work as on a phone. The wheel stays a
  wheel, so lists scroll, and Ctrl and the wheel pinch with two fingers.
  A switch per app gives the mouse back as a mouse, for apps made for one.
* **The keyboard** goes to Android as the desktop's scan codes, except
  mapped keys and zx-player's own shortcuts. (Qt's table from Qt keys to
  scan codes loses the digits: compositor.md, F7a results.)
* **Button mapping** (F8). Per app, controls on Android's screen, each
  turning keys into touches:
  * **Tap:** a finger on a point while the key is held.
  * **D-pad:** four keys, e.g. WASD, move a finger out from a center,
    diagonals included.
  * **Swipe:** a key drags a finger along a path.
  * **Repeat:** taps while the key is held.

  An editor over the app's tab places them: add one, drag it into place,
  press its keys. While playing they show faintly, or not at all (a
  toggle). They are saved per package, in
  `$XDG_CONFIG_HOME/zx-player/controls/<package>.json`, as fractions of the
  screen, so they fit any size. Touches from controls and the mouse
  together stay within Android's 10.
* **Later:** mouse look, which needs pointer lock from the desktop, and Qt
  offers none to a client; gamepads; the desktop's keyboard layout (the
  compositor sends a keymap of its own, US by default).

### What it costs

* **License.** Qt Wayland Compositor is GPL-3.0 or commercial (Qt's
  documentation), so the frontend as built is under GPL-3.0's terms.
  zx-player itself is GPL-3.0-or-later (chosen on 2026-12-02), which
  fits. The alternatives, a compositor of our own, are in
  [`compositor.md`](compositor.md).
* **A dependency:** `qt6-wayland`, not installed on the development
  machine yet.
* **Limits.** Copy and paste between Android and the desktop needs a
  bridge, later. Portrait apps show narrow on the landscape screen. The
  desktop's own menu entries for Android apps (Waydroid's) still start
  Android on the desktop while zx-player's is off. Two windows would fight
  over Android until one window only (later) is done.

### Milestones

* **F7a, a spike by hand:** a minimal compositor in QML, with a session
  started on it. Android draws, the mouse taps and drags, the first
  configure sets the size, and what happens when the compositor quits.
  Done on 2026-12-01, on Qt Wayland Compositor: it holds up
  (compositor.md, F7a results).
* **F7:** Android in the window: the daemon's `StartOn`, with the session
  tied to its caller, the compositor, the tabs, the life cycle, and taps
  and drags. Built on 2026-12-01 (`f9263bb`, `8776ea5`, `ed792f4`,
  `f50e01d`, `45daefa`; "F7: as built", below).
* **F8:** button mapping: the profiles, the editor, the touches. Built on
  2026-12-02 (`5416720`, `12bf6d4`; "F8: as built", below).

### Checks

* Daemon: unit tests of `StartOn` (the socket's rules, adoption, `Busy`)
  and of stopping a session whose caller left, with fakes.
* Frontend: the input mapping, from the mouse and the controls to touch
  points, as plain C++ tested without a screen; the compositor against a
  test client on a private socket that records the touches it gets; QML
  tests of the tabs and the editor.
* On hardware: `tst_e2e` opens an app in its tab and taps it, and, by
  hand, a game with controls.

### F7: as built

* **The daemon:** `StartOn(s display)` and the `Display` property
  (api.md). The session stops when its caller leaves the bus.
* **The window:** `AndroidCompositor.qml` serves `zx-player-<pid>` in
  `XDG_RUNTIME_DIR` (`AndroidDisplay`, which also adds the viewporter, fixes
  the output at 1280×720 and holds the seat). Since 2026-12-03 the
  viewporter is the window's own (`src/viewporter.h`), through Qt's private
  API: Qt's ends a client whose source reaches outside its buffer, which
  waydroid-nvidia's hwcomposer does (integration doc §7, 2026-12-03). `DaemonClient::start()` calls
  `StartOn` there when the daemon has `display`, so Start and a click on a
  tile while Android is off (F6) both start Android in the window. Each
  toplevel is configured at 1280×720 and becomes a row of `AndroidWindows`
  and a tab (`AppTabs.qml`); `AndroidView.qml` shows it scaled to fit and
  makes the touches.
* **The life cycle:** closing the window with Android in it stops Android,
  after a "Stop and close" dialog while apps are open; Android running
  elsewhere gets a banner with "Restart it here".
* **Checked** with unit tests (the daemon's socket rules and the caller's
  departure; `AndroidWindows`; `StartOn` in `DaemonClient`; the banner's
  action) and on hardware, with the real window offscreen, driven by a
  throwaway test through `tst_e2e`'s binary, and the dev daemon in place of
  the installed one: Start went to the window's socket, Android was ready
  in 13 s, Calculator and Settings opened in tabs, taps reached Calculator
  (7 + 8 = 15), the wheel scrolled Settings' list, a click on Calculator's
  tab brought it back to the front, closing the window with two apps open
  asked first, and when the window's process left, the daemon stopped
  Android 0.7 s later. `tst_e2e` checks the window's display and
  Calculator's tab too, not yet run on hardware.
* **Not checked yet:** Android drawing with the GPU ("GPU buffers",
  below).
  Ctrl and the wheel, and "Restart it here", were checked after the
  cleanup (below), and the window on the desktop with keys from a real
  keyboard on 2026-12-02 (integration doc §7).
* **Limits:** in Waydroid's single-window mode, every Android window closes
  when an app goes back to Android's launcher (§6.15), so the app tabs all
  close together; the apps stay in Android's recents and open again from
  Home. A tap whose press and release arrive in the same frame can be lost,
  as Calculator's `=` was in a test; a mouse click always takes longer, and
  tests should press, wait and release.

### GPU buffers

Where Android draws with the GPU (gralloc `gbm` or `cros` on Intel and
AMD, or waydroid-nvidia on Nvidia), its frames come as dmabufs, GPU
buffers shared without a copy, through `zwp_linux_dmabuf_v1`. Qt's
compositor takes them only with its `linux-dmabuf-v1` client buffer
integration, which imports them into the scene graph's OpenGL. Qt's
default, `wayland-egl`, doesn't offer them, and without them the
hwcomposer reads every layer back from the GPU each frame into shared
memory (integration doc §6.16).

* **On since 2026-12-02:** `main.cpp` sets
  `QT_WAYLAND_HARDWARE_INTEGRATION=linux-dmabuf-v1` before the compositor
  starts (`AndroidDisplay::bufferIntegration`) when the window draws with
  OpenGL, Qt Quick's default. Not `QT_WAYLAND_CLIENT_BUFFER_INTEGRATION`:
  the compositor reads it too, but so does the window's own Wayland
  client, which a compositor plugin's name there would leave without
  OpenGL. Nothing is set when either variable is set already, or with
  another backend or API (`QT_QUICK_BACKEND=software`, `QMLSCENE_DEVICE`,
  `--device=`, `QSG_RHI_BACKEND`), where nothing could import them. Qt
  Quick reads the backend only once its scene graph starts, so
  `AndroidDisplay::sceneGraphBackend` reads it the same way first.
* **What clients get:** `zwp_linux_dmabuf_v1` version 4, whose default
  feedback names the window's GPU; a client that binds version 3, as
  Waydroid's hwcomposer does, gets the format and modifier events.
* **Checked** headless, in `cage` with its GLES2 renderer on the RTX 3090
  Ti, since Android here draws on the CPU: a GPU client
  (`es2gears_wayland`, Nvidia's EGL) in the window's compositor sent
  dmabufs in Nvidia's tiled layout, every one imported, and drew in a
  tab at about 80 frames a second. With Qt's default it fell back to
  EGLStreams and stalled after two frames; with
  `QT_QUICK_BACKEND=software` the window offers no dmabufs, as before.
* **Android on the GPU:** checked on 2026-12-02 with waydroid-nvidia's
  glibc-shim mode on the RTX 3090 Ti, which sends every frame as a dmabuf:
  3DMark's Steel Nomad ran in the window (STATUS, Next). Not checked on
  an Intel or AMD machine, with Waydroid's own drivers.
* **Limits** of Qt 6.12's integration: it binds every buffer as a
  `GL_TEXTURE_2D`, while Nvidia's EGL takes `LINEAR` buffers only as
  external textures, so a `LINEAR` dmabuf wouldn't draw on Nvidia
  (waydroid-nvidia's hwcomposer avoids `LINEAR` when the compositor
  offers Nvidia's modifiers). A failed import ends Waydroid's hwcomposer
  (integration doc §6.16).

### The window after the review (2026-12-01)

The maintainer found F7 bare, the resolution low, and Android's home out
of reach, and approved a cleanup from a mockup: the same design, tighter,
with the current tab in a rounded outline. Built the same day:

* **One top bar** (`StatusHeader.qml` with `AppTabs.qml` in it): Home
  and the app tabs, each with its icon (Android's own, from
  `AppListModel::iconUrlOf`), the current one in a rounded outline of the
  desktop's highlight (`TabFrame.qml`), a close button on app tabs; then
  a "Software rendering" badge, Android's state as a word with a dot
  (the sentence in its tooltip), and one power button. Hidden while an
  app's tab is fullscreen; as that app goes, the window leaves
  fullscreen, so Home always has it.
* **Home:** "Your apps" with the count, a search (`AppListModel`'s
  `filterText`, names and packages, ignoring case; "No apps match" with
  "Clear search" when nothing does), All packages, Install app as the
  one highlighted button. Tiles show Android's icons as Android shapes
  them (round on this image, third-party apps included) at 48 px, with
  one-line names.
* **An app's tab:** Android's screen, scaled to fit with its aspect ratio
  kept, on the desktop's base color, and a 1 px outline of the highlight
  while the keyboard goes to Android.
  **Android's screen matches the window:** its size is fixed from the
  stage beside the rail, in device pixels, when Android's first window
  comes (`AndroidDisplay::fixScreenSize`), and scaled after a resize until
  Android restarts.
* **The control rail** (`RailButton.qml`), on the right: Back and Android
  home (Android's keys, Linux codes 158 and 172), volume down and up (114,
  115), a screenshot (`Pictures/zx-player/<app>-<time>.png`, with a
  banner saying where), and fullscreen. Button mapping comes with F8. No
  Recents: the tabs stand for it.
* **The keyboard:** the hwcomposer focuses an Android task as the keyboard
  enters its window, and Android drops keys while it has no focused
  window. Entering as the window appears is too early, so the view enters
  again once the window shows content and when its tab comes to the front
  (`AndroidDisplay::focus`). Rail keys go to the window that has the
  keyboard.
* **Sending at once:** Qt's compositor sends what it has queued for
  Android as its event loop is about to wait, which a test's waits never
  let it do: there, a tap reached Android only with the next one, and an
  even number of taps hid it. So each group of touch points, each key and
  each keyboard enter ends with `AndroidDisplay::flush()` (`ed0a344`).
* **Checked** with unit tests (`tst_androiddisplay`: the screen size, file
  names, screenshots; search in `tst_applistmodel`; the badge's words in
  `tst_statusheader`) and on hardware, offscreen against the installed
  daemon: the screen fixed at the stage's 1052×656, a tap, a screenshot,
  the search, Android focused before any input, the rail's Back closing
  Calculator's menu, and Android home closing the app tabs. Without
  Android: fullscreen ending as the app's tab goes. Installed from
  `2f963f6` and checked again offscreen, the screen being locked:
  `tst_e2e` with F7's checks, the volume keys (Android's volume panel
  shows inside the app's window), Ctrl and the wheel, fullscreen with an
  app, and "Restart it here" (integration doc §7). On the desktop on
  2026-12-02, driven with ydotool: the search typed, taps, keys typed into
  Calculator, the wheel, a drag, the rail, fullscreen through Hyprland, a
  tab's close button, and closing the window (integration doc §7).
* **Limits:** Back on an app's first screen does nothing on this Android
  13 image, from adb (`input keyevent 4`) too, so it can't leave an app;
  the tab's close button can. Android home closes every app tab, as any
  return to the launcher does (integration doc §6.15).
* **Seen on the desktop, not fixed yet:** a banner (a screenshot's, for
  one) pushes the stage down, so Android's screen is scaled smaller while
  it shows. Leaving fullscreen from the rail leaves the window maximized
  in Hyprland (its fullscreen state 1); leaving it as the app tabs close
  doesn't (state 0).
* **Leaving fullscreen, fixed** (2026-12-03). Hyprland tells a tiled
  window that it is maximized, Qt takes that for the window's state, and
  after `unset_fullscreen` Hyprland leaves the window maximized for
  real, at another size than its tile (seen with a bare Qt window, so
  not ours). `Main.qml` keeps the size the window had outside fullscreen
  (`restSize`) and, 150 ms after fullscreen is left, asks a window that
  is maximized at another size to be normal again. One that was
  maximized before comes back at its old size and is left alone.
  Checked on Hyprland with a bare Qt window running the same handlers,
  twice in and out; not by a click on the rail in the app itself.
* **A resize where Android keeps its size, fixed** (2026-12-03). With
  `followWindow` on and waydroid-nvidia's hwcomposer without its
  reconnect property, a smaller window showed the left part of
  Android's screen instead of all of it: the window told Android the
  new size, Android kept the old one, and the hwcomposer cut its
  picture to what it was told. The compositor now follows only where
  Android takes the size (`GetTuning`: `reconnect_known` false, or
  `reconnect` true), and scales the picture otherwise. Seen on hardware
  with Clash of Clans and only the window resized: whole and scaled at
  five sizes. **Not tried:** following with the reconnect property on,
  with a game. **Not explained:** twice during these tests the game's
  picture went black in the window after a resize while Android's own
  screenshot showed it; it didn't come back in the later runs.

### F8: as built (2026-12-02)

* **Profiles** (`ControlsModel`, `src/controls.*`): an app's controls, each
  a type, a place as fractions of Android's screen, and Qt keys
  (`Qt::Key`: the key with that label in the desktop's layout, so Z on an
  AZERTY keyboard where QWERTY has W). A D-pad has four keys (W, A, S and
  D when added) and a reach as a fraction of the screen's height, a swipe
  an end and a duration (200 ms), a repeat a rate (10 a second). Per app
  too: the mouse as a finger or as a mouse, and the controls shown faintly
  while playing or not at all. Saved on every change in
  `$XDG_CONFIG_HOME/zx-player/controls/<package>.json` (version 1, keys as
  Qt's numbers); only package names become file names. A file that can't
  be read leaves the app without controls, and the editor says so.
* **Touches** (`TouchMapper`, `src/touchmapper.*`): while a control's key
  is held, a finger of its own, 3 to 9, beside the mouse's 0 and the
  pinch's 1 and 2, so together they stay within Android's 10; an eighth
  control at once waits. A Tap holds its finger. A D-pad lands on its
  center and glides toward the held keys (diagonals at the same reach),
  center to edge in 60 ms and on from wherever it is when the keys
  change; with opposite keys held it goes back to the center and stays
  down, and it lifts when none is held. (It jumped there at once until
  2026-12-03, which felt clunky in Star Rail and Clash of Clans; the
  maintainer found the glide fine the same day. Star Rail ignores the
  pad's finger after a loading screen until a key is pressed again: the
  game's, minor, and left alone.) A Swipe runs
  from its start to its end once a press, released or not. A Repeat taps
  for 40 ms of every 100. Each point is a touch frame of its own, sent at
  once.
* **The mouse is one device or the other** (2026-12-04, from the
  maintainer's play of Star Rail: a click lifted the D-pad's finger,
  and after a change of zone W took a second press). While the mouse
  was a finger its movement with no button down still went to Android
  as a mouse's, through the surface item under the mouse area.
  Waydroid makes that a second input device (`wayland_pointer` beside
  `wayland_touch`), and Android 13's dispatcher gives a window one
  device at a time: a mouse's hover cancels every finger that is down
  ("Conflicting pointer actions"), the touch screen's moves and lifts
  are dropped after it, and no new finger counts until all have
  lifted (read in LineageOS 20's `InputDispatcher.cpp`,
  `findTouchedWindowTargetsLocked`; not watched on a device). The mouse
  area now keeps hover (`hoverEnabled`), so with the mouse as a finger
  Android hears of no mouse, except for a wheel: the pointer enters
  first (`AndroidDisplay.pointAt`), and Android drops a wheel while a
  finger is down rather than cancel it. Other mappers' D-pads (QtScrcpy,
  XtMapper, scrcpy-mask) land on the center and move out as ours does,
  some with a few pixels of jitter; none lifts and presses again, so
  nothing of theirs was taken. Seen in Honkai: Star Rail by the
  maintainer, 2026-12-04, in 0.4.0: "it works".
* **Places follow the screen's shape** (2026-12-04). Android's screen
  takes the stage's size as it starts and, with the reconnect on, after
  each resize, so its shape changes with the window's, and a game's
  buttons are then at other fractions of the screen: the controls were
  off, enough to miss small buttons. Measured in Star Rail on two
  screens the same day (1220×744 in the window, 1962×1125 fullscreen):
  its stick was 0.193 of the *width* from the left and 0.126 of the
  width from the bottom on both, its sprint button 0.075 of the width
  from the right. That is a layout designed for 16:9 and scaled to the
  screen's height, or to its width on a narrower screen (Unity's
  "expand"), with everything a fixed distance from an edge.
  `Control::unit` is that scale, and each control keeps the shape it
  was set on (`aspect` in the profile's file, width over height); on
  another, `Control::place` keeps its distance, in that unit, from the
  nearer edge across and down, or from the middle in the middle third,
  and a D-pad's reach and a swipe's path scale with it. (A first rule
  the same day kept heights as they were and scaled nothing, right
  only from 16:9 up: on the maintainer's screens the pad was off by a
  twelfth of the screen's height.) A control is written anew only when
  it is moved or resized, so going back to the old shape gives the old
  places exactly. Profiles from before take the shape of the screen
  they are next opened on: ones that were off stay off until moved
  once. A guess at how games lay out: wrong for one that scales to the
  height on every screen, or designs for another shape than 16:9.
  Checked with `tst_controls`, with Star Rail's numbers; not in the
  game.
* **One shape** (2026-12-04, the maintainer's call). With the controls
  moved to fit, the markers sat on Star Rail's buttons after a change
  from the window to fullscreen, and the game still answered the
  touches as if they were elsewhere. Android's side was whole (read
  over adb in the window: screen, viewport and the touch device's range
  all 1154×694), so it is the game that doesn't follow its screen
  changing shape while it runs. Hence Android's screen is 16:9 unless
  asked otherwise (the setting `screenShape`: `16:9`, the default, or
  `window`; `AndroidDisplay.renderSize`'s third argument; Settings,
  Display, "Android's screen shape"): the largest 16:9 that fits the
  stage, or exactly 1280×720, 1600×900, 1920×1080, 2560×1440 or
  3840×2160 with a fixed resolution (named so in the picker), scaled to the window with bars where the window is
  another shape. A game then sees the shape it was made for, and one
  shape for good, so controls hold; with a fixed resolution nothing of
  Android's screen changes at all, and following the window has
  nothing to do. Moving controls to fit another shape stays for the
  window's shape. Checked with `tst_androiddisplay` and
  `tst_displaysettings`; **not in a game.**
* **A floating window fits Android's screen** (2026-12-04, asked for
  by the maintainer; the setting `fitWindow`, on unless turned off,
  with a switch in Settings' Display section). With a 16:9 screen a
  window of another shape shows bars. While an app's tab shows and the
  window is neither maximized nor fullscreen, 400 ms after its size
  last changed the window asks the desktop whether it floats
  (`WindowPlacement`) and, if so, sets its own size so that the stage
  is the screen's shape: the side the user changed is kept (the one
  that changed more since the last fit), and with neither changed the
  window shrinks. One ask per change: whatever size comes back after
  ours, taken or put back by the desktop, is left alone, so a desktop
  that refuses costs one try. A tiled window is never resized: its
  size is the desktop's, and it would sit wrongly in its tile.
  **How a desktop is asked is a table** (`WindowPlacement::kindOf`),
  since no two tell a window the same way, with an entry for every
  desktop Arch's installer offers (the maintainer, the same day, as an
  exception to "nothing for a system that can't be tested"):

  | Desktop | Told apart by | Floats when |
  |---|---|---|
  | Hyprland | `HYPRLAND_INSTANCE_SIGNATURE` | `hyprctl clients -j` says `floating` for our process, and not fullscreen. (Hyprland marks every window as tiled on all four edges in its configure, floating ones too, so the window's own state says nothing there: read in its `XDGShell.cpp`.) |
  | Sway | `SWAYSOCK` | `swaymsg -t get_tree -r` has our process under `floating_nodes` |
  | i3 | `I3SOCK` | `i3-msg -t get_tree` has our X11 window under `floating_nodes` |
  | niri | `NIRI_SOCKET` | `niri msg --json windows` says `is_floating` |
  | GNOME, KDE Plasma, Cinnamon, Budgie, Xfce, MATE, LXQt, Deepin, Cutefish, COSMIC, Enlightenment, labwc | `XDG_CURRENT_DESKTOP` | the window is neither maximized nor fullscreen and, on Wayland, snapped to no edge (Qt's private `toplevelWindowTilingStates`) |
  | river, bspwm, awesome, Qtile, xmonad, anything else | | never: they tile, and a window's process can't ask about itself |

  Each tool is found on `PATH` and given 1.5 s; without it the window
  doesn't fit itself. Checked: `tst_windowplacement` (the table and
  each answer's reading, from made-up answers in the tools' documented
  shapes).
  **The size is the window's to set, except on Hyprland**
  (2026-12-04, the maintainer: "the floating window doesn't resize
  itself on hyprland"). Hyprland 0.57.2 keeps a floating window at the
  size it gave it whatever the window commits: a bare Qt window on an
  empty workspace that set 700 x 400 believed it had them while
  `hyprctl clients -j` still said 900 x 800. So there the size is
  asked of Hyprland, for our own window alone, named by the address
  its answer gave for our process (`WindowPlacement::resize`,
  `resizeFor`): `hyprctl dispatch
  'hl.dsp.window.resize({x=W,y=H,window="address:0x…"})'`, as 0.57's
  Lua configuration has dispatchers, and if that isn't answered "ok",
  `hyprctl dispatch resizewindowpixel "exact W H,address:0x…"` as the
  releases before had. Never without an address, and an address that
  isn't hex is not used. Hyprland resizes around the window's middle,
  which took the maintainer's window 30 px above the monitor's top, so
  the same call (`hyprctl --batch`) moves the window's top left corner
  back to where the answer had it (`cornerIn`; `window.move` with
  `relative=false`, or `movewindowpixel exact`).
  **Qt's "maximized" says nothing on Hyprland either:** a floating
  window's `visibility` was `Window.Maximized` there from its start,
  and the fit, which waited for `Windowed`, never asked ("its not
  working", the same day; the one time it had fitted, Qt happened to
  say `Windowed`). Now only fullscreen keeps the window from asking,
  and "maximized" is looked at only where the window's own state is
  all there is (the table's stacking desktops).
  Seen 2026-12-04 in a zx-player window of the build directory,
  started floating on an empty workspace with Calculator at 2560 x
  1440: 1100 x 800 became 1100 x 640 with its corner where it was;
  made 1400 wide it became 809 high, and made 600 high it became 1029
  wide. Not seen: a resize by dragging, the older Hyprland commands
  (0.57.2 refuses them), any other desktop.
* **Keys:** the tab looks at each key before the surface item sends it on
  (`Keys.onPressed`): a key a control uses becomes touches, its
  auto-repeats swallowed, and the rest goes to Android as before. Leaving
  the tab, losing the keyboard or starting to edit lifts every finger.
* **The editor:** the rail's Controls button. A bar over the stage adds a
  Tap, D-pad, Swipe or Repeat in the middle of the screen (waiting for its
  key, except a D-pad), deletes the selected one (also Delete), holds the
  app's two switches, and Done (also Escape). Markers are dragged into
  place, a D-pad's handle sets its reach and a swipe's end where it goes;
  a click on a key waits for a new one, and Escape keeps the old. Android
  gets no input while editing. The markers' drags follow the pointer in
  the scene, since they move as they're dragged.
* **The mouse as a mouse:** with the switch off, the mouse area steps
  aside, and the surface item sends the mouse to Android as a pointer (no
  pinch then).
* **Checked** with the unit and QML tests (Tests), and on hardware,
  offscreen, with Calculator's profile in a scratch `XDG_CONFIG_HOME`: the
  controls showed faintly, Q pressed twice tapped Calculator's 7 twice
  ("77"), the editor opened from the rail, added a Tap and took E as its
  key, the mouse switched to a mouse and still clicked 8 ("778"), and the
  file held all of it.
* **Not yet:** on the desktop with real keys (the screen was locked), a
  game with controls by hand, and changing a swipe's duration or a
  repeat's rate (as when added). Later: gamepads, mouse look.

### The clipboard (2026-12-20)

Text copied on the desktop can be pasted in Android, and text copied in
Android on the desktop, with nothing to install or switch on
(`src/clipboard.h`).

* **Why the window does it.** Android's hwcomposer keeps Android's
  clipboard as a Wayland client does, on the window's compositor
  (integration doc §2.2). Qt's compositor has `wl_data_device_manager`,
  but it only passes a selection from one of its clients to another,
  and Android is the only client. `retainedSelection` and
  `overrideSelection` would be Qt's way to take part; they offer the
  desktop's text only to the client that has the keyboard at that
  moment, through a lookup that crashes if that client has no data
  device, and what they retain comes out of a virtual function that a
  QML `WaylandCompositor` can't override.
* **How.** `Clipboard` is that global instead of Qt's, which stays
  hidden from clients like Qt's viewporter (`src/qtglobals.h`: a
  display has one filter for its globals, shared by both). A selection
  Android sets is read, as the best text type it offers, and set as
  `QClipboard`'s text. The desktop's text is offered as the selection to
  the client whose window has the keyboard, and to no other, as the
  protocol has it: when it gets the keyboard, and when `QClipboard`
  says it changed. Android's hwcomposer needs the first, since it
  starts to listen only some time after it asked for its data device;
  told as it asked, wl-clipboard's `wl-paste` crashed. Only libwayland and Qt's public API, so it is there
  with any Qt.
* **Limits.** Text only, as Android's side is; at most 256 KiB either
  way, since Android moves a clipboard in one binder call; no drag and
  drop. The window is a Wayland client
  of the desktop like any other, so it learns of the desktop's
  clipboard while it has the keyboard, and the desktop takes its text
  only after a key or a click in it: Android sees what was copied
  elsewhere once the window is used again, not while it is in the
  background.
* **The switch.** Settings, Display, "Share the clipboard with
  Android": the setting `shareClipboard`, on unless turned off, since
  every Android app that may read Android's clipboard reads the
  desktop's text this way. Off, the desktop's text is taken back from
  Android if that is what it has (it is told there is no selection,
  at once or when a window of its next gets the keyboard), nothing of
  the desktop's is offered to it, and what it copies is never asked
  for. On again, it is offered what the desktop has then.
* **"No selection" empties Android's clipboard**, so it is said only
  to take the desktop's text back or to a client that was told nothing
  yet, and never over what Android copied itself: the hwcomposer drops
  what it holds when it hears it, and an app's copy could then not be
  pasted in another app (seen headless 2026-12-20, before this rule).
* **Checks.** `tst_clipboard` has Android's side as a Wayland client
  inside the test, on a compositor with the offscreen platform: both
  directions, switched off and on again, Android's own copy never emptied, only the
  keyboard's owner told, an empty clipboard and
  one without text, a text longer than a pipe holds and one too long
  to pass on, the same text copied twice, a client that
  leaves in the middle. Seen in headless sway with the real daemon and
  Android (integration doc §2.2), and the switch there too, with
  texts copied in sway and in Settings' search field: on, both ways;
  off, what Android had copied itself still pasted, sway's new text
  did not, and a text copied in Android pasted there after the tab
  was left and come back to, with sway's clipboard unchanged; on
  again, both ways. Qt can set sway's clipboard only after a click
  and a key from the tools (`vpc`, `wtype`) that are newer than sway's
  own selection: a headless seat has no input of its own, and a Qt
  program alone had the same refused. On the desktop (Hyprland) the maintainer
  found it working, 2026-12-20, before the switch was built.

### Questions

Answered by the maintainer on 2026-12-01, as proposed except the first:

1. What hosts Android's display was a structural decision to plan first:
   assessed in [`compositor.md`](compositor.md), then decided the same
   day, Qt Wayland Compositor, to be checked by the spike F7a. The
   frontend as built is then under GPL-3.0's terms; zx-player's own
   license, chosen on 2026-12-02, is GPL-3.0-or-later.
2. Closing the window stops Android, after asking while apps are open.
3. Apps only inside the window, in tabs, and no longer in windows of their
   own on the desktop.
4. Android's screen at 1280×720 to start with, scaled to the window, and a
   setting later.
5. The mouse as a finger by default, with a switch per app.
6. Tap, D-pad, Swipe and Repeat as the first controls.

## F9: Android's images (Settings)

Asked for by the maintainer on 2026-12-02: a setting in the window to
manage Android's images: Google apps or not, the Android version, Waydroid's
own vendor image or waydroid-nvidia's, and updates. The mockup and three
choices were approved the same day: a Settings tab from a gear in the top
bar, other update servers allowed for other Android versions, and
waydroid-nvidia's driver modes managed once it is installed, never
installed by zx-player. Waydroid's own server offers only Android 13
(LineageOS 20), with or without Google apps (integration doc §6.17).

### The daemon

`GetImages`, `CheckImages`, `ChangeImages`, `CancelImages`, and the signals
`ImagesProgress` and `ImagesFinished` (api.md, capability `images`;
`daemon/src/waydroid/images.rs`). It reads `waydroid.cfg` for what is
installed, the channels' JSON files with `curl` for what they offer, and
changes the images through Waydroid's initializer on the system bus, which
needs no password for its own servers. Android stops first and isn't started
again. waydroid-nvidia's setup runs as root through `pkexec`; after a system
change it runs again, since `waydroid init` puts Waydroid's vendor image
back. `zxctl images`, `images check`, `images change …` and `images cancel`
drive it by hand.

### The window

* **The gear** in the top bar (`StatusHeader.qml`, `preferences-system-symbolic`)
  opens a **Settings tab**, last among the tabs, with a close button
  (`AppTabs.qml`). It leaves fullscreen like Home, and stays open while app
  tabs come and go before it.
* **The page** (`ImagesSettings.qml`, a view of plain values;
  `SettingsPage.qml` binds it to an `ImagesModel`):
  * **Android:** the version (`Android 13`, `LineageOS 20.0, built 27 Sep
    2026`) with "Up to date", "Update available" (an Update button) or
    "Couldn't check" and Check for updates; Google apps, Without or With
    (Free software only too where the server has it); the update server,
    "Waydroid's own" or its address, with Change: two addresses, a note
    that Waydroid asks for the password for another server, and "Use
    Waydroid's own".
  * **Graphics driver:** with waydroid-nvidia, its modes as radio buttons
    (Waydroid's own, NVK inside Android, Through the desktop's driver,
    Nvidia's own driver) and "Android's own OpenGL ES driver instead of
    ANGLE"; without it, how Android draws (the daemon's `Gpu`) and a note
    on waydroid-nvidia with "About waydroid-nvidia".
  * **The bar** at the bottom once something is picked: what applying does
    ("Downloads 847 MB and stops Android while it switches. Your apps and
    data stay.", Google services going, the password asked for), Cancel,
    and Switch, Update or Apply. Underway: the step, a progress bar with
    "413 of 847 MB" during a download, and Cancel, disabled during
    waydroid-nvidia's setup. The end shows above the sections: changed
    (start Android to use them), cancelled, or why it failed.
* **`ImagesModel`** (`src/imagesmodel.h`): `GetImages` when the daemon has
  `images`, `CheckImages` the first time the tab shows (CheckImages may take
  up to 3 min), `ChangeImages`, `CancelImages`, and `DaemonClient`'s new
  `imagesProgress` and `imagesFinished`; after a change, it reads the
  images and the offer again.

### Network: downloads over TCP

Asked for on 2026-12-02, after Play Store downloads were found to crawl over
QUIC inside Waydroid (integration doc §7, "Play Store downloads over QUIC").

* **The section** (`NetworkSettings.qml`, a view of plain values, below
  Android's sections through `ImagesSettings`' `sections`; `SettingsPage.qml`
  binds it to a `NetworkModel`): "Network", with **Download apps over TCP**
  and a switch. Its note says why (Play Store downloads crawl over QUIC
  inside Waydroid), what it does (blocks QUIC for Android only, so its apps
  download over TCP), and that changing it asks for the password. While the
  dialog is open, the switch shows what was asked, disabled, with "Waiting
  for your password…"; a dismissed dialog leaves it as it was, without a
  word, and a failure shows why. Where QUIC can't be blocked, the switch is
  disabled and the daemon's reason shown ("Not available on this system:
  it needs nftables (nft)."). Without capability `network`, the section
  isn't there.
* **`NetworkModel`** (`src/networkmodel.h`): `GetNetwork` when the daemon
  has `network` and each time the tab shows, and `SetQuicBlocked`, with a
  6 min timeout for the password dialog; `busy` from its call or from
  another client's (`GetNetwork`'s `busy`).
* **The daemon**: `GetNetwork` and `SetQuicBlocked` (api.md,
  `daemon/src/waydroid/network.rs`): a drop-in for Waydroid's container
  service, written through `pkexec`, adds an nftables table that rejects
  UDP port 443 from Waydroid's bridge, now and at every start (integration
  doc §6.18). `zxctl network`, `network block` and `network unblock` drive
  it by hand.

### Control presets: as built (2026-12-03)

* **What:** ready-made button mappings to load in the controls editor
  instead of placing every control. A preset is a profile as
  `ControlsModel` saves it (version 1: places as fractions of Android's
  screen, keys as Qt's numbers), with an id, a name, a line saying what it
  is for, and optionally the packages it is made for.
* **Files:** `frontend/presets/<id>.json`, inside the binary as
  `:/presets` (a resource of `zxplayer_core`). Either a layout of its own
  (`"profile"`), or `"template"`: the id of a template, whose layout it
  takes. A preset without `"packages"` is a template, offered for every
  app; one with them is offered for those apps only.
* **Which:** five templates (`pan-wasd`, where W, A, S and D move the
  view, so each drags the finger the other way; `stick-buttons`,
  `twin-stick`, `tap-grid`, `swipe-arrows`), and thirteen starting
  layouts that take a template for a well-known package (Clash of Clans,
  PUBG Mobile, Free Fire, Call of Duty: Mobile, Genshin Impact, Brawl
  Stars, Mobile Legends, Minecraft, Roblox, Among Us, Clash Royale,
  Subway Surfers, Postknight 2). Their descriptions say that they are a
  starting layout to adjust, not the game's own button places: nobody
  checked them against the games, most of which are ARM only. Clash of
  Clans' was at first the layout in the maintainer's profile, which was
  only a quick try of the mapper, so it takes `pan-wasd` since.
* **The loader** (`ControlPresets`, `src/controlpresets.*`): reads the
  directory when first asked. A user's profile is read forgivingly, a
  preset strictly: a known type, places on the screen, every key set, a
  radius, duration and rate in range, real package names, an id that is
  the file's name. A file that isn't right is left out with a warning
  (`zxplayer.presets`), and the rest stays. `fitting(package)` gives the
  app's own presets, then the templates; `apply(id, model)` replaces the
  model's controls and its two switches, which saves them as the app's
  profile. The profile's reading and writing of one control moved into
  `Control::fromJson` and `toJson`, shared by both.
* **The editor:** a Presets button at the end of the bar's hint row opens
  the list (`PresetsList.qml`), each preset with its name and description,
  without taking the keyboard. With no controls yet, a preset loads at
  once; with controls, the hint row asks first ("Replace the controls here
  with the preset …?", Replace or Cancel). With no controls and a preset
  made for the app, the hint offers it ("There is a preset for this app",
  Load it): never loaded unasked.
* **Checked** with unit tests (`tst_controlpresets`: every bundled preset
  reads without a warning, uses the mapper's types, stays on the screen
  with a D-pad's whole reach, uses no key twice, and each app has one
  preset; the order for an app; a wrong file left out, in 21 ways; an
  applied preset read back as a profile) and QML tests
  (`tst_controlpresets.qml`: the list, loading, asking before replacing,
  the offer), in both styles. No layout was ever tried in its game.
* **Not yet:** an offer is made whenever the layout is empty, not only
  when the app has no profile file; names and descriptions are not
  translated; presets from a user's own directory. `qmlformat` fails
  silently on a `: var` annotation of a function's parameter, so
  `load(preset)` in `ControlsToolbar.qml` has none.

### The look: a style of our own (2026-12-03)

The desktop's style was hard to look at for long sessions, so the window
has its own, after Material You, Catppuccin and Luciole
(github.com/noctalia-dev/luciole), as asked.

* **Colors** are Catppuccin Mocha's by default (themes: see below and
  `docs/themes.md`), read through `style/Theme.qml`, used the way
  Material You stacks surfaces: the window (crust), a rounded page on it
  (mantle), cards on the page (base) with a 1 px outline, controls on the
  cards (surface0, lighter while hovered and pressed). Text is Mocha's
  text, notes its subtext0.
* **One accent**, Mocha's green, filled with dark text on it: the current
  tab, a switch that is on, the main action of a dialog or bar, the
  keyboard's focus ring, "Running" in the top bar. It is one token,
  `Theme.accent`, so another color is a one-line change. Banners take
  a tone instead: blue for a note, yellow for a warning, red for a failure.
* **Shapes**, from Luciole: cards with 14 px corners, controls with 10,
  the page with 18, and pills for tabs, switches and the status.
  App tiles are cards.
* **Type** is Rubik where it is installed (`ttf-rubik-vf` on Arch, an
  optional dependency), before the system's font
  (`desktopstyle::fontFamilies`). A build given `-DZX_FONTS_DIR` has the
  directory's fonts inside the binary, at `:/fonts`, and loads them
  first (`desktopstyle::addFonts`): the AppImage's Rubik and PromptFont
  (docs/packaging.md, 2026-12-05). `QT_LOGGING_RULES=zxplayer.fonts.debug=true`
  prints which.
* **The style module** is `ZxPlayer.Style`, a static QML plugin linked into
  the binary, with Qt's Basic style under it for the controls it has no
  file for. `main.cpp` sets it unless `QT_QUICK_CONTROLS_STYLE` names
  another. The views read `Theme` for their own surfaces, and
  `Main.qml` gives the palette the same colors for anything that reads it.
* **Checked:** the view tests pass in this style and in `org.kde.desktop`;
  the window was rendered offscreen against the real daemon, Home,
  Settings, an app's tab, the controls editor and its presets.
  **Not checked:** on the visible desktop.
* `qmlformat` (Qt 6.12) prints nothing for a file with
  `pragma ComponentBehavior: Bound`, so the style's files do without it
  (`ComboBox.qml`'s delegate reads the box through its list).

### ARM apps: a translation layer (2026-12-03)

Asked for on 2026-12-03. The Settings tab's "ARM apps" section
(`TranslationSettings.qml`, bound to a `TranslationModel`), where the
daemon has the capability `translation` (docs/api.md, `GetTranslation`
and `SetTranslation`; integration doc §6.19).

* It says what a layer is for, which one is installed, and offers the
  two in a list, with the one for this machine's processor first picked
  and marked "recommended here".
* **Consent is the button.** Above "Download and install" one line says
  how much is downloaded and from where, that it is proprietary software
  zx-player doesn't ship, that Android stops and that the password is
  asked for. Nothing is downloaded before the click.
* While it runs, a progress bar and one line follow the daemon's steps
  (the model reads `GetTranslation` every second while a change is
  underway, its own or another client's): stopping Android, the
  download's megabytes, unpacking, then the password and the install.
* Afterwards it says ARM apps run from Android's next start, and that a
  store which still hides them needs its data cleared in Android's
  settings (stores remember the device they first saw). "Remove" and
  "Switch to it" work the same way.
* Where no layer can be installed (not Android 13, overlays off, a tool
  missing) the section says why and offers nothing.
* **Checked** with unit and view tests against the mock daemon. Not seen
  in the window against the real daemon, and no layer has been installed
  on hardware yet.

### Stores (2026-12-04)

Asked for on 2026-12-04 for people on the image without Google apps,
where Android has no Play Store. Where the daemon has the capability
`stores` (docs/api.md, `ListStores` and `InstallStore`; integration doc
§6.23, which has the stores, their addresses and the check).

* **`StoresModel`** (`src/storesmodel.*`) lists the stores when the
  daemon appears and again on every `AppsChanged`: `stores` (maps with
  `id`, `name`, `summary`, `source`, `installed`, `reason`, `job`) and
  `anyInstalled`.
* **Installing is the change queue's** (`ChangeQueue::installStore`, a
  change of kind `store`): one at a time with the other installs, a row
  bottom left ("Downloading and installing F-Droid…", then "Installed
  F-Droid" or "Couldn't install F-Droid:" and the daemon's reason, which
  stays until dismissed), and the new tile highlighted. A store already
  waiting or running isn't queued twice (`pendingStores`).
  `InstallStore` gets 21 minutes: the daemon's 10 for the download, then
  an install as `InstallApk`'s.
* **Settings, "App stores"** (`StoresSettings.qml`, a view of plain
  values, between ARM apps and zx-player), on every image: a line on
  what they are for and that each is downloaded from its own project and
  installed only if signed with that project's certificate; then a row a
  store with its name, what it is and where it comes from, and "Install"
  or "Installed". Nothing is downloaded before the click.
* **Home's offer** (`StoresOffer.qml`, above the apps): "Android has no
  app store yet", with one button a store, "About these" (Settings) and
  "Hide" (the setting `offerStores`, false from then on). Shown while
  the app list is loaded and has neither the Play Store
  (`com.android.vending`, from `AppListModel`'s new `packages`, so it
  needs no knowledge of the image's type and holds where that is
  unknown) nor one of the stores, and no search is typed. It goes when
  a store is installed.
* **Android must be up** to install, as for "Install app…": until then
  the buttons are off and a line says to start Android.
* Where a store can't be installed (a tool missing), its row says why
  and Home has no button for it.
* **Checked** with unit and view tests (`tst_storesmodel`,
  `tst_changequeue`, `tst_applistmodel`, `tst_storessettings`,
  `tst_storesoffer`, `tst_changespanel`), and the built window seen
  headless (cage) against the stand-in daemon, which now has the three
  stores and none installed: the offer on Home.
* **Seen on 2026-12-04**, installed, headless (below, "Clicking without
  a screen"), Android running in the window with waydroid-nvidia:
  `zxctl stores obtainium` installed Obtainium in 5 s and it opened in
  a tab; Settings' section listed F-Droid and Obtainium as installed,
  and a click on Aurora Store's "Install" showed "Installing…" with the
  strip "Downloading and installing Aurora Store…", then "Installed",
  and Aurora Store opened in a tab. Against the stand-in daemon, a
  click on the offer's F-Droid button showed "Installing F-Droid…",
  then "Installed F-Droid", and the offer went. The projects' real
  APKs are refused under another store's certificate and as another
  store (`the_real_downloads_are_refused_as_anything_else`), and
  Android refused Obtainium's real APK with one byte changed (`zxctl
  install`) while taking the unchanged file. **Not seen:** the offer
  against the real daemon, since this machine's image has the Play
  Store; "About these" and "Hide"; an image without Google apps.

### zx-player's own updates, and another Qt (2026-12-03)

Asked for on 2026-12-03, with the Arch packages (docs/packaging.md).

* **Updates:** the Settings tab's last section, "zx-player"
  (`UpdateSettings.qml`, bound to an `UpdateModel`), where the daemon has
  the capability `update`. Opening Settings asks once per run of the
  window (`CheckUpdate`, docs/api.md; again after a failure), and "Check
  for updates" asks again. It shows the installed version and one line:
  the newest version is installed, or a newer one is out and how to get
  it, which depends on how this zx-player was installed (a pacman
  package: its name and the release's page, since the packages are in
  no repository (2026-12-04); an AppImage: its release page;
  otherwise the source tree, built and installed again), with a "Release
  notes" button that opens the release's page in the browser. Nothing
  is downloaded or installed: the AppImage (back since 2026-12-05) has
  no updater either, its new file is downloaded by hand. The
  window doesn't ask on its own at start.
* **Another Qt:** the window's viewporter uses Qt's private API
  (`src/viewporter.h`), so with a Qt other than the one it was built with
  (`AndroidDisplay.qtMismatch`, the two version strings compared) it
  isn't created, Qt's own stays, and the top bar shows a "Qt version
  mismatch" pill beside the GPU's, whose tooltip says to rebuild. The
  AppImage runs with the Qt inside it, so there the two are always the
  same and the pill never shows (docs/packaging.md, "The AppImage").
* **Checked** with unit and view tests against the mock daemon, and the
  daemon's `CheckUpdate` against GitHub (`zxctl update`). Not seen in the
  window against the real daemon, and the mismatch path can't run
  without another Qt.


### Foundations after 0.2.0 (2026-12-03)

The first pieces of the roadmap in STATUS.md, which the features after
them stand on.

* **The window's own settings** (`src/settings.*`, the QML singleton
  `Settings`): one JSON object in `~/.config/zx-player/settings.json`,
  beside the control profiles. A view binds to `Settings.values.<key> ??
  <default>` and changes one with `Settings.set(key, value)`, which
  saves at once through a rename; `set(key, undefined)` takes the key
  out, so the default applies again. A file that can't be read counts as
  empty, and one that can't be written is reported in `Settings.error`
  while the value holds for the run. Nothing reads it yet: the themes,
  the display settings and the shortcuts will. (Its keys since:
  among them `androidNavbar` and, from 2026-12-05, `androidDensity`,
  the two that `Main.qml` tells Android over adb.)
* **One window** (`src/windowinstance.*`, the QML singleton
  `WindowInstance`). Two windows would be two displays for one Android,
  each stopping the other's session, so the first zx-player takes the
  name `io.github.Azalea224.ZxPlayer.Window` on the session bus (not
  queued, not replaceable), and a later one calls `Launch(s package)` or
  `Activate()` on it (interface `…Window1`, object
  `/io/github/Azalea224/ZxPlayer/Window`) and exits 0. Without a session
  bus, or when the first doesn't answer within 5 s, the second opens as
  before.
* **`zx-player --launch <package>`** opens an app as a click on its tile
  does (Android started first if it is off, the app's tab shown if it
  has one), in the window that is open or in a new one. Anything that
  isn't a package name is refused with a warning and only shows the
  window. `--help` and `--version` come with it. It is what an app's
  desktop shortcut will run.
* **Coming forward:** the first window calls `show()`, `raise()` and
  `requestActivate()`. On Wayland a window can't take the focus by
  itself, so the desktop may only mark it as wanting attention; passing
  the second process's activation token along is left for the desktop
  shortcuts.
* **Following the window.** The parked branch
  `wip/resize-follows-window` is on `main` now, behind a setting that is
  off unless asked for: `"followWindow": true` in the settings' file
  (a switch comes with Settings' Display section, which will turn it on
  by itself where the hwcomposer re-plugs: upstream's always, and
  waydroid-nvidia's with `SetTuning`'s `reconnect`). On, the window's
  compositor waits 400 ms after the last change of the window's size,
  gives Android's screen the stage's new size
  (`AndroidDisplay.resizeScreen`) and sends every open window of
  Android's a configure with it, the overlays without a tab too
  (`AndroidCompositor.toplevels`). Off, as shipped: the size is fixed
  when Android's first window comes, and the picture is scaled after a
  resize.
* **Banners over an app.** The banners used to sit between the top bar
  and the pages, so one that came up while an app showed took its
  height from Android's screen. They now lie over an app's tab, opaque
  (`Banner.floating`), and push only Home and Settings down.
* **Checked** with unit tests (`tst_settings`, `tst_windowinstance`: two
  connections on the private bus as the two processes), and headless
  with the built binary on a private bus: a second, a third with junk
  for a package and a fourth zx-player each exited 0 while the first
  kept running, and `busctl` reached `Activate`. **Not checked:** the
  app actually opening from `--launch` against Android, what the
  desktop does on `requestActivate()`, and following the window against
  any Android (`tst_androiddisplay` has the screen's side of it): with
  waydroid-nvidia it needs the reconnect property first, and nobody has
  run it with upstream's hwcomposer.

### After the foundations: the roadmap's job 2 (from 2026-12-03)

What is built of `docs/ROADMAP.md`'s job 2, each as it lands. None of it
has run against Android: Android was off, and stopping or starting it is
the maintainer's.

* **Settings' Display section** (2.1; `DisplaySettings.qml`,
  `TuningModel`). The switch for "Android's screen follows the window"
  writes `followWindow` in the settings' store, and stays off until
  asked for: turning it on by itself where the hwcomposer re-plugs waits
  for that to be seen on hardware (1.5). Under it, Android's properties
  from `GetTuning`, shown once the daemon has told them: the screen's
  density (Android's own, or 160 to 480 dpi, and whatever else is set)
  and, where the hwcomposer reads it (`reconnect_known`), "Reconnect the
  display on a new size". Both are picked first and sent together by
  "Apply" (`SetTuning` with only what differs, typed as the daemon wants
  it: QML's numbers are doubles), because applying stops Android and
  asks for the password. A dismissed dialog keeps the picks. With
  following on and the reconnect off where it is known, a line says the
  one needs the other. **"Apply" never enabled in the built app** until 2026-12-04, so
  nobody could change the density or the reconnect from Settings: the
  section built what to send by setting properties on an empty object,
  and Qt's QML compiler (6.12, ahead of time, which the built app runs)
  writes those to a copy, so there was never anything to send. The view
  tests run the QML as written and passed. The answer is one object
  literal per case now, and the test `qml_compiled_object_writes` looks
  for that write in the compiler's output. Seen in the generated C++
  and gone from it; **not clicked in the installed window yet.** A
  picked reconnect that isn't applied also says "Not on yet: press
  Apply below" under itself, and Apply is highlighted while something
  waits. Performance and Apps
  sections come with their first control. `SetTuning` gets 13 min.
  Checked: `tst_tuningmodel` against `MockDaemon`,
  `tst_displaysettings.qml`, and a look at the section rendered
  offscreen.
* **One density control, two ways** (2.4, 2026-12-05). Android has two
  densities: the property it boots with (`SetTuning`, the password,
  Android stopped) and an override set while it runs (`SetDensity`
  over adb, at once), which wins (integration doc §6.25). "Screen
  density" is one list all the same, and which way a pick goes is
  decided by the daemon's capability `adb` (`densityLive`):
  * **With adb** a pick is the window's setting `androidDensity` (a
    number of dpi, 0 for Android's own, absent while never picked),
    and nothing waits for "Apply". `Main.qml` tells the daemon
    (`DaemonClient.setDensity`) when it changes and each time Android
    comes up, exactly as the navigation bar is told; the daemon asks
    Android first and sends nothing when it has that density already.
    Picked while Android is off, it takes when Android next comes up,
    still without the password. The list shows the setting where it is
    above 0 and the property's density otherwise, which is what
    Android will draw with as far as the window knows. A density set
    with `zxctl adb density` or `wm density` behind the window's back
    isn't read: the window tells its own again at the next start, as
    with the navigation bar.
  * **"Android's own" takes both out.** It sets `androidDensity` to 0
    (`wm density reset`, at once) and, where the properties also set a
    density, leaves the pick of 0 pending with a line saying so
    ("Android's properties still set 240 dpi: press Apply below to
    take that out too"). Not applied, the list goes back to showing
    the property's density, since that is then what holds.
  * **Without adb** it is the property's way as before: picked, then
    "Apply". The line under the title says adb would make it instant.
    A density set over adb earlier (`androidDensity` above 0) still
    wins inside Android and can't be undone from here; a line says so.
  * A refusal (`DaemonClient.densityError`: adb's or Android's words)
    shows under the control until a later call works. `NotRunning` is
    not shown, since the window asks again at the next start. The
    call gets 80 s: 15 for the channel, three calls of up to 20.
  * Why the setting and not Android's own word: the override is in
    Android's data and can only be asked while Android runs, and the
    control has to show something while it doesn't.
* **The device profile** (2.6, 2026-12-05): "Device profile" under the
  density, shown when `GetTuning` lists profiles: "The image's own",
  then the daemon's `devices` by their `device_names` (nothing about
  them is in the QML), then "Set by hand" where `device` is `custom`,
  which can be seen and not picked. It is picked and sent with the
  other pending picks by "Apply" (`SetTuning` with `device`, an empty
  string for the image's own), so it stops Android and asks for the
  password, and holds from Android's next start. The line under it
  says what it is for (some games offer their higher graphics
  settings, or 90 and 120 frames a second, only on models they know)
  and that only the brand, the maker and the model change. It was
  seen to take on 2026-12-05 through `zxctl` (STATUS.md): Waydroid's
  `[properties]` win over the image's own `ro.product.*`. Whether a
  game then offers more is unknown.
* **"Apply" with three picks** is still one object literal per case
  (seven of them and the empty one, the fuller first), for the
  compiler's bug above; `Object.fromEntries` would have been shorter
  and QML's engine doesn't have it. Read in the generated C++
  (`build/.rcc/qmlcache/zx-player_qml_DisplaySettings_qml.cpp`): each
  case builds its map whole, and `qml_compiled_object_writes` passes.
  Checked: `tst_displaysettings.qml` (the density asked for at once
  and nothing pending, Android's own with and without a property
  behind it, a refusal, the note without adb, the profiles from the
  daemon's list, a profile with a density in one change, one set by
  hand), `tst_daemonclient` (`SetDensity` with a `u`, a failure's
  words, `NotRunning` kept quiet) against `MockDaemon`. **Not seen:**
  any of it in a window, built or headless, and nothing against
  Android (STATUS, 2026-12-05).
* **Android's resolution** (2.2). The setting `renderSize` (the window's
  size, 75 % or 50 % of it, or 1440p, 1080p, 720p with the stage's
  shape; `AndroidDisplay.renderSize`) decides the size Android's screen
  is fixed at as Android starts, and resized to where the window is
  followed. The view already scales Android's screen to the stage and
  maps touches through the surface, so nothing else changes. Still even,
  and at least 640×360.
* **The monitor's refresh rate, with a limit** (2.3). The output's mode
  had a fixed 60 Hz; it now has the rate of the screen the window is on,
  no higher than the setting `fpsCap` (30, 60, 90, 120, or 0 for none;
  `AndroidDisplay.refreshFor`), read when Android's screen is fixed, so
  from Android's next start. The limit did nothing at first: Qt's
  output kept a mode of its own beside ours, at the monitor's rate, and
  the hwcomposer took that one. `AndroidDisplay::setMode` now leaves
  ours the only mode (it clears the output's list, which is Qt's
  private API, and so only with the Qt it was built against). With a
  limit the window also sends Android's frame callbacks itself, on a
  timer at the limit (`pace()`), instead of with each of its own
  frames. Seen on hardware on 2026-12-03: 60 on a 165 Hz monitor.
* **A frame counter** (2.5). `FrameCounter` counts commits over a
  second (`QWaylandSurface::redraw`) for the app's surface and each
  surface under it, since Android's layers are subsurfaces, and shows
  the busiest one's count. With the setting `showFps` the rail has it
  in a cell at its foot (`fpsCell`: the number in the accent, "fps"
  beneath). It is what the app hands over, not what the desktop shows,
  and it runs while the tab shows, with or without the keyboard. Seen
  right on hardware against a page that measures itself (2026-12-03).
* Checked: `tst_androiddisplay` (the rate, the sizes), `tst_framecounter`
  (counting with a surface of no client), `tst_displaysettings.qml`.
* **The compatibility list** (2.9; `CompatList`,
  `frontend/data/compat/compat.json`, inside the binary). One entry per
  app, or per game under its regional packages: a name, the packages, a
  state (`works`, `issues`, `broken`, `unsupported`), a note, and what it
  was seen with (the translation layer, the graphics card, the day). A
  wrong file is refused whole. **Only what was seen goes in:** a test
  holds every entry that isn't `unsupported` to a day and a card. It
  has Honkai: Star Rail and Clash of Clans as working (the maintainer's
  runs, 2026-12-03), and PUBG Mobile and Call of Duty: Mobile as
  not supported: both detect that they aren't on a phone and ban
  accounts, and zx-player builds no way around that. In the window: a
  mark on the tile of an app with trouble (the note on hover),
  "Compatibility…" in the tile's menu, and, before an app that isn't
  supported is opened (by its tile or by `--launch`), a dialog with the
  note and "Open anyway", once per run of the window. Checked:
  `tst_compatlist`, `tst_apptile.qml`, `tst_appgrid.qml`; the dialog
  itself only by the window starting clean, offscreen.
* **"Waydroid isn't installed" names the command** (3.5;
  `InstallHints`). From `/etc/os-release` (`ID`, `ID_LIKE`) and whether
  the root is an image (`/run/ostree-booted`): `sudo pacman -S waydroid`
  on the Arch base, `sudo apt install waydroid` on Debian's and Ubuntu's
  (with a line about Waydroid's own repository where apt has none),
  `sudo dnf install waydroid` on Fedora's, `rpm-ostree install waydroid`
  on its image-based kinds, `ujust configure-waydroid` on Bazzite, and
  the old general sentence anywhere else, SteamOS included. Text only,
  and the one table by distribution there is (ROADMAP, "Support
  tiers"). The daemon's "it needs adb" names no package any more, since
  the package's name differs by system. Checked: `tst_installhints`,
  by os-release contents; only Arch's line was seen to be true.
* **Android's navigation bar and uninstalling** (2026-12-03, asked for
  by the maintainer). The Display section has a switch for Android's
  own navigation bar, shown with the capability `adb`. It takes at
  once, without "Apply" or the password: it is the setting
  `androidNavbar`, and `Main.qml` tells the daemon
  (`SetNavigationBar`) when it changes and each time Android comes
  up. Off, apps get the space and the rail's Back and Android home do
  its work. There is no Recents on the rail, since every app is a
  tab. (Its first form, a property set with the password, never took.) With the daemon's
  capability `adb`, "Uninstall" asks in a dialog of the window's
  (`removeDialog` in `Main.qml`) and the daemon removes without
  Android's dialog; without it nothing changed. Checked:
  `tst_displaysettings.qml`; uninstalling by the maintainer and the bar
  gone through `zxctl` on hardware (2026-12-03). **Not checked:** the
  switch itself in the installed window, `removeDialog` (the window's own
  file has no headless test), and `tst_e2e`'s uninstall step, which
  still expects Android's dialog and needs the window's first where
  adb is installed.
* **After the maintainer's tests** (2026-12-03). The changes panel
  had no place of its own and drew at the window's top left, over the
  tabs; it is now a small opaque strip at the bottom left, as a
  browser's status text, and says "Uninstalling …" where the daemon
  removes without Android's dialog. `--launch` was dropped twice over:
  QML made a second `WindowInstance` of its own (the type was
  default-constructible, so `create()` was never asked; it no longer
  is), and a request at startup came before the daemon had said
  Android's state (`Main.qml` now keeps it as `owedLaunch` until it
  has). The four light themes got deeper steps between window, page,
  card and control, and darker notes.
* **Themes** (job 5; `ThemeStore` in the style module,
  `AppearanceSettings.qml`, `docs/themes.md` for the file format).
  `Theme.qml` no longer holds colors: it reads them, the corner sizes
  and the font from `ThemeStore`, a C++ singleton of `ZxPlayer.Style`,
  so every view repaints when the theme changes. The durations and type
  sizes that were literals in the style and the views are `Theme`'s too
  (`textSmall`, `textTitle`, `durationShort`, `durationMedium`,
  `durationCycle`). A theme is a JSON file of our own roles, checked
  strictly on load (unknown keys and anything but `#rrggbb` refuse the
  file, with the reason shown in Appearance); nothing executable is ever
  read from a theme. Fifteen are built in (`style/themes`, in the binary
  at `:/themes`), each with a choice of accent; files in
  `~/.config/zx-player/themes` are listed and reloaded as they change;
  "System" follows Qt's palette (`ApplicationPaletteChange`);
  "Caelestia" follows `$XDG_STATE_HOME/caelestia/scheme.json` while it
  exists. The text on an accent is chosen per accent to keep a contrast
  of 3 or more, since light themes' accents differ a lot. The settings
  are `theme` and `accent`. Checked: `tst_themestore` (every built-in
  file loads and its text contrasts, the format's refusals, a custom
  directory changing under the store, a palette, a Caelestia file),
  `tst_appearancesettings.qml`, and the section rendered offscreen in
  dark and light themes. **Not checked:** on the visible desktop; System
  against qtengine or qt6ct changing live; Caelestia against the file
  Caelestia really writes (the shape was taken from its documentation,
  nothing of its code); the settings portal's colors for a build
  without the desktop's Qt plugins are not built.
* **GameMode while an app is open** (2.8, its first half; `GameMode`,
  `PerformanceSettings.qml`). With the setting `gameMode`, off unless
  asked for since it changes the machine's CPU governor, the window
  registers itself with Feral's GameMode
  (`com.feralinteractive.GameMode`, `RegisterGame` with its own pid, on
  the session bus, no root) while at least one Android window is open,
  and unregisters when the last closes or the window exits. Android's
  processes aren't the window's, so only what GameMode does machine-wide
  helps them. Without GameMode the switch is disabled and says so.
  Checked: `tst_gamemode` against a stand-in service on the private bus,
  `tst_performancesettings.qml`. **Against the real gamemoded**
  (1.8.2, 2026-12-05): a throwaway program with the window's `GameMode`
  class on the session bus, asked before, during and after. Before:
  `gamemoded -s` "gamemode is inactive", `ClientCount` 0, `QueryStatus`
  of the program's pid 0. Wanted: registered within the wait,
  "gamemode is active", `ClientCount` 1, `QueryStatus` 2 (registered).
  No longer wanted: inactive, 0, 0. Wanted again and the object
  destroyed (the window exiting): inactive, 0, 0. So the client is
  right as written. **What the try showed beside it:** gamemoded's log
  had `pkexec … cpugovctl set performance: Not authorized` (and the
  same for its `procsysctl`): GameMode's polkit rule lets only members
  of the group `gamemode` run its helpers, the policy's default is
  "no", and no password is ever asked, so for a user outside the group
  GameMode registers and changes nothing that needs root (its niceness
  and I/O priority steps are for the window's own process, not
  Android's). The maintainer's user isn't in the group. The row now
  says so where the group exists and the user isn't in it
  (`GameMode.lacksGroup`, from the user database; "may not be allowed",
  since a system can ship another rule). gamemoded, started by the
  try through D-Bus activation, was stopped again afterwards. **Not
  checked:** the governor really changing for a member of the group
  (this machine's is `performance` already), and GameMode with an
  Android app open. While Android is frozen for the background (next)
  the window isn't registered.
* **The background mode** (2.8, its second half, 2026-12-05;
  `BackgroundMode` in `src/backgroundmode.*`, `PerformanceSettings.qml`,
  the daemon's `SetBackground`). Settings, Performance, "Rest Android
  while this window isn't in use", the setting `backgroundMode`, off
  unless asked for.
  * **What "not in use" means.** The window is one window: Home, a tab
    per open Android app, Settings; Android runs only while it is open
    and draws only into it. With no app open Android already puts
    itself to sleep (integration doc §6.5), so the mode is for the
    other case: **an app is open in the window, and none of
    zx-player's windows is the active one** (`Application.state` isn't
    `ApplicationActive`: another program has the keyboard, or the
    window is minimized or hidden, which can't be active either).
    Focus and not "minimized", because a tiling desktop (the
    maintainer's Hyprland) never minimizes and tells a window on
    another workspace nothing; focus is the one thing every desktop
    says. The whole application and not the window, so the window's
    own file dialog doesn't count as leaving. What it costs: a game
    that is visible beside the window one types in is rested too.
    That is why it is off by default and why the row says "another
    window in use".
  * **The waits.** Muted after a minute, frozen after five, both
    counted from the moment the window stopped being in use; a return
    in between starts them over. A minute, so that answering a message
    costs no sound; five, so that a game one comes back to within a
    few minutes is still connected. They are the settings
    `backgroundMuteAfter` and `backgroundFreezeAfter`, in seconds, in
    the settings' file only; the row's text names whatever they are.
  * **Who does what.** The window decides when and asks the daemon
    (`SetBackground("muted")`, `("frozen")`, `("")`); the daemon mutes
    over adb, freezes, and refuses to freeze while something needs
    Android awake (api.md). Coming back asks for `""`, which unfreezes
    and then gives the volume back. `BackgroundMode` takes plain
    inputs from `Main.qml` (`enabled`, `used`, `eligible`: Android in
    this window, ready, at least one app window; `busy`: the window's
    change queue is active) and is otherwise a clock and one call at a
    time: it compares the level it wants with the daemon's
    `Background` property and asks for the difference.
  * **Never frozen in the middle of something.** The window doesn't
    ask for `frozen` while its own change queue runs (an install, a
    store, a removal), and the daemon answers `Busy` for those, for a
    launch and for an Android still starting, whoever asked; either
    way the window asks again 30 s later, and Android stays muted
    meanwhile.
  * **Never left that way.** Turning the setting off, the last app
    closing and using the window again each ask for `""`; a failed
    `""` is asked again every 2 s. Closing the window stops Android,
    and quitting any other way takes the window off the bus, on which
    the daemon ends the level; a volume it couldn't give back then is
    given back when Android next runs (integration doc §6.26). Opening
    an app ends the level in the daemon before the launch, and the
    window, if it still isn't in use, starts its wait over. A level
    the window didn't ask for (`zxctl background`) is left alone.
  * **Without adb** (no capability `adb`) nothing can be muted: the
    row's text leaves the muting out and a line under it says "Android
    can't be muted here: that needs adb (Android's platform tools). It
    is only frozen." A daemon without the capability `background`
    (0.4.1 and older): no row.
  * **Checked:** `tst_backgroundmode` against `MockDaemon` (muted then
    frozen and both undone on return, a short absence, off by default
    and turned off while away, only with an app open, without adb, a
    daemon without it, not while the window installs, a `Busy` daemon
    asked again, a return while a call runs, an undo that fails, a
    level the daemon ended, one set by hand, the daemon going),
    `tst_daemonclient` (the property), `tst_performancesettings.qml`
    (the row, its texts, no row). **Seen in a window,** headless,
    against the stand-in daemon on a private bus (2026-12-05), with
    the waits set to 5 and 12 s: the row in Settings with those
    numbers in its text; the switch writing `backgroundMode`; a Qt
    client on the window's own socket as an "Android app" in a tab
    (`ZX_FAKE_DISPLAY`, `tests/fakedaemon.cpp`); a second window in
    sway taking the focus, and on the bus `SetBackground("muted")` 5 s
    and `("frozen")` 12 s later, the row saying "Frozen now."; a click
    back into the window and `SetBackground("")`; away again to
    frozen, the app closed, and `""` again. **Not seen:** anything
    against Android, so every effect of those calls (integration doc
    §6.26 lists them); the switch turned off while away; what
    `Application.state` does on the maintainer's desktop (Hyprland)
    when the pointer only passes over another window, with a
    fullscreen app, and with a portal's file dialog, which is another
    program's window; a game's own view of five minutes frozen.

### Checks

* **Unit and QML tests:** `tst_imagesmodel` against `MockDaemon` (the
  installed images, the offer, a change followed to its end, a refused one,
  one already underway); `tst_imagessettings` (the rows, picking and
  applying, the update, another server, waydroid-nvidia's modes, the bar
  underway, the results, what can't be changed); the daemon's own tests.
* **On this machine,** read-only: the dev daemon on a private bus read the
  installed images (Android 13 with Google apps, up to date) and
  `ota.waydro.id`'s offer, and refused a bad type and waydroid-nvidia's
  modes. The page rendered offscreen in the desktop's style.
* **On the desktop** (2026-12-02, the maintainer): waydroid-nvidia's
  glibc-shim mode picked in the installed window's tab; its setup ran
  through `pkexec`, with the password dialog from the desktop's polkit
  agent, and Android then drew on the GPU.
* **Not checked yet:** a system image change, which downloads and replaces
  the installed images, and the password dialog for other update
  servers.
* **Network** (2026-12-02): `tst_networkmodel` (the options, a daemon
  without them, why it can't, blocking and unblocking, a dismissed dialog,
  a failure, a change from elsewhere) and `tst_networksettings` (the
  switch, asking then waiting, a dismissed dialog, a failure, where it
  can't); the dev daemon on a private bus reported this machine able to
  block QUIC, and the section rendered offscreen in the desktop's style in
  all five states. On the desktop, installed: the maintainer turned the
  switch on, the password dialog came up, and QUIC from inside Android was
  refused while TCP ran at 25 MB/s (integration doc §6.18).

## Resolved questions

Answered by the maintainer on 2026-11-30.

| Question | Decision |
|---|---|
| GPU info for the warning (`gpu` is only in `GetStatus`, filled in shortly after `Ready`) | A `Gpu` property with `PropertiesChanged`, an API addition (F5) |
| Listing wakes Android (each `ListApps` on a frozen container thaws it for the CLI call) | Accepted until F6, which lists from the launcher entries |
| Auto-start, as BlueStacks does | No: opening the window doesn't start Android. A setting may come later |
| Apps shown | Launcher apps by default, including the stock apps Waydroid hides from the desktop's app menu (Settings, Calculator, …); every package behind the "All packages" switch. As built |
| Look | The desktop's style (Stack), since the review on 2026-12-01 found Qt's default instead. First Fusion with the desktop's palette, instead of the proposed Material. After F7, a tidier window from an approved mockup: one top bar, a fuller Home, the control rail on the right, the current tab in a rounded outline (2026-12-01). A style of the window's own on 2026-12-03 ("The look"), with the current tab a filled pill |
| Android's screen size | Matches the window when Android starts, rather than a fixed 1280×720 (2026-12-01) |
| Android's own home screen | Not shown: zx-player's Home is the home screen, and Android's home key returns there (2026-12-01) |
| Launching while Android is off | A click starts Android, then launches the app (F6, with the list from the launcher entries) |
| Minimum Qt version | 6.8, the LTS, instead of the proposed 6.5, which leaves out Debian 12 and Ubuntu 24.04 (Qt 6.4) all the same |
| Packaging | `install.fish` builds and installs the frontend too, into `~/.local` (F5) |
