# Changelog

Each version's section is its GitHub release's notes
(`.github/workflows/release.yml`, docs/packaging.md).

## 0.4.3 (2026-12-20)

Copy and paste between your computer and Android, and a service that
comes back when part of it has died.

* **The clipboard is shared with Android:** text copied on the computer
  can be pasted in Android's apps, and text copied in an app on the
  computer. Nothing is installed for it. It is text only, up to
  256 KiB, and Android gets what was copied elsewhere once the window
  is used again, not while it is in the background. It needs an
  Android image from March 2025 or newer, which keeps Android's
  clipboard in a way the window can reach.
* **Its switch:** Settings, Display, "Share the clipboard with
  Android", on unless you turn it off. While it is on, Android's apps
  can read what you last copied on the computer whenever the window is
  in use. Off, copying and pasting inside Android goes on as before.
* **The service is restarted when it can no longer tell windows of
  changes:** `zx-playerd` left with success when the part that sends
  its signals died, so systemd left it down and windows went stale. It
  now leaves with a failure, which its unit restarts it after. Android
  keeps running through that.

Seen on one machine (Arch, Hyprland, waydroid-nvidia 0.4.0): the
clipboard both ways and the switch in a headless window with Android,
and the clipboard on the desktop. Not proven yet: the switch on the
desktop; the clipboard in the AppImage, with another Android image or
on another desktop; the service's restart by systemd after a real
failure.

## 0.4.2 (2026-12-05)

Games that come as several files, Android's size and model without a
restart of everything, a rest for Android while its window isn't in
use, and an AppImage for systems other than Arch.

* **XAPK, APKS and APKM files install**, with their OBB data: "Install
  app…" and a file dropped on the window take them like an APK. It
  needs adb (`android-tools`). Splits for a processor Android doesn't
  have are left out.
* **Screen density changes at once:** Settings, Display, "Screen
  density", while Android runs and adb is there; without adb it is set
  with Apply as before. `zxctl adb density [<dpi>]`.
