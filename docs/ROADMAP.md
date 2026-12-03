# zx-player roadmap

The work ahead, in the order it is meant to be done, each item with the
release it is for. Approved by the maintainer on 2026-12-03; the goal for
other Linux systems (job −1) was added the same day. `docs/STATUS.md`
says what is true now; this says what comes next. Tick an item when it is
built **and** checked the way its line says, and record the check in
STATUS or the integration doc's §7.

**The goal.** Someone with a graphics card of an RX 580's or GTX 1060's
power (a measure of power, not a driver target) plays the hardest ARM
mobile games at 30 fps, with BlueStacks' features and none of its adverts,
accounts or offers, on the Linux systems Steam's players use: the base
distributions in "Targets" below, in releases from 2025 on.

**Versions.** Semantic versioning, before 1.0: a release that adds a
feature, a D-Bus method or a platform is a minor one (0.x.0); one with
fixes only is a patch. The foundations built on 2026-12-03 add methods
and a command-line option, so they can't ship as 0.2.1: everything up to
and including job 1 is 0.3.0, and the numbers the first plan gave the
later jobs each moved up by one. Nothing is tagged or pushed without the
maintainer's word.

**Stated limits.** PUBG Mobile and Call of Duty Mobile detect emulators
and ban: listed as not supported, and no integrity or anti-cheat bypass
is built. No multi-instance (Waydroid runs one container). No pin on top
(Wayland gives a client no way to ask). No published fps numbers exist
for these games on such cards, and the maintainer's machine has an RTX
3090 Ti, so numbers for weaker cards come from testers, through the fps
counter and the compatibility list.

## Targets

Chosen the maintainer's way (2026-12-03): by Steam's Hardware & Software
Survey, by base distribution rather than by name, and only where Waydroid
is supported, since anything else would mean a rewrite. The survey of
November 2026 (Linux is 4.18 % of Steam; shares below are of its Linux
users):

| Base | Counted rows | Share | Waydroid | Target |
|---|---|---|---|---|
| Arch | CachyOS 16.00, Arch 7.47, EndeavourOS 1.43, Omarchy 1.29 | 26.19 % | in `extra` | **yes** |
| Debian and Ubuntu | Mint 22.3 8.18, Ubuntu 26.04 4.15, Ubuntu Core 24 (the Steam snap) 2.06, Debian 13 2.04, Ubuntu 24.04 1.32, Pop!_OS 24.04 1.27 | 19.02 % | Debian 13 backports and 14, Ubuntu 26.10 on; before those the waydro.id repository | **yes** |
| Fedora | Bazzite 7.66, Fedora 44 KDE 2.67, Nobara 44 1.72, Fedora 44 Workstation 1.33 | 13.38 % | Fedora's own package; in Bazzite's image | **yes** |
| SteamOS (Arch) | SteamOS 21.66 | 21.66 % | no: the stable kernel (3.8) has no binder and the root is read-only; a community installer per kernel is what people use | **no**, until a stable SteamOS has binder (3.9's beta brings it back) |
| openSUSE | none listed (each row under about 1.3 %) | | no package of its own, a binder module through DKMS | no |
| NixOS, Gentoo | none listed | | a module, an overlay | no: an AppImage doesn't run on NixOS as it is, and too few to pay for more |
| Unknown | Flatpak's and Steam's runtimes 4.60, "Other" 15.16 | 19.76 % | | whatever of it is one of the three |

So **three bases, about 59 % of Steam's Linux users**, and 80 % the day
SteamOS's stable kernel has binder: nothing is built for SteamOS, but the
Arch-base build should run there then.

What the bases carry, for the build (the survey's rows; from each
project's package pages, 2026-12-03):

| Release | Qt 6 | glibc |
|---|---|---|
| Ubuntu 24.04, Mint 22.x, Pop!_OS 24.04 | 6.4.2 | 2.39 |
| Debian 13 | 6.8.2 | 2.41 |
| Ubuntu 26.04 | 6.10.2 | 2.43 |
| Fedora 43, 44 | 6.10.3, 6.11.2 | 2.42, 2.43 |
| Arch | 6.12.1 | 2.44 |

**One exception to "nothing before 2025", proposed:** Mint 22.3 is the
largest row of the Debian base and came out in 2026, but stands on
Ubuntu 24.04. With a build that carries its own Qt, having it costs only
building against glibc 2.39 instead of 2.41, so the build does that.

**Known risks on the targets.** Arch's stock kernel has only the Rust
binder driver since 6.18, with Waydroid regressions reported (audio; a
lockup said to be fixed in 6.19): this machine runs it, so job 1 shows
it. Mint's default desktop (Cinnamon) is an X11 session, where Waydroid
alone doesn't run; zx-player's window is itself the Wayland compositor
Android draws on, so it may run there: −1.8 tries it. Bazzite's Nvidia
images use waydroid-nvidia, as this machine does.

## Job −1: run on the target bases (0.3.0)

Before more is built on an Arch-only base. The breakdown of what it takes
is in "Technical requirements" at the end; these are its jobs.

- [x] **−1.1** (0.3.0) The targets: Arch, Debian and Ubuntu, and Fedora
  bases, above (the maintainer, 2026-12-03). It replaces "Arch only" of
  the same day.
- [ ] **−1.1b** (0.3.0) The maintainer's word on the way to ship.
  Proposed: one AppImage with its own Qt for all three bases, and the
  Arch packages as they are.
- [ ] **−1.2** (0.3.0) Prove the AppImage can be built with Qt's private
  API: Qt 6.12 from Qt's own builds, with Qt Wayland Compositor's private
  headers, `viewporter.cpp` compiled against it. If it can't, the
  viewporter becomes a build option and the AppImage ships Qt's own (and
  the second-app fault with waydroid-nvidia comes back there: say so).
- [ ] **−1.3** (0.3.0) Bring back `packaging/appimage` and its workflow
  job (removed in `c867fcf`), built on the oldest target's glibc (2.39,
  Ubuntu 24.04), with: the Qt above (so GPU buffers work everywhere), an AppImage
  runtime that needs no libfuse2, the daemon inside and started by
  `AppRun` only where none runs, Rubik and PromptFont as files, an icon
  theme and QtSvg, and later SDL3.
