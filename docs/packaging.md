# Packages and releases

zx-player ships as Arch Linux packages and as one AppImage for every
other system, built by GitHub Actions (`.github/workflows/release.yml`)
and published as a GitHub release when a version tag is pushed. The
release carries:

| File | What |
|---|---|
| `zx-player-<v>-<rel>-x86_64.pkg.tar.gz` | the package, built on Arch as of that day |
| `PKGBUILD` | `zx-player`: builds the release from its source tarball |
| `zx-player-bin.PKGBUILD` | `zx-player-bin`: installs that very package's files, with its checksum |
| `QT_VERSION` | the Qt the package was built with |
| `zx-player-<v>-x86_64.AppImage` | the AppImage ("The AppImage" below), only when it started on every base |
| `zx-player-<v>.tar.gz` | the source (`git archive` of the tag), which `PKGBUILD` names |
| `SHA256SUMS` | for every file |

`zx-player-git` (`packaging/arch/zx-player-git/PKGBUILD`) builds the
newest commit and isn't part of a release. The three conflict with each
other, and `-git` and `-bin` provide `zx-player`. **None is in the AUR
yet:** publishing them there (one AUR repository each, with the PKGBUILD
and its `.SRCINFO`) waits until the project is more mature, and takes
the maintainer's AUR account. For `zx-player-bin` that means pushing the
release's `zx-player-bin.PKGBUILD` again after each rebuild (below).

## Which systems, and how far

The tiers of `docs/ROADMAP.md` ("Support tiers"), as they are on
2026-12-05:

| Tier | Systems | Ships as | What is known |
|---|---|---|---|
| 1, supported | Arch and its derivatives | the Arch packages | tested by the maintainer on hardware |
| 2, on paper | Debian, Ubuntu, Mint, Fedora, Bazzite | the AppImage, nothing else | the AppImage starts in a container of Ubuntu 24.04, Debian 13 and Fedora 44 (and Arch); that Android runs in it there is not known |
| none | everything else | the AppImage or a build from source, if they work | nothing; no reports are taken |

Arch only was the decision of 2026-12-03, and still is for everything
that is tested: no .deb, .rpm or Flatpak (release 0.1.0 had an AppImage,
a .deb and an .rpm; their scripts are in the history before `c867fcf`).
The AppImage came back on 2026-12-05 (roadmap job 3) as the one build for
the rest. **Not yet done with it:** a run against Android, on Arch or
anywhere (roadmap 3.3); a real desktop session of another base; and the
workflow's own jobs, which have run only as `packaging/appimage/podman.sh`
runs them, by hand.

## What the Arch package installs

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
* **The AppImage can't have one.** It runs with the Qt inside it, the
  one it was built with, whatever the system's Qt does: no "Qt version
  mismatch", no rebuild, and `rebuild.yml` leaves it alone. Its Qt
  changes only with a release (`QT_VERSION` in
  `packaging/appimage/fetch.sh`).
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
release's page to take it or its PKGBUILD from; for an AppImage (the
daemon was started from one: `APPIMAGE` is in its environment) the
release's page, to download the new file from; or the source tree and
`install.fish`. Nothing updates itself: the AppImage has no updater
and carries no update information, so the old file is replaced by hand.

Android's GPU buffers (docs/frontend.md, GPU buffers) need Qt 6.12 or
newer, which Arch has.

What it needs at run time, besides Qt (with Qt SVG, `qt6-svg`, for every
icon; no icon theme, since the window carries its own for where none is
installed): Waydroid, curl (Settings, update
checks), polkit's pkexec (the password dialogs) and systemd's user
session; nftables for "Download apps over TCP" (integration doc §6.18);
python-pyclip, with wl-clipboard, for Waydroid's clipboard service
(integration doc §2.2), an optional dependency of the three packages.
The AppImage can't carry pyclip, since Waydroid runs in the system's
Python: there it is `sudo python3 -m pip install pyclip
--break-system-packages` where the system has no package of it.
Waydroid is in Arch's `extra` repository (or waydroid-nvidia-bin, from the
AUR, which provides it).

The package (`packaging/arch/PKGBUILD`) is a `pkg.tar.gz`, which pacman
installs like its default `.zst`. The repository's PKGBUILD has
`sha256sums=('SKIP')`; the release's has the tarball's checksum
(`packaging/arch/build.sh`). makepkg runs with `--nodeps`: the build's
needs are installed beforehand, and the run-time ones, Waydroid among
them, aren't needed to build. (The flag dates from when Waydroid was
only in the AUR.)

## The AppImage

