# zx-player

BlueStacks-style Android manager for Linux, built on Waydroid.

## Install

zx-player needs [Waydroid](https://waydro.id) set up first. Then take the
package for your system from the
[releases](https://github.com/Azalea224/zx-player/releases):

| System | Package | Install |
|---|---|---|
| Arch Linux | `zx-player-*-x86_64.pkg.tar.gz` (or its `PKGBUILD`) | `sudo pacman -U zx-player-*.pkg.tar.gz` |
| Debian 13 (Ubuntu 25.04 or newer should work too) | `zx-player_*_amd64.deb` | `sudo apt install ./zx-player_*_amd64.deb` |
| Fedora | `zx-player-*.x86_64.rpm` | `sudo dnf install ./zx-player-*.rpm` |
| Anything else | `zx-player-*-x86_64.AppImage` | `chmod +x` it and run it |

On Arch, Waydroid comes from the AUR; on Debian and Ubuntu, from
[Waydroid's repository](https://docs.waydro.id/usage/install-on-desktops).
The packages start zx-player's service on demand; the AppImage runs it
while its window is open. From the source tree, `./install.fish` installs
both for your user instead. How the packages are made:
[docs/packaging.md](docs/packaging.md).

## License

zx-player is free software under the GNU General Public License, version 3
or (at your option) any later version. See [LICENSE](LICENSE).