- [ ] **−1.4** (0.3.0) The daemon without Arch in it: `update.rs` knows
  `pacman`, `appimage` and `source`; make the tools it runs found on
  every target (`bsdtar` is `libarchive-tools` on Debian, `debugfs` and
  `nft` live in `/usr/sbin`, adb is `adb` or `android-tools`), and say
  which package to install, by the system's `/etc/os-release`, when one
  is missing.
- [ ] **−1.5** (0.3.0) Waydroid on each base: the oldest version our
  D-Bus use works with (integration doc §2; the bases carry 1.6.2 or
  1.6.3), and a first-run notice that says how to install and initialize
  it here when it is missing, by `/etc/os-release`'s `ID` and `ID_LIKE`:
  `pacman`, the waydro.id repository or the system's archive, `dnf`,
  `rpm-ostree`, or Bazzite's `ujust configure-waydroid`. No installing
  it for the user.
- [ ] **−1.6** (0.3.0) `install.sh` beside `install.fish` (the same
  steps in POSIX sh), and a source build on each target that has Qt 6.8
  or newer with its private headers, with the viewporter off where the
  headers are missing.
- [ ] **−1.7** (0.3.0) A test matrix in the release workflow: one
  container per base and release in "Targets" (Ubuntu 24.04 and 26.04,
  Debian 13, Fedora 43 and 44, Arch) that runs the daemon's tests, starts the AppImage
  offscreen against `zx-fake-daemon`, and fails the release when one
  doesn't come up.
- [ ] **−1.8** (0.3.0) One real run per base on hardware or a VM with a
  GPU: CachyOS, Mint (its X11 session too) or Ubuntu, and Bazzite or
  Fedora. Android starts in the window, an app opens, a password step
  works with that system's polkit agent. Testers' hands; recorded in
  §7.
- [ ] **−1.9** (0.3.0) Redo what the plan assumed of Arch (list under
  "What has to be redone"): the System theme without the desktop's Qt
  plugins, the DualSense udev rule outside a package, desktop shortcuts
  that survive the AppImage moving, the README and packaging.md.

