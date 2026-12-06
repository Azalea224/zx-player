
**Waydroid has no GPU support for Nvidia cards.** With stock Waydroid on
an Nvidia card, Android draws everything on the CPU: usable for simple
apps, far too slow for games. zx-player says so with a "Software
rendering" mark in its top bar.

Hardware rendering on Nvidia comes from a separate project,
**[waydroid-nvidia](https://github.com/Shiro836/waydroid-nvidia)**. It
is not part of zx-player or of Waydroid, and zx-player never installs
it. Its README is the place for installation, supported cards and
drivers, and its own known issues; this page only summarises what
matters when using it with zx-player.

## Installing waydroid-nvidia

Follow
[its README](https://github.com/Shiro836/waydroid-nvidia#install). In
short, on Arch it is the AUR package
[`waydroid-nvidia-bin`](https://aur.archlinux.org/packages/waydroid-nvidia-bin),
which replaces the `waydroid` package (and satisfies zx-player's
dependency on it), followed by its setup tool, `waydroid-nvidia-setup`,
run as root. Its README also lists what it requires of the system
(among other things `nvidia-drm.modeset=1` and a Wayland desktop on the
Nvidia card) and says it supports only the official Android 13 image.

Two things from its instructions that are easy to miss:

- **Run `sudo waydroid-nvidia-setup` again after every update of the
  Nvidia driver or of waydroid-nvidia itself.** After a driver update
  Waydroid refuses to start until you do.
- A brand-new Nvidia driver may be refused until waydroid-nvidia's next
  release knows it. See "Driver limits" below.

## The three modes

waydroid-nvidia can drive the card in three ways. zx-player shows them
in Settings, **Graphics driver**, once waydroid-nvidia is installed:

| waydroid-nvidia's mode | In zx-player's Settings | What it is, in short |
|---|---|---|
| `nvidia-prolapse` (its default) | NVK inside Android | waydroid-nvidia's own open-source driver, running inside Android. Described upstream as the one to pick in almost every case: it has video decoding and supports the most driver versions |
| `glibc-shim` | Nvidia's own driver | Your system's Nvidia driver, run inside Android through compatibility libraries. Upstream: needs driver 550 or newer and the driver's 32-bit libraries (on Arch, `lib32-nvidia-utils`); the setup tests your driver first and refuses one it can't run |
| `venus` | Through the desktop's driver | Android's Vulkan calls are passed to the driver on the desktop. Described upstream as the slowest, and as needing the open kernel module |
| (none) | Waydroid's own | Stock Waydroid's vendor image: draws on the CPU on Nvidia cards |

The fuller description of each, and which cards and drivers each
supports, is in
[waydroid-nvidia's README](https://github.com/Shiro836/waydroid-nvidia#driver-modes).

Picking a mode in Settings and pressing Apply runs
`waydroid-nvidia-setup` for you. It stops Android and asks for your
password. The same from a terminal:

```fish
sudo waydroid-nvidia-setup --mode glibc-shim
```

(or `--mode venus`, `--mode nvidia-prolapse`). There is also a switch
for "Android's own OpenGL ES driver instead of ANGLE"
(waydroid-nvidia's `--native-gl`); it has not been tried with zx-player.

## Driver limits seen so far

**Update waydroid-nvidia first.** Since its 0.3.0 (2026-12-05) the
default mode, `nvidia-prolapse`, knows Nvidia's drivers 620 and 621: its
release notes list 580.196.11, 595.112.13, 620.70.06, 620.70.10,
620.73.04, 620.85.02 and 621.73.03. On the test machine (Arch, RTX
3090 Ti, driver 620.85.02) the setup of waydroid-nvidia 0.4.0 accepted
`--mode nvidia-prolapse` on 2026-12-06, and Android started in it in
zx-player's window: Calculator and Android's Settings drew and took
clicks, a second app opened beside the first, and the picture followed
a resize of the window. Android reports the driver as NVK 26.2.5
through ANGLE. No game has been played in that mode with zx-player
yet.

What zx-player's own testing and one user's report recorded:

| Nvidia driver | waydroid-nvidia | `nvidia-prolapse` | `glibc-shim` | `venus` |
|---|---|---|---|---|
| 620.73.04 (Arch, RTX 3090 Ti) | 0.2.0 | Refused: 0.2.0 doesn't know driver 620 ([issue 41](https://github.com/Shiro836/waydroid-nvidia/issues/41), fixed in 0.3.0) | Works; both tested games play at 60 fps | Starts; see the notes below |
| 620.85.02 (reported from CachyOS) | 0.2.0 | Refused, as above | Refused: 0.2.0's compatibility library lacks a function this driver needs (`sched_getscheduler`) | Works |
| 620.85.02 (Arch, RTX 3090 Ti) | 0.4.0 | Works with Android's own apps; no game tried yet | Not tried again | Not tried again (it worked with 0.2.0) |

So on driver 620 or 621: update waydroid-nvidia and use its default
mode. If the setup still refuses your driver version, the driver is
newer than the release: try `venus`, which worked on 620.85.02 when
the other two were refused. These limits are waydroid-nvidia's: its
[releases](https://github.com/Shiro836/waydroid-nvidia/releases) and
[issues](https://github.com/Shiro836/waydroid-nvidia/issues) say where
they stand.

Notes on `venus` from the test machine, with waydroid-nvidia 0.2.0:

- Android didn't start in venus mode with zx-player 0.2.0, because the
  mode needs a helper service (`wd-venus.service`) that nothing had
  started. zx-player 0.3.0 starts it.
- Clash of Clans showed a black screen once in venus mode, and played in
  `glibc-shim`. The cause was not looked into, and may not be venus
  itself.
- Honkai: Star Rail drew its title screen in venus mode (25 fps while it
  downloaded its data) but was not played further there.

## What zx-player does on top

- Shows how Android is drawing (the mark in the top bar, and Settings).
- Switches modes from Settings, through waydroid-nvidia's own setup
  tool.
- Runs the setup again after a change of Android's system image from
  Settings, because initialising Waydroid puts stock Waydroid's vendor
  image back.
- Starts venus mode's helper service when needed.
- Works around a fault where opening a second app ended Android's
  display with waydroid-nvidia (fixed in 0.2.0). That workaround only
  holds while zx-player matches the installed Qt: see
  [[Installation]], "After a Qt update".

## Resizing the window

With waydroid-nvidia, Android keeps the screen size it started with
unless one of its driver's properties is set. In Settings, Display,
that is **Reconnect the display on a new size**, shown where
waydroid-nvidia is installed; "Android's screen follows the window"
needs it. waydroid-nvidia does not promise it works on every Android
image: if the picture freezes after a resize, turn it off again. On the
test machine it is on and Android's screen follows the window.

In 0.3.0 the Apply button for it never became active; that is fixed in
0.4.0. See [[Controls]] for the display settings, and
[[Troubleshooting]] for the way around.

## Where to report what

- Setup refuses your driver, Android doesn't start after a driver
  update, a black screen or wrong rendering in one mode but not another:
  **[waydroid-nvidia's issues](https://github.com/Shiro836/waydroid-nvidia/issues)**,
  with what its
  [troubleshooting page](https://github.com/Shiro836/waydroid-nvidia/blob/main/docs/troubleshooting.md)
  asks for.
- zx-player's Settings can't switch modes, or the window misbehaves
  while Android itself is fine:
  [zx-player's issues](https://github.com/Azalea224/zx-player/issues).
