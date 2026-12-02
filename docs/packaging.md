# Packages and releases

zx-player ships as four packages, built by GitHub Actions
(`.github/workflows/release.yml`) from one source tarball and published
as a GitHub release when a version tag is pushed:

| Package | Built on | Runs on | Qt |
|---|---|---|---|
| `zx-player-<v>-x86_64.AppImage` | Ubuntu 22.04, with Qt 6.12.1 from Qt's own binaries (aqtinstall) | glibc 2.35 or newer | its own |
| `zx-player_<v>-1_amd64.deb` | Debian 13 (trixie) | Debian 13; Ubuntu 25.04 or newer should work too (not tried) | the distribution's, 6.8 or newer |
| `zx-player-<v>-1.fc<n>.x86_64.rpm` | Fedora's latest release | that Fedora release or newer | the distribution's |
| `zx-player-<v>-1-x86_64.pkg.tar.gz`, with its `PKGBUILD` | Arch Linux | Arch Linux | the distribution's |

The release also carries the source tarball the packages were built from
(`zx-player-<v>.tar.gz`, `git archive` of the tag), which the PKGBUILD and
the spec name as their source, and `SHA256SUMS` for every file.

## What each package installs

`packaging/build.sh` builds and installs the same files for every format,
under `/usr` (the AppImage's `usr/` inside it):

| Path | What |
|---|---|
| `bin/zx-player` | the window |
| `bin/zx-playerd`, `bin/zxctl` | the daemon and its command line (docs/api.md) |
| `lib/systemd/user/zx-playerd.service` | the daemon's user unit, `daemon/data/zx-playerd.service` with `ExecStart` in the prefix |
| `share/dbus-1/services/io.github.Azalea224.ZxPlayer.service` | D-Bus activation, through the unit |
| `share/applications/io.github.Azalea224.ZxPlayer.desktop`, `share/icons/hicolor/scalable/apps/io.github.Azalea224.ZxPlayer.svg` | the launcher entry and icon |
| `share/licenses/zx-player/LICENSE`, `share/doc/zx-player/README.md` | moved where Debian (`copyright`) and Fedora (`%license`, `%doc`) keep them |

The window's QML isn't compiled ahead of time in the packages
(`-DZX_QML_CACHEGEN=OFF`, frontend/CMakeLists.txt): qmlcachegen's C++ calls
Qt's private API, which ties a binary to the exact Qt it was built with.
Debian said so outright (`qt6-declarative-private-abi (= 6.8.2)` in the
first .deb's `Depends`), and the Arch and Fedora packages would have broken
at their distribution's next Qt update. Qt compiles the QML when the window
first starts instead, and caches it in `~/.cache/zx-player/qmlcache`. The
packages' binaries then use only Qt's public API: none of its
`Qt_6_PRIVATE_API` symbols.

Android's GPU buffers (docs/frontend.md, GPU buffers) need Qt 6.12 or
newer, whose Qt Wayland Compositor first has the `linux-dmabuf-v1`
integration the window asks for. The Arch package (Arch's Qt 6.12) and the
AppImage (its own 6.12.1) have it; the .deb (Debian 13's Qt 6.8.2) and the
.rpm (Fedora 45's 6.11.2) don't yet, so there Android's frames are copied
through shared memory each frame instead: it works, but costs speed where
Android draws with the GPU.

What they need at run time, besides Qt: Waydroid, curl (Settings, update
checks), polkit's pkexec (the password dialogs) and systemd's user
session; nftables for "Download apps over TCP" (integration doc §6.18).
Waydroid comes from the AUR on Arch (or waydroid-nvidia-bin, which provides
it), from Fedora's own repositories, and from Waydroid's repository
(`repo.waydro.id`) on Debian and Ubuntu, which don't carry it.

* **Arch** (`packaging/arch/PKGBUILD`): `pkg.tar.gz`, which pacman installs
  like its default `.zst`. The repository's PKGBUILD has `sha256sums=('SKIP')`;
  the release's has the tarball's checksum (`packaging/arch/build.sh`).
  makepkg runs with `--nodeps`, as Waydroid isn't in Arch's own
  repositories.
* **Debian** (`packaging/deb/build.sh`): `dpkg-deb` on a staged tree. Its
  `Depends` are the libraries `dpkg-shlibdeps` finds, the packages owning
  the QML modules the window imports (`qmlimportscanner`, then `dpkg -S`;
  the build fails if one isn't installed), and what zx-player runs. The
  daemon's crates need a newer Rust than trixie's 1.85, so the build uses
  rustup's stable.
* **Fedora** (`packaging/rpm/zx-player.spec`): rpmbuild, which finds the
  libraries; the QML modules are in `qt6-qtdeclarative` and `qt6-qtwayland`.
  No debuginfo package: cargo's binaries carry no build IDs.
* **AppImage** (`packaging/appimage/`): linuxdeploy and linuxdeploy-plugin-qt
  (pinned releases; linuxdeploy's checksum checked) bundle Qt, its QML
  modules, Qt Wayland Compositor and the Wayland and X11 platform plugins.
  The plugin deploys only Qt Wayland's client side, so the build copies the
  compositor's dmabuf integrations (`wayland-graphics-integration-server`)
  in itself.
  Without its own D-Bus activation, its `AppRun` starts the bundled daemon
  beside the window and stops it when the window closes, unless a daemon
  already serves the session bus or an installed one can be started there
  (`NameHasOwner`, `ListActivatableNames`): a second daemon would take the
  name over, and the installed one's unit would then stop (STATUS.md,
  Known limits).
  `zx-player-*.AppImage zxctl …` runs the command line. The desktop's own Qt
  styles and platform themes don't load into its Qt, so it draws with Qt's
  Fusion style, and never learns the desktop's icon theme: the window then
  takes the first of Adwaita, Papirus and breeze that is installed with its
  icons (`desktopstyle::iconTheme`), which the bundled QtSvg draws. Before
  that, its icon-only buttons, the power button among them, were blank.

## Making a release

1. Set the version in every place that names it: `daemon/Cargo.toml` (then
   `cargo update -p zx-player-daemon` for `Cargo.lock`),
   `frontend/CMakeLists.txt`'s `project()`, `packaging/arch/PKGBUILD`'s
   `pkgver`, `packaging/rpm/zx-player.spec`'s `Version` and `%changelog`,
   and a section in `CHANGELOG.md`, which becomes the release's notes.
   `packaging/version.sh` checks them, as the workflow does first.
2. Optionally run the workflow by hand (Actions, Release, Run workflow):
   it builds the four packages as artifacts without releasing anything.
3. Tag the commit with the bare version, `git tag -a 0.1.0 -m "zx-player
   0.1.0"` (`v0.1.0` works too), and push the tag. The workflow checks that
   the tag names the version, builds, and publishes the release.

## Building one by hand

From a source tarball (`git archive --prefix=zx-player-<v>/ -o
zx-player-<v>.tar.gz HEAD`), on the distribution itself, with its build
needs installed (the workflow lists them per job):

```fish
sh packaging/arch/build.sh zx-player-0.1.0.tar.gz dist    # Arch
sh packaging/rpm/build.sh zx-player-0.1.0.tar.gz dist     # Fedora
sh packaging/deb/build.sh 0.1.0 dist                      # Debian, from the tree
```

The AppImage needs Qt's own binaries in `QT_ROOT_DIR` and linuxdeploy on
`PATH`, as the workflow's `appimage` job sets them up.