`packaging/appimage/`, for the systems whose Qt is older than the 6.12
that Android's GPU buffers need, or isn't the one a binary with private
API was built with: all but Arch (ROADMAP, "Technical requirements for
other Linux systems").

**Qt's private API holds in it** (roadmap 3.1, checked 2026-12-05): Qt's
own builds of 6.12.1, as aqtinstall downloads them with the module
`qtwaylandcompositor`, carry Qt Wayland Compositor's private headers and
CMake targets, `frontend/src/viewporter.cpp` compiles against them
unchanged, and the built window says "Qt's viewporter hidden from
clients" when it starts, as on Arch. So the AppImage has the same
viewporter as the Arch package, and the fallback (a build without it)
wasn't needed. Whether it then keeps a second app from ending Android's
display, as on Arch, waits for a run against Android (roadmap 3.3).

| Script | What |
|---|---|
| `fetch.sh DIR` | downloads what the repository doesn't carry, each pinned (below) |
| `build.sh VERSION DIR OUTDIR` | builds the window and the daemon with `packaging/build.sh`, puts Qt and the libraries beside them, packs |
| `AppRun` | what the AppImage runs: the window, and the daemon where none runs |
| `test.sh APPIMAGE FAKE_DAEMON` | the automated start |
| `hosts.sh build` or `start` | prepares a bare container for either |
| `podman.sh OUTDIR` | all of it by hand, as the workflow does it |

**What is downloaded, and from where** (`fetch.sh` has the checksums):

| What | From | Pin |
|---|---|---|
| Qt 6.12.1: Base, Declarative, SVG, Wayland, ICU, and the module Qt Wayland Compositor | Qt's download server, through aqtinstall 3.3.0 from PyPI | the version; aqtinstall checks each archive against the server's sha256 |
| appimagetool 1.9.1 | the AppImage project's GitHub release | sha256 |
| the static type-2 runtime, `20251108` | the AppImage project's GitHub release | sha256 |
| Rubik, the variable font, and its licence | `googlefonts/rubik` on GitHub, commit `e337a5f` | sha256 each |
| PromptFont 1.10 and its licence | `Shinmera/promptfont`'s GitHub release (`promptfont.zip`; only the two files are taken out) | sha256 of the archive and of each |
| Rust, stable | rustup | none: the newest stable |
| Ubuntu 24.04's packages (`hosts.sh build`) | Ubuntu's repositories | none: as of the day |

**Built on Ubuntu 24.04** (in a container, `ubuntu:24.04`), so against
glibc 2.39: Mint 22's and Ubuntu 24.04's, the oldest among the targets.
The window's binary asks for 2.35 at most, the daemon's for 2.39.

**What is inside** (decided in `build.sh`, without linuxdeploy; about
50 MB):

* `usr/bin`: `zx-player`, `zx-playerd`, `zxctl`, and a `qt.conf`. The
  window finds Qt by its own run path (`$ORIGIN/../lib`), so nothing sets
  `LD_LIBRARY_PATH` and what the daemon starts (`waydroid`, `curl`,
  `pkexec`) sees the system as it is.
* **The fonts, inside the window's binary** (roadmap −1.6): Rubik and
  PromptFont as Qt resources at `:/fonts`, which `main.cpp` loads before
  it asks for Rubik (`-DZX_FONTS_DIR`, frontend/CMakeLists.txt). Both are
  under the SIL Open Font License 1.1, which allows shipping them with a
  program as long as the licence comes along:
  `usr/share/licenses/zx-player/Rubik-OFL.txt` and
  `PromptFont-LICENSE.txt`. **No font file is in the repository**
  (putting one there is the maintainer's call): the build fetches them.
  The Arch packages are built without the option and still take Rubik
  from the system (`ttf-rubik-vf`) or do without. PromptFont is loaded
  and not used yet (roadmap 4.8).
* `usr/plugins`: the Wayland, X11 and offscreen platforms; the Wayland
  shell, decoration and EGL client plugins; the compositor's
  `linux-dmabuf-v1`, `linux-dmabuf-unstable-v1` and `wayland-egl` buffer
  integrations; the portal's platform theme (the desktop's own file
  dialog); the SVG image format and icon engine (**Qt SVG**), JPEG, GIF
  and ICO; the compose and IBus input contexts. The desktop's own Qt
  styles and platform themes can't load into another Qt, so none is
  counted on.
* `usr/qml`: the QML modules `qmlimportscanner` finds from the window's
  sources, Qt Quick Controls' other styles among them.
* `usr/lib`: Qt's libraries and ICU, and from Ubuntu what those need and
  a system isn't sure to have: xkbcommon, the xcb helper libraries, GLib,
  PCRE2, zstd, Brotli and Kerberos (Qt Network's). Each of Ubuntu's gets
  the run path `$ORIGIN` (patchelf).
* `usr/share/licenses/zx-player`: `LICENSE`, the fonts' licences,
  `BUNDLED.txt` (what is inside and where its source is: Qt is
  LGPL-3.0, Qt Wayland Compositor GPL-3.0) and Ubuntu's copyright files
  for its libraries.

**What is left to the system** (`build.sh`, `host_owns`), because one
from Ubuntu 24.04 would be older than what the system's drivers are
built for: glibc, libstdc++, OpenGL and EGL (libglvnd), Vulkan, libdrm,
libgbm, libwayland, libX11 and libxcb, fontconfig, FreeType, zlib and
libdbus. Every desktop has them; `test.sh` fails where one is missing.
And as for any build: Waydroid, systemd's user session, polkit, curl.

**The runtime** is the AppImage project's static one: it needs no
libfuse2, only `fusermount3` (or `fusermount`) on `PATH` to mount, and
without FUSE `--appimage-extract-and-run` (or
`APPIMAGE_EXTRACT_AND_RUN=1`) unpacks it to run. Mounted and unpacked
were both seen on Arch.

**The daemon** (`AppRun`). An AppImage can't register D-Bus activation,
so `AppRun` starts `usr/bin/zx-playerd` beside the window and ends it
when the window closes, but only where none runs: not when the name
`io.github.Azalea224.ZxPlayer` has an owner on the session bus, nor when
it can be activated there (an installed zx-player), asked with `busctl`,
`dbus-send` or `gdbus`, whichever is on `PATH`. With none of the three it
starts the daemon, which leaves by itself where another holds the name
(`daemon/src/main.rs`). `zx-player-*.AppImage zxctl …` is the command
line. An installed daemon of another version than the AppImage's window
shows the window's "Restart the service" banner, as anywhere.

**The automated start** (roadmap 3.4; `test.sh`, in the workflow's job
`appimage-start`). In a container each of `ubuntu:24.04`, `debian:13`,
`fedora:44` and `archlinux:latest`, with what a desktop has installed
(`hosts.sh start`: the libraries above, the keyboard layouts, D-Bus; no
font) and no screen (`QT_QPA_PLATFORM=offscreen`):

1. every library that a file inside needs is inside or on the system;
2. beside the tests' stand-in daemon (`zx-fake-daemon`, built with the
   same Qt) on a private bus, the window starts, takes its bus name,
   loads its QML and the keyboard layouts, says Rubik and PromptFont are
   inside it, stays up, and `AppRun` starts no second daemon;
3. on a bus without a daemon, `AppRun` starts the one inside, `zxctl
   status` from the AppImage reaches it, and ending the AppImage ends
   both. (A second private bus stands in for the system bus, which the
   daemon asks for Waydroid's service and a container doesn't have.)

Then the daemon's own tests (`cargo test`, with rustup's stable). **A
failure on any base keeps the AppImage out of the release and nothing
else:** the `release` job waits for these jobs but needs only the Arch
package's. What this doesn't show: anything drawn, the desktop's Wayland
or X11, the GPU, Android. The AppImage unpacks itself there
(containers have no FUSE).

