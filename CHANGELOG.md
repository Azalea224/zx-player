# Changelog

Each version's section is its GitHub release's notes
(`.github/workflows/release.yml`, docs/packaging.md).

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
