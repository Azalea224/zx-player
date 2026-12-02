# Changelog

Each version's section is its GitHub release's notes
(`.github/workflows/release.yml`, docs/packaging.md).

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