By hand, with podman (rootless does), from the repository's last commit:

```fish
packaging/appimage/podman.sh /tmp/zx-appimage          # the build, then the four starts
packaging/appimage/podman.sh /tmp/zx-appimage start    # the starts again
```

Its downloads and build directories stay in podman volumes named
`zx-player-appimage-*`. Results of 2026-12-05 are in STATUS.md.

## Making a release

1. Set the version in every place that names it: `daemon/Cargo.toml` (then
   `cargo update -p zx-player-daemon` for `Cargo.lock`),
   `frontend/CMakeLists.txt`'s `project()`, `packaging/arch/PKGBUILD`'s
   `pkgver` and `packaging/arch/zx-player-bin/PKGBUILD`'s, and a section
   in `CHANGELOG.md`, which becomes the release's
   notes. `packaging/version.sh` checks them, as the workflow does first.
2. Optionally run the workflow by hand (Actions, Release, Run workflow):
   it builds the package and the AppImage as artifacts, and starts the
   AppImage on each base, without releasing anything.
3. Tag the commit with the bare version, `git tag -a 0.1.0 -m "zx-player
   0.1.0"` (`v0.1.0` works too), and push the tag. The workflow checks that
   the tag names the version, builds, and publishes the release: with the
   AppImage if it started on every base, without it otherwise (the run's
   `appimage` and `appimage-start` jobs say which).

## Building it by hand

From a source tarball (`git archive --prefix=zx-player-<v>/ -o
zx-player-<v>.tar.gz HEAD`), on Arch, with the build's needs installed
(the workflow lists them):

```fish
sh packaging/arch/build.sh zx-player-0.1.0.tar.gz dist
```

A third argument is the `pkgrel`, for a rebuild. `dist/` then has what
the release carries, except the source tarball and `SHA256SUMS`.

The AppImage: `packaging/appimage/podman.sh`, above.
