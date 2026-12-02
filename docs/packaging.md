# Packages and releases

zx-player ships as an Arch Linux package, built by GitHub Actions
(`.github/workflows/release.yml`) from a source tarball and published as a
GitHub release when a version tag is pushed:
`zx-player-<v>-1-x86_64.pkg.tar.gz` with its `PKGBUILD`, the source tarball
it was built from (`zx-player-<v>.tar.gz`, `git archive` of the tag), which
the PKGBUILD names as its source, and `SHA256SUMS` for every file.

**Arch only, for now** (decided 2026-12-03): until the project is more
mature, no other system is a target. Release 0.1.0 also had an AppImage, a
.deb (Debian 13) and an .rpm (Fedora); their build scripts are in the
history before this decision (`packaging/appimage`, `deb`, `rpm`).

## What the package installs

`packaging/build.sh` builds and installs, under `/usr`:

| Path | What |
|---|---|
| `bin/zx-player` | the window |
| `bin/zx-playerd`, `bin/zxctl` | the daemon and its command line (docs/api.md) |
| `lib/systemd/user/zx-playerd.service` | the daemon's user unit, `daemon/data/zx-playerd.service` with `ExecStart` in the prefix |
| `share/dbus-1/services/io.github.Azalea224.ZxPlayer.service` | D-Bus activation, through the unit |
| `share/applications/io.github.Azalea224.ZxPlayer.desktop`, `share/icons/hicolor/scalable/apps/io.github.Azalea224.ZxPlayer.svg` | the launcher entry and icon |
| `share/licenses/zx-player/LICENSE`, `share/doc/zx-player/README.md` | the license and the README |

**Qt's private API.** The window's viewporter (`frontend/src/viewporter.h`)
writes into Qt Wayland Compositor's private surface state, so the binary
is tied to the Qt it was built with: after a Qt update on Arch, rebuild
the package from its PKGBUILD. Arch's `qt6-base` and `qt6-wayland` carry
the private headers. The window's QML still isn't compiled ahead of time
in the package (`-DZX_QML_CACHEGEN=OFF`, frontend/CMakeLists.txt), which
keeps qmlcachegen's larger use of private API out of it; Qt compiles the
QML when the window first starts and caches it in
`~/.cache/zx-player/qmlcache`.

Android's GPU buffers (docs/frontend.md, GPU buffers) need Qt 6.12 or
newer, which Arch has.

What it needs at run time, besides Qt: Waydroid, curl (Settings, update
checks), polkit's pkexec (the password dialogs) and systemd's user
session; nftables for "Download apps over TCP" (integration doc §6.18).
Waydroid comes from the AUR (or waydroid-nvidia-bin, which provides it).

The package (`packaging/arch/PKGBUILD`) is a `pkg.tar.gz`, which pacman
installs like its default `.zst`. The repository's PKGBUILD has
`sha256sums=('SKIP')`; the release's has the tarball's checksum
(`packaging/arch/build.sh`). makepkg runs with `--nodeps`, as Waydroid
isn't in Arch's own repositories.

## Making a release

1. Set the version in every place that names it: `daemon/Cargo.toml` (then
   `cargo update -p zx-player-daemon` for `Cargo.lock`),
   `frontend/CMakeLists.txt`'s `project()`, `packaging/arch/PKGBUILD`'s
   `pkgver`, and a section in `CHANGELOG.md`, which becomes the release's
   notes. `packaging/version.sh` checks them, as the workflow does first.
2. Optionally run the workflow by hand (Actions, Release, Run workflow):
   it builds the package as an artifact without releasing anything.
3. Tag the commit with the bare version, `git tag -a 0.1.0 -m "zx-player
   0.1.0"` (`v0.1.0` works too), and push the tag. The workflow checks that
   the tag names the version, builds, and publishes the release.

## Building it by hand

From a source tarball (`git archive --prefix=zx-player-<v>/ -o
zx-player-<v>.tar.gz HEAD`), on Arch, with the build's needs installed
(the workflow lists them):

```fish
sh packaging/arch/build.sh zx-player-0.1.0.tar.gz dist
```
