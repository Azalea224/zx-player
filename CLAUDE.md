# zx-player

Read docs/STATUS.md first, then docs/ROADMAP.md: the work ahead in order,
as a checklist with the release each item is for. Take the next unticked
item unless the maintainer says otherwise, and tick it there once it is
built and checked.

A BlueStacks-style Android app manager for Linux. **Not an emulator.** It is a
product layer on top of Waydroid (LXC Android container), with a backend
abstraction so Redroid can be added later.

## Layout

- `daemon/`: Rust (tokio + zbus) user service. It wraps Waydroid and exposes
  our own D-Bus API on the session bus. It contains the `Backend` trait and the
  Waydroid backend.
- `frontend/`: Qt6/QML (C++). It talks **only** to our daemon, never to
  Waydroid directly.
- `docs/waydroid-integration.md`: every Waydroid interface we rely on, with
  `file:line` refs into `refs/waydroid`. Update it when we start depending on
  something new.
- `docs/api.md`: our D-Bus API (the contract between daemon and frontend).
- `docs/themes.md`: the theme file format and the palettes' credits.
- `docs/frontend.md`: the frontend's design, with its build and test
  commands.
- `docs/ROADMAP.md`: what is to be built, in order, with version targets,
  and which Linux systems are supported how far (its "Support tiers").