* **Device profile:** Settings, Display: the phone Android says it is
  (Pixel 7 Pro, Galaxy S23 Ultra, OnePlus 11, ROG Phone 7, or the
  image's own), for games that offer more on models they know. With
  Apply, from Android's next start.
* **Rest Android while this window isn't in use:** Settings,
  Performance, off unless you turn it on. With an app open and another
  window in use, Android is muted after a minute and frozen after five,
  and woken, then audible again, when you come back. Without adb it
  only freezes. `zxctl background [off|muted|frozen]`.
* **GameMode's row says when it can't do much:** GameMode registers
  without the group `gamemode`, but changes nothing that needs it.
* **An AppImage**, `zx-player-0.4.2-x86_64.AppImage`, for systems other
  than Arch: Qt 6.12 and zx-player's service inside, needing glibc 2.39
  and no libfuse2. The release carries it only when it started in a
  container of Ubuntu 24.04, Debian 13, Fedora 44 and Arch.
* For other programs: `GetDensity`, `SetDensity`, `SetBackground`, the
  property `Background`, the capability `background`, and `InstallApk`
  taking the bundles, see docs/api.md.

Seen on one machine (Arch, waydroid-nvidia in venus mode), in a
headless window and with `zxctl`: a five-APK XAPK with an OBB installed;
the density changed from Settings and read back; a device profile set
and read back as an ASUS ROG Phone 7, and the image's own again; Android
muted, frozen and woken by the window with shortened waits. The
AppImage's window ran an Android app there with software rendering.
Not proven yet: a game's sound and a game after five frozen minutes;
whether any game offers more for a device profile; the AppImage with
hardware rendering, with its own service against Android, and on any
desktop that isn't Arch's.

## 0.4.1 (2026-12-04)

App stores for Android without the Play Store.

* **F-Droid, Aurora Store and Obtainium with one button:** Settings,
  "App stores", on every image, and an offer at the top of Home while
  Android has neither the Play Store nor one of them. Android has to be
  running. Each store is downloaded from its own project over HTTPS and
  installed only if every signer it names has that project's published
  certificate; anything else is refused with the reason, and nothing is
  installed.
* From a terminal: `zxctl stores` lists them, `zxctl stores <id>`
  installs one.
* For other programs: `ListStores` and `InstallStore`, with the
  capability `stores`, see docs/api.md.

Seen on one machine, with Android running in the window: Obtainium by
`zxctl`, Aurora Store by the button in Settings, both opening
afterwards. Not proven yet: the offer on Home against a real Android
(the machine's image has the Play Store, so it was seen against a
stand-in only), and an image without Google apps.

## 0.4.0 (2026-12-04)

Mapped controls that stay on a game's buttons: seen in Honkai: Star
Rail at 2560 x 1440, windowed and fullscreen.

* **Android's screen is 16:9** whatever the window's shape, scaled to
  the window (Settings, Display, "Android's screen shape"). Games lay
  their buttons out for that shape, and some don't follow a change of
  it while they run. The window's own shape can still be picked; your
  controls then move with the screen's shape by the rule most games
  scale by, which is a guess.
* **Fixed resolutions by their size:** 1280 x 720, 1600 x 900,
  1920 x 1080, 2560 x 1440 and 3840 x 2160, kept whatever the window's
  size.
* **A floating window takes the screen's shape** after you resize it,
  so no bars are left (Settings, Display, on by default). Seen on
  Hyprland, where the window is resized through `hyprctl`; written
  for Sway, i3, niri and the stacking desktops and not seen there.
  Tiled, maximized and fullscreen windows are left alone.
* **After an update, the window says when its service is the old one**
  and offers to restart it, with both versions in Settings. A package
  update doesn't restart the running service, which showed the old
  version and hid new features.
* **Every finger drawn on Android's screen:** `zxctl adb touches-on`
  (and `touches-off`), to see where mapped controls really touch.
* **A wiki:** setup, Nvidia, ARM translation, controls, compatibility
  and troubleshooting, at
  <https://github.com/Azalea224/zx-player/wiki>.
* For other programs: the daemon's `Version` property and
  `SetShowTouches`, see docs/api.md.

The mouse and D-pad fix below was seen working in Honkai: Star Rail
after the release. Not proven yet: the floating window's fit on any
desktop but Hyprland, and anything on a machine but the one the games
were seen on.

### Bugs fixed

In 0.3.0:

* **Settings, Display: Apply never became active**, so the density and
  the display's reconnect couldn't be set from the window.
* **Moving or clicking the mouse lifted a held D-pad**, and the game
  then ignored the pad until its key was pressed again.
* **Mapped controls landed beside a game's buttons** after a resize or
  going fullscreen.
* **Settings sent updates to an AUR helper**, though the packages are
  in no repository, and called waydroid-nvidia's default driver mode
  the fastest, which its makers don't.

## 0.3.0 (2026-12-03)

The first release with games seen playing: Honkai: Star Rail and Clash
of Clans at 60 frames a second on an RTX 3090 Ti with waydroid-nvidia
(glibc-shim mode), Star Rail with libhoudini as the ARM translation.

* **Themes:** fifteen built in (Catppuccin, Rosé Pine, Gruvbox,
  Everforest, Nord, Tokyo Night, Dracula, Kanagawa), each with a choice
  of accent, a System theme that takes Qt's palette, one that follows
  Caelestia, and your own as JSON files (docs/themes.md).
* **Display settings:** how many pixels Android draws (the window's
  size, a share of it, or 720p to 1440p), a frame rate limit (30, 60,
  90, 120) under the monitor's own rate, a frame counter in the rail,
  Android's screen density, and Android's screen following the window
  after a resize. Following is off unless you turn it on, and with
  waydroid-nvidia it needs that driver's reconnect property, which
  nobody has tried with a game yet: without it the picture is scaled.
* **Android's navigation bar can be hidden** (Settings, Display), at
  once and without the password; the rail's Back and Android home do
  its work. Needs adb (`android-tools`).
* **Uninstalling without Android's dialog:** with adb installed, the
  window asks itself and the app is gone at once.
* **A compatibility list:** a mark on apps known to have trouble and a
  warning before one that isn't supported. PUBG Mobile and Call of Duty:
  Mobile are listed as not supported, since they ban accounts on
  anything but a phone.
* **One window:** starting zx-player again brings the open window
  forward, and `zx-player --launch <package>` opens an app in it.
* **GameMode** is asked for while an Android app is open, where it is
  installed.
* **Icons of its own** where the desktop has no icon theme, and "Waydroid
  isn't installed" names the command for your system.
* For other programs: the daemon has an adb channel of its own
  (`GetAdb`, `TestAdb`, `SetNavigationBar`) and Android's properties
  (`GetTuning`, `SetTuning`), see docs/api.md.

Not proven yet: the density and device profile settings on hardware,
and games on anything but the one machine above.

### Bugs fixed

In 0.2.0:

* **Honkai: Star Rail closed as it started** with libndk_translation,
  a known fault of that layer. It runs with libhoudini, and the
  compatibility list says so.
* **With waydroid-nvidia's venus mode Android didn't start** unless its
  helper service was already running; the daemon starts it.
* **Leaving fullscreen left the window maximized** in Hyprland.
* **The D-pad's finger jumped** to its edge and between directions,
  which felt clunky in games; it glides now, and stays down through a
  turn.
* **The install and uninstall progress drew over the tabs**; it is a
  small strip at the window's bottom left.
* **A banner shrank Android's screen** while it showed.
* **A second daemon took the first one's place** on the bus.
* **A missing curl or pkexec** was reported as something else.

Found and fixed between the releases, so never in one:

* The frame rate limit did nothing, and the counter read 0 without the
  keyboard's focus.
* The navigation bar's switch did nothing.
* `zx-player --launch` was dropped when Android was off.
* With following on and waydroid-nvidia, a smaller window showed only a
  part of Android's screen.
* The light themes had too little contrast between their shades.

## 0.2.0 (2026-12-03)

* **A look of its own.** The window no longer looks like plain Qt: dark
  Catppuccin Mocha surfaces in layers, one green accent, rounded cards and
  pill tabs, in Rubik where it is installed (`ttf-rubik-vf`).
  `QT_QUICK_CONTROLS_STYLE=org.kde.desktop` brings the desktop's controls
  back.
* **ARM apps, from Settings:** most Android games are built only for ARM.
  Settings can now download and install a translation layer
  (libndk_translation, or libhoudini), which also makes app stores list
  those apps as compatible. The layers are proprietary and are downloaded
  on request, checked against a checksum. New, and not yet proven with a
  game on hardware.
* **Control presets** in the controls editor: ready-made layouts to start
  from (pan with WASD, a stick with action buttons, twin-stick, a tap row,
  swipes on the arrow keys), and starting layouts for thirteen well-known
  games. They are starting points to adjust, not the games' own button
  places.
* **Updates:** Settings says when a newer zx-player is out and how to get
  it, and the top bar says when Qt was upgraded under a package built for
  another Qt.
* **Packages:** Arch only for now, as `zx-player`, `zx-player-git` and
  `zx-player-bin`; the release is rebuilt when Arch's Qt changes.

### Bugs fixed

In 0.1.0:

* **A second app ended Android's display** with waydroid-nvidia: for a
  moment its compositor asks for a viewport larger than its buffer, and
  Qt ended the connection for it. The window now has a viewporter of its
  own that lets that pass.
* **An app sometimes got no window** when it was clicked while Android
  was off, or right after Android's boot: a launch in the first moments
  after the boot was lost (3 of 7 boots in testing). Android now gets
  2.5 s after its boot before the app is started.
* **A click on an app right after Stop waited for nothing:** in the
  moment the state said stopped but Stop hadn't answered yet, Android
  wasn't started and the app stayed "starting" for three minutes.
* **The Google app's overlay window got a tab of its own**, named
  `GoogleDiscoverWindow#…`, on images with Google apps. Android's
  windows that are no app's get no tab now.
* **With and Without Google apps were two buttons that touched** in
  Settings, with nothing showing which one was picked. They are one
  sliding picker now.

Found and fixed between the releases, so never in one:

* The window crashed every time it closed, after the second app's fix:
  it deleted a viewporter that Qt deletes itself.
* The list of translation layers cut its text off.
* Clash of Clans' control preset was a quick try of the mapper, not a
  layout made for the game; it starts from the pan template like the
  others.

## 0.1.0 (2026-12-02)

The first release: an Android app manager for Linux, built on Waydroid.

* **Android in a window of its own.** Android draws in zx-player's window,
  with each Android app in a tab. Mouse clicks and drags become taps and
  swipes, the keyboard types into Android, and a rail beside it has Back,
  Android's home, volume, screenshot and fullscreen. Android's GPU
  buffers (dmabufs) go straight to the window.
* **Button mapping:** keys of your keyboard as taps on Android's screen,
  for games.
* **Your apps:** a grid of Android's apps, also while Android is off, to
  launch, install from an APK (a file dialog, or drag and drop) and remove.
* **Android's images, from Settings:** Android's version and its updates,
  with or without Google apps, other update servers, and on Nvidia cards
  waydroid-nvidia's GPU drivers, once it is installed.
* **Download apps over TCP**, from Settings: Play Store downloads crawl
  over QUIC inside Waydroid, and this makes Android's apps use TCP.
* **zx-playerd and zxctl:** the daemon that does the work on the session
  bus, which the window talks to, and its command line.

Packages: an AppImage, a .deb for Debian 13 (Ubuntu 25.04 or newer should
work too), an .rpm for Fedora, and an Arch package with its PKGBUILD. All need Waydroid
installed; the AppImage brings its own Qt, and the others need Qt 6.8 or
newer from the distribution.