## Job 0: foundations (0.3.0)

- [x] **0.1** (0.3.0) The window's settings store,
  `~/.config/zx-player/settings.json` (`1f1c8d8`; unit tests).
- [x] **0.2** (0.3.0) Android's properties in one root step: `GetTuning`,
  `SetTuning`, `zxctl tuning` (`b201883`; unit tests, read on hardware).
- [ ] **0.3** (0.3.0) The same on hardware: a density, a device profile
  and the reconnect each set and read back by Android. Needs the
  password.
- [x] **0.4** (0.3.0) The daemon's adb channel: `GetAdb`, `TestAdb`,
  `zxctl adb` (`eb77e9d`; unit tests against a stand-in adb).
- [ ] **0.5** (0.3.0) The same on hardware: `zxctl adb test` against a
  running Android.
- [x] **0.6** (0.3.0) One window, and `zx-player --launch <package>`
  (`c9257bb`; unit tests, four processes headless).
- [ ] **0.7** (0.3.0) An app opening from `--launch` against Android.

## Job 1: prove what shipped (0.3.0)

- [ ] **1.1** (0.3.0) Push `main`; the 0.2.0 release notes get the
  changelog's full list of fixed bugs. The maintainer's to run or allow.
- [ ] **1.2** (0.3.0) Install libndk from Settings and run an ARM game,
  Honkai Star Rail first. The maintainer's hands.
- [ ] **1.3** (0.3.0) The new look and the Google apps picker seen on the
  visible desktop.
- [x] **1.4** (0.3.0) Following the window after a resize, behind
  `"followWindow"` (`2f399dd`, `6605056`).
- [ ] **1.5** (0.3.0) The same on hardware, with the reconnect property
  on waydroid-nvidia, and once with upstream's hwcomposer.
- [x] **1.6** (0.3.0) A banner no longer shrinks Android's screen
  (`ee16fa7`; seen headless on Home).
- [ ] **1.7** (0.3.0) Leaving fullscreen leaves the window maximized in
  Hyprland: look on the desktop, then fix.
- [ ] **1.8** (0.3.0) Tag 0.3.0 once −1, 0 and 1 are ticked.

## Job 2: games run, and can be got (0.4.0)

- [ ] **2.1** (0.4.0) Settings sections fed by the store: Display,
  Performance, Apps; a `TuningModel` for `GetTuning`.
- [ ] **2.2** (0.4.0) Render resolution: the window's, a share of it, or
  720p, 1080p, 1440p.
- [ ] **2.3** (0.4.0) The monitor's refresh rate instead of a fixed
  60 Hz, with a cap of 30, 60, 90 or 120.
- [ ] **2.4** (0.4.0) DPI presets (run time over adb, or the property).
- [ ] **2.5** (0.4.0) An fps counter in the rail.
- [ ] **2.6** (0.4.0) Device profile in Settings, after 0.3 showed the
  properties take.
- [ ] **2.7** (0.4.0) A GPU-name override per game for Mesa, only if 1.2
  or a tester shows the need.
- [ ] **2.8** (0.4.0) GameMode while an app's tab is open; a background
  mode (mute, then freeze). CPU and memory limits only if there is a way
  without root.
- [ ] **2.9** (0.4.0) The compatibility list, filled from real runs,
  with PUBG Mobile and Call of Duty Mobile as not supported.
- [ ] **2.10** (0.4.0) Stores: `ListStores`, `InstallStore`, pinned by
  signing certificate; F-Droid, Aurora Store, Obtainium; an "Add stores"
  tile.
- [ ] **2.11** (0.4.0) XAPK, APKS, APKM and OBB installs over adb.
- [ ] **2.12** (0.4.0) Tag 0.4.0.

## Job 3: controls (0.5.0)

- [ ] **3.1** (0.5.0) Spike: the cursor locked and relative motion from
  the desktop (pointer constraints, relative pointer) on GNOME, KDE and
  Hyprland.
- [ ] **3.2** (0.5.0) Bindings v2: keys, mouse, pad buttons, axes and
  sticks; v1 files still load.
- [ ] **3.3** (0.5.0) Analog stick, aim with the cursor locked, free
  look.
