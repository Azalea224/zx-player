# zx-player

BlueStacks-style Android manager for Linux, built on Waydroid.

## Install

zx-player needs [Waydroid](https://waydro.id) set up first (on Arch, from
the AUR). For now it is packaged for Arch Linux only. From the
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

The package starts zx-player's service on demand. From the source tree,
`./install.fish` installs both for your user instead. How the package is
made: [docs/packaging.md](docs/packaging.md).

## License

zx-player is free software under the GNU General Public License, version 3
or (at your option) any later version. See [LICENSE](LICENSE).
