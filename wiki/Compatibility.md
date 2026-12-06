
Whether an Android app runs depends mostly on what is underneath
zx-player: Waydroid's Android image, the graphics driver, and for
ARM-only apps the translation layer. This page lists **only what has
actually been seen**, with the machine it was seen on. It is the same
list zx-player carries inside it and shows as marks on app tiles.

**Everything not listed here is untested**, not broken. The list is
short because the project is young and has one test machine.

## Apps and games

| App | State | Translation layer | Seen on | Checked | Notes |
|---|---|---|---|---|---|
| **Honkai: Star Rail** (`com.HoYoverse.hkrpgoversea`) | Works | **libhoudini** (required) | RTX 3090 Ti, waydroid-nvidia in `glibc-shim` mode | 2026-12-03 | 60 fps, the game's maximum. With libndk_translation it closes as it starts. After a loading screen the game may ignore a held D-pad key until it is pressed again |
| **Clash of Clans** (`com.supercell.clashofclans`) | Works | none needed | RTX 3090 Ti, waydroid-nvidia in `glibc-shim` mode | 2026-12-03 | 60 fps. With waydroid-nvidia's `venus` mode its screen stayed black once; `glibc-shim` is fine |
| **PUBG Mobile** (all regional versions) | **Not supported** | | | | Bans accounts: see below |
| **Call of Duty: Mobile** (all regional versions) | **Not supported** | | | | Bans accounts: see below |

Both were played by the maintainer on Arch Linux with Waydroid 1.6.3
and the Android 13 image with Google apps, at the time of zx-player
0.3.0: Honkai: Star Rail with mapped keys (see [[Controls]]), Clash of
Clans with the mouse as a finger.

### Not supported: games that ban

PUBG Mobile and Call of Duty: Mobile detect that they aren't running on
a phone and **ban accounts** for it. zx-player builds no way around
that and won't. Before opening one, zx-player warns you and lets you
open it anyway; don't play either here with an account you care about.

Other competitive games with anti-cheat may behave the same way. None
has been tested, so none is listed, but treat them with the same
caution.

## Setups

What zx-player itself has been run on:

| | Tested | Not tested |
|---|---|---|
| System | Arch Linux; a user's report from CachyOS | Everything else. Other Arch-based systems should behave like Arch |
| Desktop | Hyprland (Wayland) | Other Wayland desktops; X11 sessions |
| Graphics | Nvidia RTX 3090 Ti with waydroid-nvidia 0.2.0: `glibc-shim` (games play), `venus` (starts; see [[Nvidia]]). Stock Waydroid on Nvidia: software rendering, apps run slowly | **Intel and AMD graphics** with Waydroid's own drivers; other Nvidia cards; waydroid-nvidia's default mode, `nvidia-prolapse` with a game (with waydroid-nvidia 0.4.0 on driver 620.85.02 Android's own apps draw in it); waydroid-nvidia 0.3.0 and newer in any mode |
| Android | Waydroid 1.6.3, Android 13 (LineageOS 20) with Google apps | The image without Google apps in daily use; other Android versions from third-party servers |
| Translation | libhoudini (Honkai: Star Rail) | libndk_translation with a game that works on it |

Intel and AMD graphics are where Waydroid itself works best, since it
has drivers for them; they are untested here only because the one test
machine has an Nvidia card.

## Reporting a result

Results from other machines are what this list needs most, working or
not. Open an issue at
<https://github.com/Azalea224/zx-player/issues> with:

- the app's name and its package name (shown by `zxctl apps`);
- what happened: plays fine, plays with problems (which), closes at
  start, black screen, and so on, and the frame rate if it is a game
  (Settings, Display, "Show frames per second");
- zx-player's version (`zx-player --version`) and your distribution;
- the graphics card and driver version, and with waydroid-nvidia its
  version and mode;
- the translation layer installed, if any (`zxctl translation`);
- the Android image: with or without Google apps;
- the date you tried it.

An entry goes into the list only with a card and a date, so those
matter. Reports are taken for Arch-based systems; on anything else
zx-player may work, but it isn't supported.

If a game fails in the same way with plain Waydroid, outside zx-player,
the report belongs with
[Waydroid](https://github.com/waydroid/waydroid/issues), or with
[waydroid-nvidia](https://github.com/Shiro836/waydroid-nvidia/issues)
when it depends on the driver mode.
