# Android's compositor: Qt Wayland Compositor or our own

Status: **decided (2026-12-01): A, Qt Wayland Compositor**, as
recommended below, and checked by the spike F7a the same day (results at
the end).
zx-player's own license, chosen on 2026-12-02, is GPL-3.0-or-later
(see A, License).

F7 (frontend.md) shows Android inside zx-player's window, so something in
zx-player must be the Wayland compositor that Android's hwcomposer draws to
(integration doc §6.16). This compares the ways to have one, recommends one,
and says how to check it before building on it.

## What Android needs from it

From the hwcomposer's source (android_hardware_waydroid, `lineage-20` at
`a575cfc`, `hwcomposer/`), interface facts only, not yet checked on
hardware:

* **A compositor's full work, not a single picture.** Every Android layer
  (the app, the status bar, a dialog, the keyboard) is a surface of its own,
  a subsurface of its window's surface (`wayland-hwc.cpp:712`). Each has a
  position, a viewport that crops and scales its buffer (`:363`), a buffer
  transform that can rotate or flip it (`:342`), an opaque region and an
  input region. Android attaches and commits new buffers per layer, and
  waits for the compositor to release a buffer before reusing it. So the
  compositor composes a tree of subsurfaces with crops, scales and
  rotations, every frame.
* **Required:** `wl_compositor` (surfaces, regions), `wl_subcompositor`,
  `wl_shm` (the buffers with `ro.hardware.gralloc=default`, as on the
  verification machine), `wl_output`, `wl_seat` (pointer, keyboard, touch),
  and `xdg_wm_base` (toplevels with title, app id, maximize, minimize,
  configure and close) or else `wl_shell` (§6.16).
* **Used when offered:** `wp_viewporter` (the layers' crops and scales;
  what the hwcomposer does without it is unchecked),
  `zwp_linux_dmabuf_v1` (the buffers on machines where Android uses the
  GPU, gralloc `gbm` or `cros`), `wp_presentation` (frame timing feedback,
  `hwcomposer.cpp:420`), `zwp_pointer_constraints_v1` and
  `zwp_relative_pointer_manager_v1` (pointer capture, which games use for
  mouse look, `WaydroidWindow.cpp:83-93`), `wl_data_device_manager` (the
  clipboard), `wp_fractional_scale_manager_v1`,
  `zwp_idle_inhibit_manager_v1` and `zwp_tablet_manager_v2`.
* **Not used:** frame callbacks (`wl_surface.frame`). Android paces its
  own frames.

## What zx-player needs from it

* Android's windows as items in the Qt Quick window: one tab per
  toplevel, scaled to fit (frontend.md, F7).
* Touches of its own making, up to Android's 10 points, for the mouse as a
  finger and for the controls (F8), and the keyboard, with mapped keys
  held back.
* The life cycle decided on 2026-12-01: Android stops with the window.
* The clipboard, shared with the desktop's (frontend.md, "The
  clipboard").
* Later: pointer capture for mouse look, gamepads.

## The options

### A. Qt Wayland Compositor, in the window's process

Qt's compositor module (package `qt6-wayland`) runs inside the frontend.
Android's toplevels arrive as `QWaylandXdgToplevel`s and show as
`ShellSurfaceItem`s in the tabs. Qt composes each surface tree in the Qt
Quick scene we already have, with subsurfaces, `wp_viewporter`
(`QWaylandViewporter`), `wl_shm`, and dmabufs through its EGL hardware
integration. Touches go through `QWaylandSeat::sendTouchPointPressed`,
`…Moved`, `…Released` and `sendTouchFrameEvent`; keys through
`sendKeyEvent`.

* **We write:** the compositor's QML (a few types), the tab logic, the
  input mapping. No protocol code.
* **Missing:** pointer capture (`zwp_pointer_constraints_v1`,
  `zwp_relative_pointer_manager_v1`): later, as an extension of ours
  (`QWaylandCompositorExtensionTemplate`). Not confirmed from Qt's
  documentation, for the spike to check: buffer transforms,
  `wp_presentation`, fractional scale.