- [ ] **3.4** (0.5.0) MOBA skill pad with smart cast, edge scroll, zoom
  keys.
- [ ] **3.5** (0.5.0) Combo controls and the macro recorder.
- [ ] **3.6** (0.5.0) Several schemes per game, a hotkey to switch,
  import and export, reset, key-hint opacity.
- [ ] **3.7** (0.5.0) Gamepads through SDL3: hotplug, the controller's
  family, the editor capturing pad input.
- [ ] **3.8** (0.5.0) Glyphs per family from PromptFont (DualSense, Xbox,
  Switch, generic), and a Controllers section.
- [ ] **3.9** (0.5.0) Real layouts for the game presets, keyboard and
  pad, each made in its game.
- [ ] **3.10** (0.5.0) Tag 0.5.0.

## Job 4: themes (0.6.0)

- [ ] **4.1** (0.6.0) `Theme.qml` fed by a theme store; no literal
  durations or type sizes left in the style.
- [ ] **4.2** (0.6.0) Themes as JSON files of our own roles, checked on
  load.
- [ ] **4.3** (0.6.0) Built in: Catppuccin's four, Rosé Pine's three,
  Gruvbox, Everforest, Nord, Tokyo Night, Dracula, Kanagawa, each with a
  choice of accent; an Appearance section.
- [ ] **4.4** (0.6.0) Custom themes from `~/.config/zx-player/themes`,
  reloaded live.
- [ ] **4.5** (0.6.0) A System theme (see "What has to be redone").
- [ ] **4.6** (0.6.0) A Caelestia theme that follows
  `$XDG_STATE_HOME/caelestia/scheme.json`, and an importer for its
  scheme files. Nothing of Caelestia's or Astra Airlock's is copied in.
- [ ] **4.7** (0.6.0) Tag 0.6.0.

## Job 5: everyday comforts (0.7.0)

- [ ] **5.1** (0.7.0) Desktop shortcuts per app, a Settings toggle, off
  by default.
- [ ] **5.2** (0.7.0) Files to and from Android; "Open media folder".
- [ ] **5.3** (0.7.0) The clipboard between desktop and Android.
- [ ] **5.4** (0.7.0) Backup and restore.
- [ ] **5.5** (0.7.0) Recording an app's tab with sound.
- [ ] **5.6** (0.7.0) Rotation.
- [ ] **5.7** (0.7.0) A Shortcuts page with remapping.
- [ ] **5.8** (0.7.0) Translations: the plumbing and a first language.
- [ ] **5.9** (0.7.0) Android's notifications on the desktop.
- [ ] **5.10** (0.7.0) The microphone switch and the output device.
- [ ] **5.11** (0.7.0) Location for apps.
- [ ] **5.12** (0.7.0) "ADB for your own tools" in Settings.
- [ ] **5.13** (0.7.0) An updater for the AppImage.
- [ ] **5.14** (0.7.0) Tag 0.7.0.

## Job 6: the goal met (1.0.0)

- [ ] **6.1** (1.0.0) A tester's run on an RX 580 or GTX 1060 class
  card: an ARM game from the compatibility list at 30 fps on the counter.
- [ ] **6.2** (1.0.0) Every base in "Targets" passing −1.7 and −1.8 on the
  release candidate.
- [ ] **6.3** (1.0.0) The D-Bus API reviewed and frozen (`Manager1`).
- [ ] **6.4** (1.0.0) Tag 1.0.0.

## Technical requirements for other Linux systems

What zx-player needs from a system, what the code assumes of Arch today,
and what follows, for the bases in "Targets".

**1. Qt, and why an AppImage.** Three facts decide the way to ship:

- The window needs Qt Wayland Compositor **6.12** for Android's GPU
  buffers (frontend.md, "GPU buffers"). Of the targets only Arch has it:
  the others carry 6.4 to 6.11 ("Targets"). With their Qt, Android would
  draw through shared memory, and Mint's 6.4 is below the 6.8 the code
  needs at all.
- `viewporter.cpp` reads Qt's **private** surface state, so a binary is
  right only with the exact Qt it was built with. On a system package
  that means a rebuild at every Qt update (what `rebuild.yml` does for
  Arch).
