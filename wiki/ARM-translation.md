
Most Android games are built only for ARM processors, the kind in
phones. Waydroid's Android is an x86_64 system: on its own it can't run
ARM-only apps, and app stores don't even list them as compatible. A
**translation layer** (a "native bridge") lets Android run ARM code on
an x86 processor, and tells Android's package manager and the stores
that ARM apps are welcome.

There are two:

| Layer | From | Download |
|---|---|---|
| **libhoudini** | Intel | about 75 MB |
| **libndk_translation** ("libndk") | Google, from ChromeOS | about 18 MB |

**Both are proprietary software, and neither comes from zx-player or
from Waydroid.** zx-player ships neither. When you ask for one, it
downloads the archive from the GitHub repositories that the community
tool [waydroid_script](https://github.com/casualsnek/waydroid_script)
also uses
([libhoudini](https://github.com/supremegamers/vendor_intel_proprietary_houdini),
[libndk_translation](https://github.com/supremegamers/vendor_google_proprietary_ndk_translation-prebuilt)),
checks it against a fixed checksum, and installs it into Waydroid's
overlay. zx-player doesn't check the layers beyond that checksum, and
can't fix what goes wrong inside them.

## Installing one

In Settings, **ARM apps**:

1. Pick a layer. The one zx-player recommends for your processor is
   marked "recommended here": libhoudini on Intel processors,
   libndk_translation otherwise.
2. Read the line above the button: it says how much is downloaded and
   from where. Nothing is downloaded before you click.
3. **Download and install.** Android is stopped, the archive is
   downloaded and checked, and you are asked for your password once.
4. Start Android again. ARM apps run from Android's next start.

**Switch to it** and **Remove** work the same way. Switching removes the
other layer's files first, so only one is ever installed.

From a terminal, the same thing:

```fish
zxctl translation
```

shows what is installed, and

```fish
zxctl translation libhoudini
```

installs one (`libndk` for the other, `remove` to take it out).

## Which one?

Start with the recommended one, and switch if a game misbehaves. What is
known:

- **Honkai: Star Rail needs libhoudini.** With libndk_translation it
  closes as it starts, a fault inside that layer that Waydroid's own
  issue tracker knows
  ([2081](https://github.com/waydroid/waydroid/issues/2081),
  [2091](https://github.com/waydroid/waydroid/issues/2091)). With
  libhoudini it plays at 60 fps on the test machine.
- No other ARM game has been tried yet. See [[Compatibility]], and
  please report what you find.

## Good to know

- **Android 13 only.** The archives were checked for Waydroid's
  Android 13 image, the one its servers offer. On another Android
  version the section says so and offers nothing.
- **A store still hides ARM apps?** Stores remember the device they
  first saw. Clear the store's data in Android's settings so it reads the
  device again.
- **A layer installed with waydroid_script** is recognised too, and can
  be removed or replaced from Settings.
- **If the install fails after the password**, run the install or the
  removal again: each starts by clearing out every layer's files.
  Dismissing the password dialog changes nothing.
- **Android without a network, once:** on the first start after a switch
  to libhoudini, Android on the test machine came up with no network.
  Stopping and starting it cured that, and it didn't come back. The
  cause isn't known.
- It needs `curl`, `sha256sum`, `bsdtar` and polkit's `pkexec`, all of
  which a normal Arch install has. Where something is missing, the
  section says what.

## How far it has been tested

libhoudini was installed with `zxctl translation libhoudini` on one
machine and runs Honkai: Star Rail there (waydroid-nvidia, `glibc-shim`
mode). The **Download and install** button in Settings, an install of
libndk_translation through zx-player, and whether the Play Store offers
ARM apps without its data being cleared, have not been confirmed on
hardware.