* **License:** GPL-3.0 or commercial, per Qt's documentation (only Qt's
  Wayland integration plugin is LGPL). The frontend, as built, links it,
  so whoever distributes the frontend must do so under GPL-3.0's terms,
  with its source. zx-player's own files can still carry any
  GPL-3.0-compatible license the maintainer chooses (GPL-3.0-or-later like
  Waydroid, or MIT or Apache-2.0), and the daemon, a separate program over
  D-Bus, isn't affected. (A reading of the licenses, not legal advice.)

### B. Our own, in the window's process

* **B1, on libwayland-server alone (MIT).** We implement every protocol
  above: surfaces and their state, subsurfaces, regions, shm pools and
  buffer release, outputs, the seat with an xkb keymap, xdg-shell,
  viewporter, dmabuf import into Qt's renderer, and drawing each surface
  tree in Qt Quick with its crops, scales and transforms. Thousands of
  lines of our own, where a mistake shows as a stalled or garbled Android
  screen, all to be tested and kept up by us.
* **B2, on wlroots (MIT).** wlroots implements the protocols and composes
  the scene (`wlr_scene`) into a buffer, which we hand to Qt Quick as a
  texture, with wlroots' event loop run from Qt's. Less of our own code,
  but wlroots changes its C API with every 0.x release, and two renderers
  share one process.

### C. Our own, in a process of its own (Rust, Smithay)

A small compositor on Smithay (MIT; the library behind niri and COSMIC's
compositor), in Rust like the daemon, run beside the session. It composes
Android's windows into buffers and passes them to the window (dmabufs, or
memfds with Android's software rendering) over a socket of ours, with
damage, and takes touches and keys back the same way.

* **We write:** the compositor's glue on Smithay, the frame hand-over and
  the input channel on both sides, and the window's item that shows the
  frames.
* **What it gives besides the license:** the compositor can outlive the
  window. A crash of the window wouldn't take Android down, and Android
  could keep running with the window closed later (not wanted now).
  Smithay also has pointer capture and the clipboard.
* **Cost:** a second process and a protocol of our own between it and the
  window, one more copy per frame with software rendering, and Smithay
  changes its API before 1.0.

## Compared

| | A: Qt | B1: libwayland | B2: wlroots | C: Smithay |
|---|---|---|---|---|
| License of what we link | GPL-3.0 or commercial | MIT | MIT | MIT |
| Protocol code of ours | none | all of it | glue | glue |
| Drawing Android's layers | Qt Quick | ours, in Qt Quick | wlroots, then Qt | Smithay, then across to the window |
| Our own touches | `QWaylandSeat` | ours | wlroots' seat | Smithay's seat |
| Pointer capture (later) | an extension of ours | ours | built in | built in |
| API that can break us | Qt's (stable) | libwayland's (stable) | each wlroots 0.x | Smithay before 1.0 |
| New dependency | `qt6-wayland` | none | wlroots | Smithay (crates) |
| Effort | least | most | medium | medium to large |
| Android outlives the window | no | no | no | possible later |

## Recommendation

**A, if GPL-3.0 for the frontend as built is acceptable.** Android's
hwcomposer needs a whole compositor, with layer trees, crops, scales,
rotations, buffer release, and dmabufs on GPU machines. Qt Wayland
Compositor has all of it except pointer capture, draws into the Qt Quick
scene the window already is, and has the touch injection F7 and F8 need.
A custom compositor would buy freedom from the GPL with code that
Android's display then depends on.

**If the frontend must stay free of GPL code: C, not B.** Smithay covers
the protocols, in the daemon's language, and its own process could later
let Android outlive the window. B1 is the most code of all, and B2 puts
wlroots' changing C API inside the Qt process.

## How to check it before deciding