- The planned cursor lock (3.1) wants Qt's private Wayland client API
  too.

A build that carries its own Qt answers all three at once: it is always
the Qt it was built with, and it is 6.12. So: **one AppImage for every
base, and system packages only where the system's Qt is new enough
(Arch).** It also suits the image-based systems among the targets
(Bazzite), where installing a package means layering it. Flatpak fits badly: the daemon runs `waydroid`, `pkexec` and a
systemd user unit on the host. Debian and RPM packages would have neither
GPU buffers nor a matching private API, so they stay dropped.

**2. The C library.** An AppImage runs on systems with a glibc at least
as new as its build system's: build on Ubuntu 24.04 (2.39, for Mint
22.x). The daemon is plain
Rust with no C dependencies beyond libc (`Cargo.toml`: no TLS, it runs
`curl`), so it can also be built for musl and run anywhere.
`rust-version` is 1.80, older than every target's.

**3. What must be on the host, whatever the build.**

| Need | For | Notes |
|---|---|---|
| Waydroid, initialized, and a kernel with binder | everything | not ours to install: −1.5 |
| systemd user session, session D-Bus | the daemon, the session unit | every target has it |
| polkit with an agent (`pkexec`) | images, QUIC, ARM layer, tuning | every desktop has one; minimal window managers may not |
| `curl`, `sha256sum`, `sh` | downloads, checks | everywhere |
| `bsdtar` | ARM layer, later XAPK | package names differ |
| `debugfs` | Android's version | in `/usr/sbin` on Debian (already searched) |
| `nft` | downloads over TCP | optional |
| `adb` | split APKs, files, rotation… | optional |
| Wayland or X11 desktop | the window | the window is its own Wayland compositor for Android, so an X11 desktop may do: to try in −1.8 |

**4. Assumptions in the code today.**

- `update.rs` asks `pacman` who owns the daemon; `appimage` and `source`
  are already kinds. Fine as it is, once the AppImage exists again.
- The adb channel needs the user to be uid 1000, Android's system uid
  (integration doc §6.21). That is the first user on every target, and
  nothing can be done without root where it isn't: stated, not fixed.
- Fedora's SELinux and Ubuntu's AppArmor: Waydroid ships its own
  policy; our root steps write only under `/var/lib/waydroid` and
  `/etc/systemd`. Unknown until −1.8.
- `install.fish` needs fish. The daemon's unit hardcodes
  `%h/.cargo/bin/zx-playerd`.
- Rubik comes from an Arch package; other systems name it differently or
  lack it.
- The icon-only buttons need a symbolic icon theme (`desktopstyle.cpp`
  looks for Adwaita, Papirus, breeze).

**5. What has to be redone, of what was built or planned.**

- **The System theme (4.5).** Planned as "follow Qt's palette, so
  qtengine and qt6ct work". Their plugins are built for the system's Qt
  and can't load into an AppImage's own. So the System theme reads the
  desktop itself: the settings portal's colour scheme and accent
  (`org.freedesktop.appearance`), then qt6ct's and KDE's colour files
  where they exist. Following Qt's palette stays as the path for system
  packages (Arch).
- **The DualSense udev rule (3.7).** Planned "in the package"; an
  AppImage installs nothing. Rely on the rules systemd and Steam ship,
  work without hidraw (buttons and sticks do), and offer the rule as a
  file with one `pkexec` step.
- **Desktop shortcuts (5.1).** `Exec` must name where the AppImage is
  now (`$APPIMAGE`), and be rewritten when it moves.
- **Fonts.** Rubik and PromptFont travel as files in the binary's
  resources, not as packages.
- **`packaging/appimage`, the AppImage's `AppRun` and its workflow
  job**, removed in `c867fcf` on 2026-12-03, come back (−1.3), now with
  the private API (−1.2).
- **Wording.** "Qt version mismatch", the update section and the README
  speak of pacman and the AUR; each needs the AppImage's case.
- **Nothing of the foundations (job 0) needs redoing.** Settings, the
  tuning step, the adb channel and the single window use only Qt's
  public API, D-Bus and tools every target has. The pacman hook and
  `rebuild.yml` stay, for Arch.
