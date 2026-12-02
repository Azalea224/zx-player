# zx-player

BlueStacks-style Android manager for Linux, built on Waydroid.

## Install

zx-player needs [Waydroid](https://waydro.id) set up first (on Arch, from
the AUR). For now it is packaged for Arch Linux only: take
`zx-player-*-x86_64.pkg.tar.gz` (or its `PKGBUILD`) from the
[releases](https://github.com/Azalea224/zx-player/releases) and install it
with `sudo pacman -U zx-player-*.pkg.tar.gz`. Rebuild it from the
`PKGBUILD` after a Qt update: the window uses Qt's private API.

The package starts zx-player's service on demand. From the source tree,
`./install.fish` installs both for your user instead. How the package is
made: [docs/packaging.md](docs/packaging.md).

## License

zx-player is free software under the GNU General Public License, version 3
or (at your option) any later version. See [LICENSE](LICENSE).
