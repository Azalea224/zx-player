
### Is zx-player an emulator?

No. Nothing is emulated: [Waydroid](https://waydro.id) runs a real
Android system in a container on your own Linux kernel, and zx-player
is the window and the manager on top of it. The one place translation
happens is for apps built only for ARM processors, and that layer is
not zx-player's either ([[ARM translation|ARM-translation]]).

### Then what does zx-player do that Waydroid doesn't?

It gives Android one window with your apps in a grid and each open app
in a tab, turns mouse and keys into touches with per-app key mapping,
and puts in Settings what otherwise takes a terminal: Android's images
and updates, Google apps or not, waydroid-nvidia's driver modes, a
translation layer, resolution and frame rate, faster Play downloads.
It also installs and removes apps, and lists them while Android is off.

### Where does Android come from? Does zx-player ship it?

No. The Android image (LineageOS, currently Android 13) is downloaded
by Waydroid from Waydroid's servers. zx-player's Settings only ask
Waydroid to do that.

### Which Linux systems are supported?

Arch Linux and systems based on it. That is the only base the
maintainer can test, so it is the only one supported and packaged. It
can be built from source elsewhere ([[Installation]]), without support.
SteamOS is planned to join once its stable kernel has binder; other
systems get one AppImage, in releases from 0.4.2 on when it passed its
automated start (see the README), and nothing else. It has only been
started in containers and on Arch, never on another system's desktop.

### Is it in the AUR?

Not yet. The PKGBUILDs come with each release ([[Installation]]).

### Does it work on X11?

Untested. Waydroid needs Wayland; zx-player's window is itself the
Wayland compositor Android draws on, so it might run in an X11 session,
but nobody has tried, and it is not supported.

### Do I need an Nvidia card? Does it work on Intel or AMD?

You don't need Nvidia. Waydroid has its own GPU drivers for Intel and
AMD graphics and none for Nvidia, which is why Nvidia needs the extra
project waydroid-nvidia ([[Nvidia]]). zx-player has only been tested on
an Nvidia card so far, so results from Intel and AMD machines are
welcome ([[Compatibility]]).

### Why doesn't my game show up in the Play Store, or start?

Most games are built for ARM only. Install a translation layer
([[ARM translation|ARM-translation]]), and if the store still hides the
game, clear the store's data in Android's settings.

### Can I play PUBG Mobile or Call of Duty: Mobile?

They are listed as not supported: both detect that they aren't on a
phone and ban accounts for it. zx-player warns before opening them and
builds no way around the detection ([[Compatibility]]).

### Will zx-player hide that it isn't a phone, or pass integrity checks?

No. Apps that refuse to run outside a certified phone (some banking
apps, some games) are outside what zx-player tries to do.

### Does closing the window stop Android?

Yes. It asks first while apps are open. Android's apps and data stay,
and the app grid works while Android is off: clicking an app starts
Android and opens it.

### Where is my data?

Android's apps and data belong to Waydroid and live under
`~/.local/share/waydroid`. zx-player's own files are small: its
settings, themes and control profiles in `~/.config/zx-player`, and
what it downloaded or compiled in `~/.cache/zx-player`. Uninstalling
zx-player removes none of them.

### Can I still use Waydroid on its own?

Yes. zx-player doesn't change how Waydroid is installed, and changes
Waydroid's configuration only when you ask it to in Settings (the
images, the graphics driver, a translation layer, the density and the
like).

### There is no Play Store. Where do I get apps?

The image without Google apps (Vanilla) has no store at all. Since
0.4.1, zx-player can add one for you: Settings, **App
stores**, or the offer at the top of Home, with Android running.

- **F-Droid:** free and open source apps.
- **Aurora Store:** the Play Store's apps without a Google account. It
  is an unofficial client, and paid apps and some games that check for
  Google services won't work through it.
- **Obtainium:** installs and updates apps straight from their
  projects' release pages.

Each is downloaded from its own project (f-droid.org, auroraoss.com,
Obtainium's GitHub releases) and installed only if it is signed with
that project's certificate. After that the store keeps itself up to
date. If you want the Play Store itself, switch to the image with
Google apps in Settings, **Android** ([[Waydroid setup|Waydroid-setup]]).

### How do I install an app that isn't in a store?

**Install app** on Home (**Install APK** up to 0.4.1), or drag the
file onto the window.

Since 0.4.2 that also takes apps that come as several
APKs in one file: `.xapk`, `.apks` and `.apkm`, with the game data
(OBB) an XAPK may carry. These are installed over adb, so they need
`android-tools` installed; without it the message at the bottom left
says so, and plain `.apk` files still install. Not taken: `.apks` sets
made by Google's bundletool, and old, encrypted `.apkm` files. Up to
0.4.1 only single `.apk` files install.

### Can I use a gamepad?

Not yet. Key mapping is keyboard and mouse for now ([[Controls]]).

### What do I do after updating zx-player?

Restart its service, or log out and in. 0.4.0 and later show a
banner with **Restart the service** when the service is older than the
window; otherwise close the window and run:

```fish
systemctl --user daemon-reload; and systemctl --user restart zx-playerd
```

([[Installation]], "After an update".)

### How do I open one app from a launcher or a script?

```fish
zx-player --launch com.example.app
```

It starts Android if needed and opens the app in the window, reusing
the window that is already open.

### Is there a command line?

`zxctl`, installed with zx-player: `zxctl status`, `start`, `stop`,
`apps`, `launch <package>`, `install <apk>`, `remove <package>`,
`watch`, `images`, `network`, `translation`, `adb`, `tuning`, `update`.
`zxctl` with no arguments lists them with their options.

### How do I report that an app works or doesn't?

See [[Compatibility]], "Reporting a result".

### What licence is it under?

The GNU General Public License, version 3 or later. Waydroid is GPL-3.0
as well. The translation layers are proprietary and are not distributed
with zx-player; waydroid-nvidia is a separate project under its own
licence.