- `packaging/` and `.github/workflows/`: the Arch packages (`zx-player`,
  `-git`, `-bin`), the release they're published in (`release.yml`) and its
  rebuild when Arch's Qt changes (`rebuild.yml`), see `docs/packaging.md`. Arch only until the
  project is more mature (decided 2026-12-03), so the frontend may use Qt's
  private API. Other systems get one AppImage
  (`packaging/appimage`, built and tried with podman by its `podman.sh`;
  the roadmap's job 3), and nothing else: see "Portability" below. A version tag that
  is pushed publishes a release.
- `refs/waydroid`, `refs/waydroid_script`: upstream source, **read-only and
  gitignored**. Read them before designing anything that touches Waydroid.
  Don't guess its interfaces.

## Portability

**Arch first** (the maintainer, 2026-12-03): it is the only base the
maintainer can test, so it is the only one supported. The tiers are in
`docs/ROADMAP.md`. SteamOS joins Arch once its stable kernel has binder.

- Nothing is built, changed or held back for a system the maintainer
  can't test. No .deb, .rpm or Flatpak, no code path chosen by
  distribution (one table of "how to install Waydroid here" texts
  excepted), no work for a report nobody can reproduce.
- New code keeps the door open at no cost: tools are found on `PATH`,
  and a missing one is reported through a capability or a reason, never
  assumed; fonts and other assets go inside the binary; no path under
  `/usr` is taken for granted; nothing may need the desktop's own Qt
  plugins without a way that works without them.

## Identifiers and privacy

- D-Bus name `io.github.Azalea224.ZxPlayer`, object `/io/github/Azalea224/ZxPlayer`,
  interface `io.github.Azalea224.ZxPlayer.Manager1`, errors
  `io.github.Azalea224.ZxPlayer.Error.*`.
- **Never put the maintainer's real name, surname or personal domain in code,
  docs, commit messages or config.** Use `Azalea224` / `io.github.Azalea224`
  for any identifier that needs an owner.

## Licensing

- zx-player itself is GPL-3.0-or-later (`LICENSE`, chosen 2026-12-02).
- Waydroid and waydroid_script are GPL-3.0. **Never vendor or copy code from
  `refs/`** without asking first. Recording interface facts (bus names,
  signatures, CLI syntax, paths, binder transaction codes) is fine. Copying
  implementation is not.

## Conventions

- Small, conventional commits: `feat:`, `fix:`, `chore:`, `docs:`, `refactor:`,
  `test:`. **Never push.** The maintainer handles remotes and history rewrites.
- Shell snippets in docs and instructions are written for **fish**. Use `eza`,
  not `ls`.
- Daemon design rules (rationale in the integration doc §6):
  - Never D-Bus-activate `id.waydro.Container` as a side effect. Call
    `NameHasOwner` first and use `no_autostart` on proxy methods.
  - The Waydroid session runs as the transient user unit
    `zx-waydroid-session.service`, never as a child of the daemon.
  - Session paths (icons, `.desktop` files) come from the `GetSession()` dict,
    not the daemon's own environment. The one exception: with no session at
    all, `ListCachedApps` reads the launcher entries under the daemon's
    `XDG_DATA_HOME`, which the session it would start gets (integration doc
    §6.11, approved 2026-11-30).
  - Every `waydroid` CLI call has a timeout, runs in its own process group and
    is killed on timeout. Waydroid exits 0 on most errors, so parse the log
    lines.

## Trying the window: headless, never on the desktop

The maintainer's desktop (Hyprland) has their own windows on it. The
window is tried in a headless sway instead (asked for 2026-12-05):

```fish
frontend/tests/tools/headless.fish start
frontend/tests/tools/headless.fish run env QT_QUICK_BACKEND=software ~/.local/bin/zx-player --launch com.android.calculator2
frontend/tests/tools/headless.fish shot /tmp/shot.png      # look at it, read off coordinates
frontend/tests/tools/headless.fish click 1213 24           # also: scroll <x> <y> <steps>, env, stop
frontend/tests/tools/headless.fish stop
```

- It gives screenshots and real clicks, against the real daemon and a
  running Android or against the stand-in daemon on a private bus:
  `docs/frontend.md`, "Headless tests", has both and what it can't show.
- Test there whatever can be: a feature isn't "seen" until it is seen in
  a window, and the docs say which of the two it was.
- Check `pgrep -x zx-player` first: a second zx-player hands over to an
  open one. Don't stop Android or close a window the maintainer has
  open, and never use `ydotool` (it moves the desktop's own pointer).
- What only the desktop can show (the floating fit, fullscreen) is
  tried in zx-player's own window alone, named by its address
  (`hyprctl clients -j`), with any helper window on an empty workspace.

## Daemon: build, test, run (fish)

```fish
cd daemon
cargo build; and cargo test; and cargo clippy --all-targets; and cargo fmt --check

./target/debug/zx-playerd &                 # RUST_LOG=debug for more
./target/debug/zxctl status                 # also: start [--timeout <s>] | stop | apps [--json] [--cached]
                                            #       | launch <pkg> | install <apk> | remove <pkg>
                                            #       | watch (property changes + AppsChanged)
                                            #       | update (is a newer zx-player out?)
                                            #       | translation [libndk | libhoudini | remove]
                                            #       | stores [<id>]  (list the app stores, or download, check and install one)
                                            #       | adb [test | navbar-on | navbar-off | touches-on | touches-off | density [<dpi>]]  (the daemon's adb channel;
                                            #         density: Android's own at run time, 0 to reset it)
                                            #       | background [off | muted | frozen]  (Android muted or frozen for a window not in use;
                                            #         held until ^C, then undone)
                                            #       | tuning [set --density <dpi> --device <id> --reconnect on|off]
busctl --user introspect io.github.Azalea224.ZxPlayer /io/github/Azalea224/ZxPlayer
journalctl --user -u zx-waydroid-session -f # the Waydroid session's own log

../install.fish              # the daemon (cargo install, user unit, D-Bus activation
                             # file) and the frontend (~/.local), see docs/frontend.md
../install.fish --uninstall
```

- Unit tests use fakes: the app operations run against a fake `Host`
  (`src/waydroid/apps.rs`). The AppsChanged watcher's tests use real inotify
  on temp dirs, and the CLI runner's run `/bin/sh` as a stand-in `waydroid`.
  Anything that needs a live Waydroid can only be checked by hand with
  `zxctl`.
- Verify each commit builds from a clean export (`git archive`) with its own
  `CARGO_TARGET_DIR`. A shared target dir gives false results because archive
  mtimes defeat Cargo's fingerprinting.
