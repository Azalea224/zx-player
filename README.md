# zx-player

BlueStacks-style Android manager for Linux, built on Waydroid.

## Install

zx-player needs [Waydroid](https://waydro.id) set up first (on Arch, from
the `extra` repository). It is made and tested on Arch Linux, and packaged for Arch
only; on anything else, [build it from source](#build-from-source). From the
[releases](https://github.com/Azalea224/zx-player/releases), take
`zx-player-*-x86_64.pkg.tar.gz` and install it with `sudo pacman -U
zx-player-*.pkg.tar.gz`, or build it yourself with `makepkg -si` from one
of the PKGBUILDs:

| Package | Builds | PKGBUILD |
|---|---|---|
| `zx-player` | the release, from its source | the release's `PKGBUILD` |
| `zx-player-git` | the newest commit | `packaging/arch/zx-player-git/PKGBUILD` |
| `zx-player-bin` | nothing: the release's own build | the release's `zx-player-bin.PKGBUILD` |

They aren't in the AUR yet. The window uses Qt's private API, so rebuild
`zx-player` or `zx-player-git` after a Qt update (pacman reminds you); the
release's build is rebuilt for Arch's Qt by itself. Settings tells you
when a newer zx-player is out.

Setting up Waydroid, Nvidia cards, ARM translation, key mapping, which
apps work and what to do when something doesn't: the
[wiki](https://github.com/Azalea224/zx-player/wiki).

The package starts zx-player's service on demand. How the package is
made: [docs/packaging.md](docs/packaging.md).

## Build from source

This is how zx-player gets onto a system that isn't Arch. It is tested on
Arch only: elsewhere it should work where the requirements are met, and
nobody has tried it for you.

What the system needs:

| | |
|---|---|
| To run | Waydroid, initialized, on a kernel with binder; a Wayland desktop; systemd's user session; polkit (`pkexec`); curl |
| To build | Rust 1.80 or newer with cargo; CMake 3.21 or newer and a C++ compiler; ninja if you have it |
| Qt | 6.8 or newer: Base, Declarative and Wayland Compositor, **with their private headers**, and Qt SVG to run. Tested with 6.12 only, and how Android draws with the GPU was built on 6.12 |
| Optional | `adb` (android-tools), nftables, the Rubik font |

Qt decides where this works. Debian 13, Ubuntu 26.04 and Fedora 43 and
newer have a new enough one; Ubuntu 24.04 and Linux Mint 22 (Qt 6.4)
don't. The packages, as far as we know them:

| System | Packages |
|---|---|
| Arch | `cargo cmake ninja qt6-base qt6-declarative qt6-wayland qt6-svg` |
| Debian, Ubuntu (not tried) | `cargo cmake ninja-build g++ qt6-base-dev qt6-base-private-dev qt6-declarative-dev qt6-declarative-private-dev qt6-wayland-dev qt6-wayland-private-dev qt6-svg-plugins` |
| Fedora (not tried) | `cargo cmake ninja-build gcc-c++ qt6-qtbase-devel qt6-qtbase-private-devel qt6-qtdeclarative-devel qt6-qtwayland-devel qt6-qtsvg` |

Then, from the source tree (a release's tarball or a clone):

```sh
packaging/build.sh build /usr/local
```

```sh
sudo packaging/build.sh install / /usr/local
```

```sh
systemctl --user daemon-reload
```

That puts `zx-player`, `zx-playerd` and `zxctl` in `/usr/local/bin`, with
the service's unit, its D-Bus activation file, the launcher entry and the
icon under `/usr/local`. Log out and in once so the session bus sees the
service, then start zx-player from the launcher. The window is tied to
the Qt it was built with: after the system updates Qt, build and install
again.

To install for your user only, without `sudo`, the tree has
`./install.fish` (it needs the fish shell; `--uninstall` removes it
again).

## License

zx-player is free software under the GNU General Public License, version 3
or (at your option) any later version. See [LICENSE](LICENSE).
