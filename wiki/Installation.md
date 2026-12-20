
zx-player is packaged for **Arch Linux and systems based on it** only.
Set up Waydroid first: see [[Waydroid setup|Waydroid-setup]]. The
packages depend on `waydroid`, which `waydroid-nvidia-bin` also provides
(see [[Nvidia]]).

Shell commands on these pages are written for fish; the ones here work
the same in bash.

## The three packages

None of them is in the AUR yet. Each is a PKGBUILD you build with
`makepkg`, or the ready-made package from the
[releases page](https://github.com/Azalea224/zx-player/releases).

| Package | What it is | When to pick it |
|---|---|---|
| `zx-player-bin` | The release's own build, installed as it is | You want the release without compiling |
| `zx-player` | The release, built on your machine from its source | You prefer to build it yourself |
| `zx-player-git` | The newest commit, built on your machine | You want fixes that aren't released yet |

The three conflict with each other, so install one.

### The ready-made package

From the [newest release](https://github.com/Azalea224/zx-player/releases),
download `zx-player-<version>-<n>-x86_64.pkg.tar.gz`, then:

```fish
sudo pacman -U zx-player-*-x86_64.pkg.tar.gz
```

### `zx-player-bin`

Download `zx-player-bin.PKGBUILD` from the release into an empty folder,
then in that folder:

```fish
makepkg -si -p zx-player-bin.PKGBUILD
```

### `zx-player`

Download `PKGBUILD` from the release into an empty folder, then in that
folder:

```fish
makepkg -si
```

### `zx-player-git`

```fish
git clone https://github.com/Azalea224/zx-player.git
```

```fish
cd zx-player/packaging/arch/zx-player-git
```

```fish
makepkg -si
```

### Optional packages

| Package | What for |
|---|---|
| [`android-tools`](https://archlinux.org/packages/extra/x86_64/android-tools/) | adb: uninstalling apps without Android's own dialog, hiding Android's navigation bar, and since 0.4.2 installing XAPK, APKS and APKM files, changing the screen density at once and muting Android while the window isn't in use |
| [`nftables`](https://archlinux.org/packages/extra/x86_64/nftables/) | "Download apps over TCP" in Settings (Waydroid needs it anyway) |
| [`python-pyclip`](https://archlinux.org/packages/extra/any/python-pyclip/) and [`wl-clipboard`](https://archlinux.org/packages/extra/x86_64/wl-clipboard/) | The clipboard between the desktop and Android: Waydroid's own clipboard service starts only with pyclip, which copies and pastes with wl-clipboard on Wayland. Restart Android after installing them |
| [`gamemode`](https://archlinux.org/packages/extra/x86_64/gamemode/) | "GameMode while an app is open" in Settings (GameMode changes the processor's settings only for users in the group `gamemode`) |
| [`ttf-rubik-vf`](https://aur.archlinux.org/packages/ttf-rubik-vf) (AUR) | The font the window is designed in |

## Starting it

Open **zx-player** from your app launcher. Its background service,
`zx-playerd`, starts by itself when the window needs it; nothing has to
be enabled.

The first time, press the power button in the top bar (**Start
Android**). Starting takes a few seconds, and about a minute the first
time; then your apps appear on Home. If the window says Waydroid is not
installed or not set up instead, see [[Waydroid setup|Waydroid-setup]].

`zx-player --launch <package>` opens one app directly, in the window
that is already open if there is one.

## After an update: restart the service

**A package update does not restart the running service.** pacman
replaces the files, but the old `zx-playerd` keeps running until it is
restarted, so a new window can end up talking to an old service: new
tabs in Settings, an old version number, new features missing. After
updating zx-player, either log out and in, or close zx-player's window
(so Android is stopped cleanly) and run:

```fish
systemctl --user daemon-reload; and systemctl --user restart zx-playerd
```

The `daemon-reload` is there because an update can change the service's
unit file.

0.4.0 and later notice the mismatch themselves and show a
banner with **Restart the service**. That button leaves Android
running, so the window needn't be closed for it.

To see what is installed and running, the window's version is

```fish
zx-player --version
```

and the running service's is the `current` line of

```fish
zxctl update
```

Settings, at the bottom ("zx-player"), shows both versions when they
differ, and says when a newer release is out. Nothing updates itself.
A `zx-player-git` build calls itself by the last release's version;
`pacman -Q zx-player-git` tells such builds apart.

## After a Qt update: rebuild

The window uses Qt's private API, so a build only fits the Qt version it
was built with.

- **`zx-player` and `zx-player-git`:** rebuild after `qt6-base`,
  `qt6-declarative` or `qt6-wayland` is upgraded. pacman prints a
  reminder when that happens. Nothing rebuilds on its own; run
  `makepkg -si` again in the PKGBUILD's folder.
- **`zx-player-bin` and the ready-made package:** the release's build is
  rebuilt automatically when Arch's Qt changes. Take the newer package
  or `zx-player-bin.PKGBUILD` from the same release and install it
  again.

Until then the window still works, with a "Qt version mismatch" mark in
its top bar. With waydroid-nvidia, opening a second app can end
Android's display in that state (see [[Troubleshooting]]).

## Building from source

For a user-only install without `sudo`, the source tree has
`install.fish`. It needs the fish shell, and to build: Rust 1.80 or
newer with cargo, CMake 3.21 or newer with a C++ compiler, and Qt 6.8 or
newer with Qt Wayland Compositor and its private headers. On Arch:

```fish
sudo pacman -S --needed cargo cmake ninja qt6-base qt6-declarative qt6-wayland qt6-svg
```

Then, in a clone of the repository or an unpacked release tarball:

```fish
./install.fish
```

It puts `zx-playerd` and `zxctl` in `~/.cargo/bin`, the window in
`~/.local/bin`, and the launcher entry, the service's unit and its D-Bus
file in your home folder. Running it again updates everything and
restarts the service for you. To remove it all:

```fish
./install.fish --uninstall
```

A system-wide install from source, into `/usr/local`, is described in
the repository's
[README](https://github.com/Azalea224/zx-player#build-from-source). That
is also the only way onto a system that isn't Arch-based. It should work
where Qt 6.8 or newer with its private headers is available, but nobody
has tried it for you, and no reports are taken for other systems. For
installing Waydroid itself there, see
[Waydroid's install instructions](https://docs.waydro.id/usage/install-on-desktops).

## Uninstalling

```fish
sudo pacman -R zx-player
```

(or `zx-player-bin`, `zx-player-git`). Android, its apps and Waydroid
itself are left alone: they belong to Waydroid.
