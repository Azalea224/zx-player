
zx-player sits on top of Waydroid, so the first question is always
**whose problem is it?**

| What goes wrong | Look to |
|---|---|
| Android doesn't start at all, has no network, the kernel lacks binder | Waydroid: its [troubleshooting](https://docs.waydro.id/debugging/troubleshooting), [known issues](https://docs.waydro.id/debugging/known-issues) and [networking](https://docs.waydro.id/debugging/networking-issues) pages, and the [Arch Wiki](https://wiki.archlinux.org/title/Waydroid#Troubleshooting) |
| Nvidia: the setup refuses your driver, a black screen in one driver mode | waydroid-nvidia: its [troubleshooting page](https://github.com/Shiro836/waydroid-nvidia/blob/main/docs/troubleshooting.md), and [Nvidia](Nvidia) |
| An ARM game closes as it starts | The translation layer: [ARM translation](ARM-translation) |
| The window, tabs, key mapping, Settings | zx-player: this page, then [its issues](https://github.com/Azalea224/zx-player/issues) |

## Looking at what is going on

```fish
zxctl status
```

shows Android's state as zx-player's service sees it.

```fish
journalctl --user -u zx-waydroid-session -f
```

follows the log of Android's session (Waydroid's own output), and

```fish
journalctl --user -u zx-playerd -f
```

the service's. If Android also fails when started with plain Waydroid,
without zx-player, the problem is below zx-player.

## Installing and updating

### After an update, Settings shows the old version or new features are missing

The old service is still running: a package update doesn't restart it.
0.4.0 and later show a banner with **Restart the service** when that
happens. Otherwise close the window, then:

```fish
systemctl --user daemon-reload; and systemctl --user restart zx-playerd
```

or log out and in. See [[Installation]], "After an update".

### "zx-player service not available"

The window can't reach its service. Start it by hand and look at why it
stopped:

```fish
systemctl --user start zx-playerd
```

```fish
systemctl --user status zx-playerd
```

Right after installing from source, log out and in once so the session
knows the service.

### "Qt version mismatch" in the top bar

Qt was upgraded and zx-player was built for the older one. Rebuild
`zx-player` or `zx-player-git`, or install the release's rebuilt package
for `zx-player-bin` ([[Installation]], "After a Qt update"). Until then,
with waydroid-nvidia, opening a second app can end Android's display.

### "Waydroid is not installed" or "Waydroid is not set up"

See [[Waydroid setup|Waydroid-setup]]. "Not set up" means it is
installed but `sudo waydroid init` has not run yet.

## Starting Android

### Android doesn't start after an Nvidia driver update

With waydroid-nvidia, run `sudo waydroid-nvidia-setup` again after
every driver update; Waydroid refuses to start until then. If the setup
refuses your driver, see the next entry.

### waydroid-nvidia-setup refuses `--mode glibc-shim`

Seen with waydroid-nvidia 0.2.0 on Nvidia driver 620.85.02 (620.73.04
is accepted). That mode also needs the driver's 32-bit libraries
(`lib32-nvidia-utils`). waydroid-nvidia 0.2.0's default mode refuses
driver 620 as well; 0.3.0 and newer know it. So update waydroid-nvidia
and use its default mode:

```fish
sudo waydroid-nvidia-setup --mode nvidia-prolapse
```

With a driver newer than waydroid-nvidia knows, try `--mode venus`: it
worked on 620.85.02 when the other two modes were refused.

See [[Nvidia]], "Driver limits".

### Android doesn't start in waydroid-nvidia's venus mode

zx-player 0.2.0 didn't start the helper service that mode needs. Update
to 0.3.0 or newer.

### "Software rendering" in the top bar, and everything is slow

Android is drawing on the CPU. On an Nvidia card that is what stock
Waydroid does: see [[Nvidia]].

### "Android is idle"

Not a fault. Android suspends itself a minute after its last app
window closes, and wakes when you open an app.

### An app I clicked never opened

Fixed in 0.2.0: a launch in the first moments after Android's boot could
be lost. If it still happens on a current version, click the app again
and please report it.

## Apps and games

### A game closes as soon as it starts

- Most games are ARM-only and need a translation layer:
  [[ARM translation|ARM-translation]].
- With one installed, try the other. Honkai: Star Rail closes at start
  with libndk_translation and runs with libhoudini.
- Check [[Compatibility]].

### A game shows a black screen

Seen once with Clash of Clans in waydroid-nvidia's `venus` mode; the
game played in `glibc-shim` mode. If your driver allows another mode,
try it ([[Nvidia]]).

### A store won't install from Settings or Home

Android has to be running: start it, then press the store's button
again. The message at the bottom left says what went wrong otherwise:

- **"the download from … failed":** the store's site couldn't be
  reached. Try again later, or download its APK yourself and use
  **Install app** (**Install APK** up to 0.4.1).
- **"isn't signed with …'s own certificate":** the file that came back
  is not the one the project publishes, so zx-player didn't install it.
  Don't install it by hand either; try again later, and report it if it
  keeps happening.
- **"it needs curl":** install `curl` and restart zx-player's service.

### The Play Store doesn't list a game, or says the device isn't compatible

Install a translation layer, then clear the Play Store's data in
Android's settings: stores remember the device as they first saw it.

### The Play Store won't sign in: "device isn't Play Protect certified"

The device has to be registered with Google:
[[Waydroid setup|Waydroid-setup]], step 4.

### Play Store downloads are very slow

Turn on Settings, Network, **Download apps over TCP**
([[Waydroid setup|Waydroid-setup]], step 5).

### Android has no network

Once, on the test machine, Android came up without a network right
after a switch of translation layer; stopping and starting Android
cured it. If it keeps happening, it is Waydroid's network: see its
[networking page](https://docs.waydro.id/debugging/networking-issues)
and the Arch Wiki's
["No internet connection"](https://wiki.archlinux.org/title/Waydroid#No_internet_connection).

### Uninstalling opens Android's own dialog

Without adb, zx-player has to remove apps through Android's uninstall
dialog, which appears inside whichever app is open. Install
`android-tools` and zx-player asks you itself, and the app is gone at
once.

### Opening a second app made every tab disappear

With waydroid-nvidia on zx-player 0.1.0: fixed in 0.2.0. On a current
version it can only come back with a "Qt version mismatch" (above).

### Installing an APK fails on an image with Google apps

Google is introducing a check that blocks apps from developers it
hasn't verified, unless you opt out in Android's settings. It is
reported to apply everywhere from January 2027. It was not active on
the test machine, so how it shows up in zx-player is not known yet; if
an APK install fails with a hint about Play Protect, this may be why.

## Display and controls

### Mapped controls land beside the game's buttons after resizing or going fullscreen

The game's buttons moved when Android's screen changed shape, or the
game didn't follow the change at all (Honkai: Star Rail doesn't).

- On 0.4.0 and later: keep Settings, Display, "Android's screen
  shape" at 16:9, and for the steadiest result pick a fixed resolution.
- On 0.3.0: place the controls at the window size you play at, and keep
  that size while the game runs.

To see where the mapped touches land, run `zxctl adb touches-on`
(0.4.0 and later, needs `android-tools`; `touches-off` ends it).

See [[Controls]], "Display settings that matter for games".

### There are black bars beside or above Android's picture

Android's screen is 16:9 by default (since 0.4.0), and a tiled,
maximized or fullscreen window of another shape shows bars. A floating
window closes them by itself with Settings, Display, "Fit a floating
window to Android's screen", seen working on Hyprland only so far. To
fill any window instead, set the screen's shape to the window's
([[Controls]], "Android's screen shape").

### Android's picture is scaled or blurry after resizing the window

By default Android keeps the size it started with and the picture is
scaled. Either stop and start Android at the window size you want, pick
a resolution in Settings, Display, or turn on "Android's screen follows
the window" (with waydroid-nvidia that also needs "Reconnect the display
on a new size").

### The picture went black after a resize

Seen twice on the test machine with a game, while Android itself was
still drawing; not reproduced since, and no cure is known short of
stopping and starting Android. If you can make it happen on purpose,
please report how.

### Settings, Display: the Apply button never becomes active

A fault in 0.3.0: the density and "Reconnect the display on a new size"
can't be applied from the window. It is fixed in 0.4.0. On 0.3.0, use the command line instead; it stops
Android and asks for your password:

```fish
zxctl tuning set --reconnect on
```

```fish
zxctl tuning set --density 240
```

### The D-pad stops working when I move or click the mouse

A fault in 0.3.0, fixed in 0.4.0 (seen in Honkai: Star Rail). On
0.3.0, press the D-pad key again.

### A game ignores a held D-pad key after a loading screen

Honkai: Star Rail does this by itself. Press the key again.

### The rail's Back button does nothing

On the Android 13 image, Back does nothing on an app's first screen.
Close the app with its tab's close button.

### The navigation bar switch is greyed out in Settings

It needs adb: install `android-tools`.

### The window's font looks different from the screenshots

The window is designed in the Rubik font; install `ttf-rubik-vf` (AUR).

## Still stuck?

Open an issue at <https://github.com/Azalea224/zx-player/issues> with
zx-player's version, your distribution, graphics card and driver, what
you did and what happened, and the relevant part of the two logs above.
Reports are taken for Arch-based systems.
