# zx-player roadmap

The work ahead, in the order it is meant to be done, each item with the
release it is for. Approved by the maintainer on 2026-12-03; the goal for
other Linux systems (the tiers, job −1's rules and job 3) was added the
same day. `docs/STATUS.md`
says what is true now; this says what comes next. Tick an item when it is
built **and** checked the way its line says, and record the check in
STATUS or the integration doc's §7.

**The goal.** Someone with a graphics card of an RX 580's or GTX 1060's
power (a measure of power, not a driver target) plays the hardest ARM
mobile games at 30 fps, with BlueStacks' features and none of its adverts,
accounts or offers. **Arch first:** it is the one base the maintainer
can test, so it is the one that is supported. Other bases get one build
that should run there and is said to be untested ("Targets" and
"Support tiers" below).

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

| Base | Counted rows | Share | Waydroid | Tier |
|---|---|---|---|---|
| Arch | CachyOS 16.00, Arch 7.47, EndeavourOS 1.43, Omarchy 1.29 | 26.19 % | in `extra` | **1** |
| Debian and Ubuntu | Mint 22.3 8.18, Ubuntu 26.04 4.15, Ubuntu Core 24 (the Steam snap) 2.06, Debian 13 2.04, Ubuntu 24.04 1.32, Pop!_OS 24.04 1.27 | 19.02 % | Debian 13 backports and 14, Ubuntu 26.10 on; before those the waydro.id repository | 2 |
| Fedora | Bazzite 7.66, Fedora 44 KDE 2.67, Nobara 44 1.72, Fedora 44 Workstation 1.33 | 13.38 % | Fedora's own package; in Bazzite's image | 2 |
| SteamOS (Arch) | SteamOS 21.66 | 21.66 % | no: the stable kernel (3.8) has no binder and the root is read-only; a community installer per kernel is what people use | none now; **1** once a stable SteamOS has binder (3.9's beta brings it back) |
| openSUSE | none listed (each row under about 1.3 %) | | no package of its own, a binder module through DKMS | none |
| NixOS, Gentoo | none listed | | a module, an overlay | none |
| Unknown | Flatpak's and Steam's runtimes 4.60, "Other" 15.16 | 19.76 % | | whatever of it is one of the above |

So **Arch alone is 26 % of Steam's Linux users, and 48 % the day a
stable SteamOS has binder**; with the two tier-2 bases, 80 %.

## Support tiers

The rule that keeps other systems from growing the work: **nothing is
built, changed or held back for a system the maintainer can't test.**

- **Tier 1, supported: the Arch base.** Tested by the maintainer on
  hardware. Shipped as the Arch packages and as the AppImage (job 3),
  which the maintainer can test on Arch too. Bugs here are ours.
  SteamOS joins this tier when its stable kernel has binder: its root is
  read-only, so the AppImage is how it gets zx-player, and that is the
  only reason the AppImage is worth building at all.
- **Tier 2, on paper: the Debian/Ubuntu and Fedora bases.** The same
  AppImage, nothing else. An automated run starts it in a container of
  each base, so "it starts" is known; that Android runs in it is not,
  and the README says so. A bug from there is looked at only with a
  reporter who can reproduce it and try the fix, and only if the fix
  isn't a branch for one system.
- **No tier: everything else.** It may work. No reports are taken.
- **For every tier, building from source** (the README's "Build from
  source", 2026-12-03): what the system needs, the packages as far as
  known, and three commands with `packaging/build.sh`, which the Arch
  package is built with too. It covers whoever has Qt 6.8 or newer with
  its private headers, today, with nothing more to build or keep. This
  and the AppImage are all the coverage there will be.

**What is never done for tier 2** (the fence): no .deb, .rpm, Flatpak or
other package; no code path chosen by distribution, except one table of
"how to install Waydroid here" texts; no release held for a tier-2
failure other than the automated start; no work for X11 sessions,
SELinux or AppArmor beyond writing down what a reporter found; no
installing or fixing Waydroid for anyone.

**What is done once, because it is cheap and keeps the door open** (job
−1): a few rules for new code, so that Arch-only assumptions don't pile
up unnoticed.

What the bases carry, for the build (the survey's rows; from each
project's package pages, 2026-12-03):

| Release | Qt 6 | glibc |
|---|---|---|
| Ubuntu 24.04, Mint 22.x, Pop!_OS 24.04 | 6.4.2 | 2.39 |
| Debian 13 | 6.8.2 | 2.41 |
| Ubuntu 26.04 | 6.10.2 | 2.43 |
| Fedora 43, 44 | 6.10.3, 6.11.2 | 2.42, 2.43 |
| Arch | 6.12.1 | 2.44 |

Mint 22.3, the largest row of the Debian base, came out in 2026 but
stands on Ubuntu 24.04. The AppImage is built against that glibc (2.39)
because it costs nothing; that is all Mint gets.

**Known risks on the targets.** Arch's stock kernel has only the Rust
binder driver since 6.18, with Waydroid regressions reported (audio; a
lockup said to be fixed in 6.19): this machine runs it, so job 1 shows
it. Mint's default desktop (Cinnamon) is an X11 session, where Waydroid
alone doesn't run; zx-player's window is itself the Wayland compositor
Android draws on, so it may run there: unknown, and tier 2. Bazzite's Nvidia
images use waydroid-nvidia, as this machine does.

## Job −1: keep the door open (0.3.0)

Rules, not features: the whole cost of other systems until job 3.

- [x] **−1.1** (0.3.0) The targets and tiers above (the maintainer,
  2026-12-03): Arch first, the rest on paper.
- [x] **−1.2** (0.3.0) The rules for new code, in CLAUDE.md
  ("Portability"): tools found on `PATH` and missing ones reported
  through a capability or a reason, never assumed; fonts and other
  assets inside the binary; no path under `/usr` taken for granted;
  nothing that needs the desktop's own Qt plugins without a way that
  works without them.
- [x] **−1.3** (0.3.0) The foundations of job 0 looked at against those
  rules: nothing to redo.
- [x] **−1.5** (0.3.0) All of the code looked at against those rules
  (2026-12-03), and what it found fixed: the icon-only buttons were
  blank without Adwaita, Papirus or breeze, so the window has its own
  fourteen icons inside the binary (`a0df519`); Qt SVG was needed and
  not a dependency (the same commit); two notices named `install.fish`
  as the way to install (`47d73ae`); a missing curl or pkexec was
  reported as "No such file or directory" (`5930c4e`). Found fine: every
  other tool is looked up on `PATH` (and in the `sbin` directories) and
  reported through a reason; the fixed paths are Waydroid's own
  (`/var/lib/waydroid`, `waydroid-extra`), systemd's unit directories
  with Debian's `/lib`, and `/bin/sh`; the daemon reads `XDG_*` with
  `HOME` as the fallback.
- [x] **−1.6** (with 3.2) Left open, on purpose, until 2026-12-05:
  Rubik wasn't in the binary (the window falls back to the system's
  font, so nothing broke; putting a font file in the repository is the
  maintainer's call), and "it needs adb (android-tools)" named Arch's
  and Fedora's package, not Debian's `adb` (done with 3.5: it names no
  package now). **Done for the AppImage, without a font file in the
  repository:** its build fetches Rubik and PromptFont from their
  projects, pinned by checksum, and puts them inside the window's binary
  with their licences beside it (both SIL OFL 1.1; packaging.md, "The
  AppImage"). The Arch packages are as before: Rubik from the system or
  none. Seen: the window in the AppImage says both are inside it, in
  each base's container, with no font installed there.
- [x] **−1.4** (0.3.0) The README says how to build from source:
  requirements, packages per base (Arch's known, the others untried),
  `packaging/build.sh` into `/usr/local`. Checked on Arch into a staging
  directory.

## Job 0: foundations (0.3.0)

- [x] **0.1** (0.3.0) The window's settings store,
  `~/.config/zx-player/settings.json` (`1f1c8d8`; unit tests).
- [x] **0.2** (0.3.0) Android's properties in one root step: `GetTuning`,
  `SetTuning`, `zxctl tuning` (`b201883`; unit tests, read on hardware).
- [ ] **0.3** (0.4.0; moved out of 0.3.0 by the maintainer, 2026-12-03) The same on hardware: a density, a device profile
  and the reconnect each set and read back by Android. Needs the
  password. *The reconnect is set on the maintainer's machine and
  Android's screen follows the window with it (2026-12-04); a device
  profile was set and read back on 2026-12-05 (`zxctl tuning set
  --device`, then `ro.product.model` inside Android, and the image's
  own again after the reset). Only the density at boot is left:
  `zxctl tuning set --density <dpi>`, a start, and `getprop
  ro.sf.lcd_density`. The density at run time (2.4) is another path,
  and was seen.*
- [x] **0.4** (0.3.0) The daemon's adb channel: `GetAdb`, `TestAdb`,
  `zxctl adb` (`eb77e9d`; unit tests against a stand-in adb).
- [x] **0.5** (0.3.0) The same on hardware: `zxctl adb test` against a
  running Android (2026-12-03, integration doc §7).
- [x] **0.6** (0.3.0) One window, and `zx-player --launch <package>`
  (`c9257bb`; unit tests, four processes headless).
- [x] **0.7** (0.3.0) An app opening from `--launch` against Android
  (2026-12-03, after two fixes; frontend.md).

## Job 1: prove what shipped (0.3.0)

- [x] **1.1** (0.3.0) Push `main`; the 0.2.0 release notes get the
  changelog's full list of fixed bugs. Both done on 2026-12-03 at the
  maintainer's word.
- [x] **1.2** (0.3.0) Install libndk from Settings and run an ARM game,
  Honkai Star Rail first. The maintainer's hands. libndk aborts in it
  (a known upstream bug); with libhoudini it starts and draws its title
  (2026-12-03, integration doc §7), and plays at 60 frames a second
  in glibc-shim mode (the maintainer, the same day).
- [x] **1.3** (0.3.0; the look and its themes seen by the maintainer on
  2026-12-03, the picker not named) The new look and the Google apps picker seen on the
  visible desktop.
- [x] **1.4** (0.3.0) Following the window after a resize, behind
  `"followWindow"` (`2f399dd`, `6605056`).
- [ ] **1.5** (0.4.0; moved out of 0.3.0 by the maintainer, 2026-12-03) The same on hardware, with the reconnect property
  on waydroid-nvidia, and once with upstream's hwcomposer. *Seen with
  waydroid-nvidia (glibc-shim) on 2026-12-04; upstream's hwcomposer is
  not tried: that means changing the machine's graphics driver for the
  try, and the maintainer chose to skip it (2026-12-05). The item
  stays open until somebody with Mesa graphics has seen it.*
- [x] **1.6** (0.3.0) A banner no longer shrinks Android's screen
  (`ee16fa7`; seen headless on Home).
- [x] **1.7** (0.3.0) Leaving fullscreen leaves the window maximized in
  Hyprland: fixed 2026-12-03 (frontend.md).
- [x] **1.8** (0.3.0) Tag 0.3.0: pushed with `main` on 2026-12-03 at the
  maintainer's word, and the release is published with the changelog's
  section as its notes.

## Job 2: games run, and can be got (0.4.0)

- [x] **2.1** (0.4.0) Settings sections fed by the store, and a
  `TuningModel` for `GetTuning`: the Display section, with following the
  window, the density and the reconnect. Performance and Apps come with
  their first control. Not run against Android.
- [x] **2.2** (0.4.0) Render resolution: the window's, a share of it, or
  720p, 1080p, 1440p. Not run against Android.
- [x] **2.3** (0.4.0) The monitor's refresh rate instead of a fixed
  60 Hz, with a cap of 30, 60, 90 or 120. Seen holding Android to 60 on
  a 165 Hz monitor (2026-12-03, frontend.md).
- [x] **2.4** (after 0.4.1) DPI presets (run time over adb, or the
  property). Both ways are built behind one control in Display: with
  adb a pick takes at once (`SetDensity`, `zxctl adb density <dpi>`:
  `wm density` over the daemon's channel, no password, Android not
  stopped), without it the property with "Apply" as in 2.1
  (integration doc §6.25; frontend.md, "One density control"). Built
  and unit-tested on both sides on 2026-12-05. **Unproven, both ways,
  against Android:** no density has been set on hardware yet, by the
  property (that is 0.3, still open) or over adb, so that `wm density`
  may be called by the shell user on this image, what it prints, that
  the window's picture follows at once, and that Android keeps it
  across a restart are as written, not as seen.
- [x] **2.5** (0.4.0) An fps counter in the rail. Seen right against a
  page that measures itself (2026-12-03, frontend.md); not yet with a
  game, since none runs here.
- [x] **2.6** (after 0.4.1) Device profile in Settings: "Device
  profile" in Display, from the daemon's list, applied with the other
  picks (`SetTuning`'s `device`). Built and unit-tested on 2026-12-05.
  *Seen to take on 2026-12-05 (waydroid-nvidia, venus), through
  `zxctl tuning set --device rog-phone-7`: Android said `asus`,
  `asus`, `ASUS_AI2205_C` at its next start, and the image's own again
  after `--device none` (STATUS.md). Picking it in Settings with Apply
  on a real Android, and whether any game then offers more, are
  unseen.*
- [ ] **2.7** (0.4.0) A GPU-name override per game for Mesa, only if 1.2
  or a tester shows the need.
- [x] **2.8** (after 0.4.1) GameMode while an app's tab is open; a
  background mode (mute, then freeze). CPU and memory limits only if
  there is a way without root. GameMode (Settings, Performance; off by
  default) was tried against the real gamemoded 1.8.2 on 2026-12-05:
  it registers and unregisters, with no password asked; what GameMode
  then changes needs the user in the group `gamemode`, and the row
  says when they aren't. The background mode is built the same day
  (`SetBackground`, `zxctl background`, "Rest Android while this
  window isn't in use" in Settings, off by default) and seen in a
  headless window against the stand-in daemon. **Not proven:**
  anything against a running Android, which could not start that day:
  the mute over adb, the freeze
  with an app open, and what a game does after the thaw. *Seen later
  that day through `zxctl` (venus): the mute, once it asked `cmd
  media_session volume` (this image has no `media`), the freeze, and
  a launch that wakes a frozen Android. The window's own timing was seen
  too, with short waits; a game after a thaw is still unseen
  (STATUS.md).* CPU and memory limits: there is no way
  without root (the container is root's LXC in a root-owned cgroup,
  and Waydroid's container service offers no limit), so nothing is
  built (integration doc §6.26).
- [x] **2.9** (0.4.0) The compatibility list, filled from real runs,
  with PUBG Mobile and Call of Duty Mobile as not supported. The list,
  its mark on tiles and the warning before opening are built; it has
  those two entries and gets more only from runs that were seen.
- [x] **2.10** (0.4.1) Stores:
  `ListStores`, `InstallStore`, pinned by signing certificate; F-Droid,
  Aurora Store, Obtainium. In the window (the maintainer, 2026-12-04):
  an "App stores" section in Settings on every image, and an offer on
  Home while Android has neither the Play Store nor one of them, in
  place of the "Add stores" tile. Built and unit-tested, the real
  downloads checked; not yet installed into a running Android, nor seen
  on an image without Google apps.
- [x] **2.11** (after 0.4.1) XAPK, APKS, APKM and OBB installs over
  adb: `InstallApk` takes an archive of one app's APKs, the window's
  dialog and drop take the three file names (integration doc §6.24).
  Built and unit-tested on 2026-12-05 on both sides, the archive's
  refusals seen through the development daemon. **Unproven, all of
  it against Android:** no such file has been installed yet, so
  `adb install-multiple` through the daemon's channel, its words on a
  refusal, the copy into `Android/obb`, and the choice of one ABI's
  splits are as written, not as seen. bundletool's own `.apks` sets
  and encrypted APKM files are refused.
- [x] **2.12** (0.4.0) Tag 0.4.0: pushed on 2026-12-04, and 0.4.1 the
  same day with 2.10. What of this job was still open then is listed
  as open above and below, for 0.4.x.

## Job 3: the build that travels (0.4.0)

After the games run on Arch, and before SteamOS's stable kernel makes it
urgent. Time-boxed: each item says what happens if it doesn't work, and
none blocks an Arch release.

- [x] **3.1** (0.4.0) Prove the AppImage builds with Qt's private API:
  Qt 6.12 from Qt's own builds with Qt Wayland Compositor's private
  headers, `viewporter.cpp` against it. If not within the box: the
  viewporter becomes a build option, the AppImage ships Qt's own, and
  its notes say a second app can end Android's display with
  waydroid-nvidia. **It holds** (2026-12-05): Qt 6.12.1 from Qt's server
  through aqtinstall has the private headers, `viewporter.cpp` compiles
  unchanged in an Ubuntu 24.04 container, and the AppImage's window says
  "Qt's viewporter hidden from clients" at its start. No fallback. What
  the viewporter then does for a second app is 3.3's to see.
- [x] **3.2** (0.4.0) Bring back `packaging/appimage` and its workflow
  job (removed in `c867fcf`): built against glibc 2.39, a runtime that
  needs no libfuse2, the daemon inside and started by `AppRun` only
  where none runs, Rubik and PromptFont as files (−1.6), and
  QtSvg. Built 2026-12-05 (packaging.md, "The AppImage"), about 50 MB,
  without linuxdeploy. Seen: built in an `ubuntu:24.04` container;
  started on this Arch machine mounted and unpacked, offscreen, and
  drawn in the headless sway against the stand-in daemon (Home,
  Settings, the install dialog, every icon); `AppRun` both ways in the
  containers of 3.4. **Not seen:** Android in it (3.3), the workflow's
  job on GitHub, and `AppRun` beside an installed zx-player (its
  questions to the bus were asked by hand here, and each saw the
  installed one).
- [ ] **3.3** (0.4.0) The AppImage run on the maintainer's Arch machine
  against Android: tier 1's check, and the one that stands in for
  SteamOS.
  *Half seen on 2026-12-05 (waydroid-nvidia, venus): the AppImage's
  window, FUSE-mounted in the headless sway with software rendering,
  against the installed daemon: it started Android, showed Calculator
  and took clicks (7 × 6 = 42). Still to see, on the visible desktop:
  the hardware path for Android's picture through the AppImage's Qt,
  the viewporter with a second app, and the daemon inside (only with
  the installed one uninstalled). Seen there too: the AppImage's
  window draws another icon set and smaller bar text than the
  installed one, since it has no desktop theme plugin; to be decided
  whether that stays.*
- [x] **3.4** (0.4.0) The automated start: the release workflow runs the
  AppImage offscreen against `zx-fake-daemon`, and the daemon's tests,
  in a container each of Ubuntu 24.04, Debian 13, Fedora 44 and Arch. A
  failure there holds the AppImage back, not the Arch packages. Built
  2026-12-05 (`packaging/appimage/test.sh`, the workflow's
  `appimage-start`), and **run by hand with podman in those four
  images, where it passed in each** (STATUS.md). The workflow itself
  has never run: nothing is pushed.
- [x] **3.5** (0.4.0) "Waydroid isn't installed": the notice names the
  command for this system from one table keyed by `/etc/os-release`
  (`pacman`, the waydro.id repository, `dnf`, `rpm-ostree`, Bazzite's
  `ujust configure-waydroid`). Text only. A missing tool is named by
  its project, not by a package, so it needs no table. Built ahead of
  the rest of job 3, since it needs no AppImage; the lines for systems
  other than Arch are untried.
- [x] **3.6** (0.4.0) The README and packaging.md say the tiers as they
  are; the update section and "Qt version mismatch" get the AppImage's
  case. Written 2026-12-05, with what isn't known said as such: the
  AppImage has started, and hasn't run Android anywhere.
- [ ] **3.7** (when it happens) A stable SteamOS with binder: run the
  AppImage on a Steam Deck, by a tester or the maintainer, and move
  SteamOS to tier 1 in "Targets".

## Job 4: controls (0.5.0)

- [ ] **4.1** (0.5.0) Spike: the cursor locked and relative motion from
  the desktop (pointer constraints, relative pointer) on GNOME, KDE and
  Hyprland.
- [ ] **4.2** (0.5.0) Bindings v2: keys, mouse, pad buttons, axes and
  sticks; v1 files still load.
- [ ] **4.3** (0.5.0) Analog stick, aim with the cursor locked, free
  look.
- [ ] **4.4** (0.5.0) MOBA skill pad with smart cast, edge scroll, zoom
  keys.
- [ ] **4.5** (0.5.0) Combo controls and the macro recorder.
- [ ] **4.6** (0.5.0) Several schemes per game, a hotkey to switch,
  import and export, reset, key-hint opacity.
- [ ] **4.7** (0.5.0) Gamepads through SDL3: hotplug, the controller's
  family, the editor capturing pad input. The DualSense udev rule ships
  in the Arch packages; without it buttons and sticks still work.
- [ ] **4.8** (0.5.0) Glyphs per family from PromptFont (DualSense, Xbox,
  Switch, generic), and a Controllers section.
- [ ] **4.9** (0.5.0) Real layouts for the game presets, keyboard and
  pad, each made in its game.
- [ ] **4.10** (0.5.0) Tag 0.5.0.

## Job 5: themes (0.6.0)

- [x] **5.1** (0.6.0) `Theme.qml` fed by a theme store; no literal
  durations or type sizes left in the style.
- [x] **5.2** (0.6.0) Themes as JSON files of our own roles, checked on
  load.
- [x] **5.3** (0.6.0) Built in: Catppuccin's four, Rosé Pine's three,
  Gruvbox, Everforest, Nord, Tokyo Night, Dracula, Kanagawa, each with a
  choice of accent; an Appearance section.
- [x] **5.4** (0.6.0) Custom themes from `~/.config/zx-player/themes`,
  reloaded live.
- [ ] **5.5** (0.6.0) A System theme: Qt's palette on Arch's packages
  (qtengine, qt6ct), and the settings portal's colours where the
  desktop's Qt plugins can't load (the AppImage). *Qt's palette is
  built and tested headless; open until it is seen following qtengine or
  qt6ct on the desktop, and the portal's way comes with job 3.*
- [ ] **5.6** (0.6.0) A Caelestia theme that follows
  `$XDG_STATE_HOME/caelestia/scheme.json`, and an importer for its
  scheme files. Nothing of Caelestia's or Astra Airlock's is copied in.
  *The theme is built and tested against a file of that shape; open
  until it is seen following Caelestia on the desktop. No importer yet.*
- [ ] **5.7** (0.6.0) Tag 0.6.0.

## Job 6: everyday comforts (0.7.0)

- [ ] **6.1** (0.7.0) Desktop shortcuts per app, a Settings toggle, off
  by default; `Exec` names the AppImage where that is what runs.
- [ ] **6.2** (0.7.0) Files to and from Android; "Open media folder".
- [ ] **6.3** (0.7.0) The clipboard between desktop and Android.
  *Waydroid's own clipboard service needs pyclip, an optional
  dependency of the packages since 2026-12-20. It copies and pastes on
  the window's compositor, whose clipboard didn't cross to the
  desktop's in a headless try without Android (integration doc §2.2):
  to be seen with Android, and the window may have to pass it on.*
- [ ] **6.4** (0.7.0) Backup and restore.
- [ ] **6.5** (0.7.0) Recording an app's tab with sound.
- [ ] **6.6** (0.7.0) Rotation.
- [ ] **6.7** (0.7.0) A Shortcuts page with remapping.
- [ ] **6.8** (0.7.0) Translations: the plumbing and a first language.
- [ ] **6.9** (0.7.0) Android's notifications on the desktop.
- [ ] **6.10** (0.7.0) The microphone switch and the output device.
- [ ] **6.11** (0.7.0) Location for apps.
- [ ] **6.12** (0.7.0) "ADB for your own tools" in Settings.
- [ ] **6.13** (0.7.0) An updater for the AppImage (after job 3).
- [ ] **6.14** (0.7.0) Tag 0.7.0.

## Job 7: the goal met (1.0.0)

- [ ] **7.1** (1.0.0) A tester's run on an RX 580 or GTX 1060 class
  card: an ARM game from the compatibility list at 30 fps on the counter.
- [ ] **7.2** (1.0.0) Tier 1 checked on hardware on the release
  candidate, and the automated start (3.4) green for tier 2.
- [ ] **7.3** (1.0.0) The D-Bus API reviewed and frozen (`Manager1`).
- [ ] **7.4** (1.0.0) Tag 1.0.0.

## Technical requirements for other Linux systems

The reasoning behind the tiers and job 3: what zx-player needs from a
system, what the code assumes of Arch today, and what follows. Reference,
not a list of work: the work is job 3 and nothing more.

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
- The planned cursor lock (4.1) wants Qt's private Wayland client API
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
| Waydroid, initialized, and a kernel with binder | everything | not ours to install: 3.5 names the command |
| systemd user session, session D-Bus | the daemon, the session unit | every target has it |
| polkit with an agent (`pkexec`) | images, QUIC, ARM layer, tuning | every desktop has one; minimal window managers may not |
| `curl`, `sha256sum`, `sh` | downloads, checks | everywhere |
| `bsdtar` | ARM layer (XAPK and its kin are unpacked by the daemon itself) | package names differ |
| `debugfs` | Android's version | in `/usr/sbin` on Debian (already searched) |
| `nft` | downloads over TCP | optional |
| `adb` | removing apps, XAPK/APKS/APKM and their OBB files, the navigation bar… | optional |
| Wayland or X11 desktop | the window | the window is its own Wayland compositor for Android, so an X11 desktop may do: untried |

**4. Assumptions in the code today.**

- `update.rs` asks `pacman` who owns the daemon; `appimage` and `source`
  are already kinds. Fine as it is, once the AppImage exists again.
- The adb channel needs the user to be uid 1000, Android's system uid
  (integration doc §6.21). That is the first user on every target, and
  nothing can be done without root where it isn't: stated, not fixed.
- Fedora's SELinux and Ubuntu's AppArmor: Waydroid ships its own
  policy; our root steps write only under `/var/lib/waydroid` and
  `/etc/systemd`. Unknown, and tier 2's to report.
- `install.fish` needs fish. The daemon's unit hardcodes
  `%h/.cargo/bin/zx-playerd`.
- Rubik comes from an Arch package; other systems name it differently or
  lack it. (The AppImage has it inside since 2026-12-05.)
- The icon-only buttons need a symbolic icon theme (`desktopstyle.cpp`
  looks for Adwaita, Papirus, breeze).

**5. What the AppImage changes, of what was built or planned.** Each is
folded into its own item above; none is separate work.

- **The System theme (5.5).** Planned as "follow Qt's palette, so
  qtengine and qt6ct work". Their plugins are built for the system's Qt
  and can't load into an AppImage's own. So the System theme reads the
  desktop itself: the settings portal's colour scheme and accent
  (`org.freedesktop.appearance`), then qt6ct's and KDE's colour files
  where they exist. Following Qt's palette stays as the path for system
  packages (Arch).
- **The DualSense udev rule (4.7).** Planned "in the package"; an
  AppImage installs nothing. Rely on the rules systemd and Steam ship,
  work without hidraw (buttons and sticks do), and offer the rule as a
  file with one `pkexec` step.
- **Desktop shortcuts (6.1).** `Exec` must name where the AppImage is
  now (`$APPIMAGE`), and be rewritten when it moves.
- **Fonts.** Rubik and PromptFont travel as files in the binary's
  resources, not as packages.
- **`packaging/appimage`, the AppImage's `AppRun` and its workflow
  job**, removed in `c867fcf` on 2026-12-03, come back (3.2), now with
  the private API (3.1).
- **Wording.** "Qt version mismatch", the update section and the README
  speak of pacman and the AUR; each needs the AppImage's case.
- **Nothing of the foundations (job 0) needs redoing.** Settings, the
  tuning step, the adb channel and the single window use only Qt's
  public API, D-Bus and tools every target has. The pacman hook and
  `rebuild.yml` stay, for Arch.
