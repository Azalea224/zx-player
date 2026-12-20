
zx-player is a BlueStacks-style Android app manager for Linux: one window
with your Android apps in a grid, each open app in a tab, keys mapped to
taps for games, and Android's settings that matter in one place.

**It is not an emulator.** zx-player is a product layer on top of
[Waydroid](https://waydro.id), which runs a real Android system in a
container on your Linux kernel. What that means in practice:

| Part | Who provides it |
|---|---|
| The window, the app grid, tabs, key mapping, Settings | zx-player |
| The Android container and how it starts | [Waydroid](https://github.com/waydroid/waydroid) |
| The Android image (LineageOS, with or without Google apps) | Waydroid's update servers |
| GPU drivers for Nvidia cards inside Android | [waydroid-nvidia](https://github.com/Shiro836/waydroid-nvidia), a separate project |
| Running ARM apps on an x86 processor (libhoudini, libndk_translation) | Intel's and Google's proprietary layers, downloaded on request |

So when an app doesn't run, the cause is often below zx-player. These
pages say which project to look to, and link to its own documentation
rather than repeat it.

## What it needs

- **An Arch-based Linux system.** zx-player is made, tested and packaged
  on Arch Linux only. Elsewhere it can be built from source, untested
  (see [[Installation]]).
- **Waydroid, installed and initialised**, on a kernel with binder
  (see [[Waydroid setup|Waydroid-setup]]).
- **A Wayland desktop** and systemd's user session.
- polkit (`pkexec`, for the password dialogs) and curl.
- Optional: `android-tools` (adb: uninstalling without Android's dialog,
  hiding Android's navigation bar, and since 0.4.2
  XAPK, APKS and APKM files), `nftables` (faster Play Store
  downloads), `python-pyclip` with `wl-clipboard` (the clipboard between
  the desktop and Android), `gamemode`, the Rubik font (`ttf-rubik-vf`).
- **On an Nvidia card:** waydroid-nvidia, or Android draws on the CPU
  (see [[Nvidia]]).

## Pages

- [[Installation]]: the Arch packages, building from source, updating.
- [[Waydroid setup|Waydroid-setup]]: installing and initialising
  Waydroid, binder, Google apps, Play Store registration.
- [[Nvidia]]: hardware rendering with waydroid-nvidia, its modes and
  driver limits.
- [[ARM translation|ARM-translation]]: libhoudini and libndk, for apps
  built only for ARM.
- [[Controls]]: key mapping, the editor, the mouse, and the display
  settings that matter for games.
- [[Compatibility]]: what has been seen running, what isn't supported,
  and how to report a result.
- [[Troubleshooting]]: known problems and what to do about them.
- [[FAQ]]

## Where things stand

The newest release is 0.4.2 (5 December 2026). It is young software,
tested on one machine: Arch Linux, Hyprland, an RTX 3090 Ti with
waydroid-nvidia, Waydroid 1.6.3 with the Android 13 image. Where these
pages say something has not been seen on hardware, that is meant
literally.

zx-player is free software under the GPL, version 3 or later. Source,
releases and issues: <https://github.com/Azalea224/zx-player>.
