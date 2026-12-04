# Packages and releases

zx-player ships as Arch Linux packages, built by GitHub Actions
(`.github/workflows/release.yml`) from a source tarball and published as a
GitHub release when a version tag is pushed. The release carries:

| File | What |
|---|---|
| `zx-player-<v>-<rel>-x86_64.pkg.tar.gz` | the package, built on Arch as of that day |
| `PKGBUILD` | `zx-player`: builds the release from its source tarball |
| `zx-player-bin.PKGBUILD` | `zx-player-bin`: installs that very package's files, with its checksum |
| `QT_VERSION` | the Qt the package was built with |
| `zx-player-<v>.tar.gz` | the source (`git archive` of the tag), which `PKGBUILD` names |
| `SHA256SUMS` | for every file |

`zx-player-git` (`packaging/arch/zx-player-git/PKGBUILD`) builds the
newest commit and isn't part of a release. The three conflict with each
other, and `-git` and `-bin` provide `zx-player`. **None is in the AUR
yet:** publishing them there (one AUR repository each, with the PKGBUILD
and its `.SRCINFO`) waits until the project is more mature, and takes
the maintainer's AUR account. For `zx-player-bin` that means pushing the
release's `zx-player-bin.PKGBUILD` again after each rebuild (below).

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
is only right with the Qt it was built with. Arch's `qt6-base` and
`qt6-wayland` carry the private headers. What happens when Arch's Qt
moves on:

* **The window notices** (`AndroidDisplay::qtMismatch`): with another Qt
  than the one built with, it leaves Qt's own viewporter in place and
  shows "Qt version mismatch" in its top bar. Nothing reads private
  state then, but a second app can end Android's display again with
  waydroid-nvidia (integration doc §7, 2026-12-03) until the rebuild.
* **pacman says so:** the packages install
  `/usr/share/libalpm/hooks/zx-player-qt.hook`
  (`packaging/arch/zx-player-qt.hook`), which prints "Qt was updated:
  rebuild zx-player…" after an upgrade of `qt6-base`, `qt6-declarative`
  or `qt6-wayland`. AUR helpers don't rebuild a package because one of
  its dependencies changed, so that is the user's to do (`paru -S
  --rebuild zx-player`).
* **The release's build is rebuilt** (`.github/workflows/rebuild.yml`,
  daily and by hand): when Arch's `qt6-wayland` is no longer the
  release's `QT_VERSION`, it builds the release's source again with the
  next `pkgrel` and adds the package, `zx-player-bin.PKGBUILD` and
  `QT_VERSION` to the release, with their checksums. A release without
  `QT_VERSION` (0.1.0) is left alone.
* **No exact Qt dependency.** `zx-player-bin` could depend on
  `qt6-wayland=<QT_VERSION>` so that pacman holds Qt back, but then every
  system upgrade with a new Qt fails until the rebuild is in the AUR.
  The window's own check makes the mismatch harmless instead; the
  PKGBUILD's comment says how to turn the pin on.

The window's QML still isn't compiled ahead of time in the packages
(`-DZX_QML_CACHEGEN=OFF`, frontend/CMakeLists.txt), which keeps
qmlcachegen's larger use of private API out of them; Qt compiles the QML
when the window first starts and caches it in
`~/.cache/zx-player/qmlcache`.

**Updates.** Settings has a zx-player section that asks GitHub for the
newest release (`CheckUpdate`, docs/api.md) and says how to get it,
by how this zx-player was installed: the pacman package's name and the
release's page to take it or its PKGBUILD from, the release's page for an AppImage, or the source tree and
`install.fish`. Nothing updates itself yet: an updater is meant for
AppImages, once there are any again.

Android's GPU buffers (docs/frontend.md, GPU buffers) need Qt 6.12 or
newer, which Arch has.

What it needs at run time, besides Qt (with Qt SVG, `qt6-svg`, for every
icon; no icon theme, since the window carries its own for where none is
installed): Waydroid, curl (Settings, update
checks), polkit's pkexec (the password dialogs) and systemd's user
session; nftables for "Download apps over TCP" (integration doc §6.18).
Waydroid is in Arch's `extra` repository (or waydroid-nvidia-bin, from the
AUR, which provides it).

The package (`packaging/arch/PKGBUILD`) is a `pkg.tar.gz`, which pacman
installs like its default `.zst`. The repository's PKGBUILD has
`sha256sums=('SKIP')`; the release's has the tarball's checksum
(`packaging/arch/build.sh`). makepkg runs with `--nodeps`: the build's
needs are installed beforehand, and the run-time ones, Waydroid among
them, aren't needed to build. (The flag dates from when Waydroid was
only in the AUR.)

## Making a release

1. Set the version in every place that names it: `daemon/Cargo.toml` (then
   `cargo update -p zx-player-daemon` for `Cargo.lock`),
   `frontend/CMakeLists.txt`'s `project()`, `packaging/arch/PKGBUILD`'s
   `pkgver` and `packaging/arch/zx-player-bin/PKGBUILD`'s, and a section
   in `CHANGELOG.md`, which becomes the release's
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

A third argument is the `pkgrel`, for a rebuild. `dist/` then has what
the release carries, except the source tarball and `SHA256SUMS`.
