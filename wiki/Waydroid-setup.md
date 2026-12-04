
zx-player does not contain Android. It drives
[Waydroid](https://waydro.id), which must be installed and initialised
before zx-player can do anything. Waydroid, its Android images and its
kernel requirements are documented by their own projects, and those
documents are the ones to follow:

- **[Arch Wiki: Waydroid](https://wiki.archlinux.org/title/Waydroid)**:
  the reference for Arch-based systems, from kernel modules to
  troubleshooting.
- **[Waydroid's documentation](https://docs.waydro.id)**:
  [install instructions](https://docs.waydro.id/usage/install-on-desktops)
  for every system, and its FAQ and debugging pages.
- **[Waydroid on GitHub](https://github.com/waydroid)**: the source and
  the [issue tracker](https://github.com/waydroid/waydroid/issues).

Below is a short summary of each step, where to read the details, and
what zx-player adds.

## 1. A kernel with binder

Android needs the kernel's binder driver. According to the Arch Wiki,
Arch's `linux` and `linux-zen` kernels include it (as `rust_binder`);
for another kernel there is the DKMS module
[`binder_linux-dkms`](https://aur.archlinux.org/packages/binder_linux-dkms)
in the AUR. Details and module options:
[Arch Wiki, "Kernel modules"](https://wiki.archlinux.org/title/Waydroid#Kernel_modules).

zx-player is developed on Arch's stock kernel with the Rust binder
driver. If Android misbehaves right after a kernel update, check
[Waydroid's issues](https://github.com/waydroid/waydroid/issues) before
zx-player's.

## 2. Install Waydroid

Waydroid is in Arch's `extra` repository:

```fish
sudo pacman -S waydroid
```

On an Nvidia card you will want `waydroid-nvidia-bin` from the AUR
instead, which replaces this package: read [[Nvidia]] first.

Details:
[Arch Wiki, "Installation"](https://wiki.archlinux.org/title/Waydroid#Installation).
For other distributions, see
[Waydroid's install instructions](https://docs.waydro.id/usage/install-on-desktops);
zx-player has nothing of its own to add there.

## 3. Initialise it: pick an Android image

Initialising downloads Android's system and vendor images from
Waydroid's servers. There are two kinds of system image:

- **Vanilla:** plain LineageOS, without Google's apps. Apps come from
  APK files or stores such as F-Droid, which zx-player can install for
  you (Settings, **App stores**, from the version after 0.4.0; see the
  [[FAQ]]).
- **GApps:** with the Play Store and Google services. Needed by apps
  that depend on Google services, and it requires registering the device
  with Google (step 4).

```fish
sudo waydroid init
```

or, with Google apps:

```fish
sudo waydroid init -s GAPPS
```

Details:
[Arch Wiki, "Installation"](https://wiki.archlinux.org/title/Waydroid#Installation).
Until this is done, zx-player's window says "Waydroid is not set up".
Waydroid's own servers offer one Android version at the moment:
Android 13 (LineageOS 20). That is the version zx-player is tested
with, and the only one its ARM translation and waydroid-nvidia support.

You do **not** need to start a Waydroid session yourself, enable
`waydroid-container.service`, enable its desktop integration or open
its full-screen UI: zx-player starts and stops Android, and shows it in
its own window. Starting Android brings the container service up by
itself.

### What zx-player adds: Settings, Android

Once Waydroid is initialised, the gear in zx-player's top bar opens
Settings, whose **Android** section manages the images through
Waydroid's own initialiser:

- the installed Android version and build, with **Check for updates**
  and **Update**;
- **Google apps:** Without or With, to switch between the vanilla and
  the GApps image later. Your apps and data stay; going to Without
  stops apps that need Google services from working;
- **Update server:** Waydroid's own, or another one for other Android
  versions (Waydroid then asks for your password, since it can't vouch
  for a third-party server).

Applying a change downloads the images and stops Android while it
switches. Reading the installed images and checking for updates has
been tested on hardware; **an actual switch or update of the system
image from Settings, and the password dialog for other servers, have
not been tried on hardware yet.** If one fails, `sudo waydroid init -f
-s GAPPS` (or without `-s GAPPS`) does the same from a terminal. With
waydroid-nvidia, run its setup again afterwards (see [[Nvidia]]).

## 4. Play Store: register the device

A GApps image starts with a notice that the device isn't Play Protect
certified, and the Play Store won't sign in until the device's ID is
registered with your Google account at
<https://www.google.com/android/uncertified>. How to read the ID and
register it:
[Waydroid's "Google Play Certification"](https://docs.waydro.id/faq/google-play-certification),
also in the
[Arch Wiki](https://wiki.archlinux.org/title/Waydroid#This_device_isn%27t_Play_Protect_certified).
Registration can take some minutes to take effect, and Android has to
be restarted afterwards (Stop and Start in zx-player's top bar).

zx-player has no part in this: it is between Waydroid's image and
Google.

## 5. Faster Play Store downloads

Play Store downloads can crawl inside Waydroid (measured during
zx-player's development: about 64 KiB/s per file over QUIC, on a line
that carried 24 MB/s). Settings, **Network**, **Download apps over
TCP** blocks QUIC for Android only, so its apps fall back to TCP; Play
then downloaded at 5.6 to 8 MB/s on the same line. It needs `nftables`
and asks for your password, and it stays on across reboots until you
turn it off. That the rule is put back after a reboot has not been
checked yet.

## Next

- An Nvidia card: [[Nvidia]].
- Games that are built only for ARM (most of them):
  [[ARM translation|ARM-translation]].
- When Waydroid itself misbehaves: Waydroid's
  [troubleshooting](https://docs.waydro.id/debugging/troubleshooting) and
  [known issues](https://docs.waydro.id/debugging/known-issues), and the
  Arch Wiki's
  [troubleshooting section](https://wiki.archlinux.org/title/Waydroid#Troubleshooting).