**F7a, a spike by hand for A** (cheap; the maintainer's go, since it
restarts Android, and `qt6-wayland` installed by the maintainer):
a minimal compositor in QML, run with Qt's `qml` tool or a scratch
build, and a Waydroid session started on its socket. It checks:

* Android draws, with its layers in place: status bar, app, dialogs,
  keyboard.
* Crops, scales and rotations: an app with video, and a rotated one.
* No stalls over minutes of animation, so buffers come back as they
  should.
* Touches from the mouse: tap, long press, drag, two fingers.
* The keyboard, and the first configure fixing Android's screen at
  1280×720.
* CPU at idle and while an app animates, against Android on the desktop.
* What happens when the compositor quits: the hwcomposer's abort, its
  error file, the session (§6.16).

If it fails on something Qt lacks, decide between an extension of ours
in A and moving to C. If A is ruled out by the license, a spike for C
instead: a minimal Smithay compositor that shows Android's frames in a
window and takes touches.

### F7a: how it runs

Throwaway code in the session's scratchpad, not in the repository; what
it finds goes into the integration doc (§6.16, §7) and here.

1. **The compositor:** one QML file for Qt's `qml` tool, or a scratch C++
   build if Qt's touch calls aren't reachable from QML. It serves the
   socket `zx-player-spike` in `XDG_RUNTIME_DIR` with xdg-shell, the
   viewporter and a seat, configures each Android toplevel at 1280×720,
   shows the newest one, turns the mouse into touch point 0, can play a
   scripted list of touches (tap, long press, drag, two fingers), and logs
   each surface with its subsurfaces, viewports and transforms.
2. **Where:** nested in a headless `cage`, so nothing shows on the
   maintainer's screen, with `grim` for screenshots. On the maintainer's
   desktop afterwards, if they want to try it by hand.
3. **Android:** stopped first (`zxctl stop`), then a session on the spike's
   socket as a transient user unit of its own (`systemd-run --user`, with
   the session's environment and `WAYLAND_DISPLAY=zx-player-spike`). The
   installed daemon sees it as an external session. Apps opened with
   `waydroid app launch`; adb (STATUS.md) for what Android logs.
4. **The checks** listed above, with CPU from `/proc` for the spike, and
   for Android's composer and SurfaceFlinger.
5. **The quit:** the compositor killed while Android runs, then the
   hwcomposer's error file, adb's logcat and the session's state.
6. **Afterwards:** the spike's session stopped, Android started again as
   before with `zxctl start` unless the maintainer says otherwise, adb's
   server stopped, the socket gone.

### F7a: results (2026-12-01)

Run as planned, on the verification machine (integration doc §7, "Android
in a compositor of our own"). **Qt Wayland Compositor holds up.** Android
draws in it at 1280×720, takes taps, drags, long presses and two fingers
from `QWaylandSeat`, keeps drawing for minutes without a stall, and the
compositor costs about 4 % of a core while Android animates. What F7 takes
from it:

* **Keys:** forward the desktop's scan codes (`QKeyEvent::nativeScanCode()`
  through `QWaylandSeat::sendKeyPressEvent` and `sendKeyReleaseEvent`),
  never `sendKeyEvent(qtKey)`: Qt's table turns digits into
  `KEY_NUMERIC_*` codes, which the hwcomposer drops. Controls that press
  keys (F8) send evdev codes the same way.
* **The viewporter** comes from C++, having no QML type. `wp_presentation`
  stays off until Qt's QML type attaches; it would only re-time Android's
  vsync.
* **`set_desync`** is unimplemented in Qt, with no effect with one layer.
  To watch where Android uses the GPU and sends several layers as
  dmabufs (offered since 2026-12-02, frontend.md, "GPU buffers"), not
  checked here.
* **The session stops with the window,** as decided: after the compositor
  quit, Android stayed `RUNNING` and `Ready` with no display, its composer
  failing in a loop.
* **Android's on-screen keyboard** came up on a text field although keys
  were coming in. F7 may turn off Android's setting that shows it with a
  physical keyboard.
