
Android apps expect fingers on a touch screen. zx-player turns your
mouse and keyboard into those fingers, and lets you map keys to places
on the screen for games.

## Without any setup

- **The mouse is a finger.** A click is a tap, a drag is a swipe.
- **The wheel** scrolls. **Ctrl and the wheel** pinches (zoom).
- **The keyboard** types into Android.
- **The rail** beside an app has Back, Android's home, volume,
  screenshot, fullscreen and Controls.

Two things about the rail on the Android 13 image: Back does nothing on
an app's first screen, so use the tab's close button to leave an app;
and Android's home closes every app tab, since each tab is an app
Android shows.

## Key mapping

Each app has its own set of controls, a "profile". A control ties a key
to something a finger does at a place on Android's screen:

| Control | What it does |
|---|---|
| **Tap** | Holds a finger down at its place for as long as the key is held |
| **D-pad** | Four keys (W, A, S, D when added) that steer one finger around a centre, like a thumb on an on-screen joystick. It glides toward the held direction, and diagonals work |
| **Swipe** | Runs a finger from a start to an end once per press |
| **Repeat** | Taps again and again while the key is held (10 a second) |

Up to seven mapped controls can be held at once; with the mouse's
finger and a pinch that makes Android's ten.

### The editor

Open an app, then press **Controls** on the rail. A bar appears over the
app; Android gets no input while you edit.

- **Add** a Tap, D-pad, Swipe or Repeat: it appears in the middle of the
  screen and waits for the key you want (a D-pad starts with W, A, S,
  D).
- **Drag** a control's marker onto the game's button. Drag a D-pad's
  handle to set how far the finger reaches; drag a swipe's end to where
  it should go.
- **Click a control's key** to give it another one. Escape keeps the old
  key.
- **Delete** (or the Delete key) removes the selected control.
- **Done** (or Escape) closes the editor.

Everything is saved as you go, per app, in
`~/.config/zx-player/controls/<package>.json`.

Two switches in the bar belong to the app as well:

- **Mouse as a finger** (on by default). Off, the mouse reaches Android
  as a real mouse pointer, for apps that support one; there is no pinch
  then.
- **Show while playing:** draws the controls faintly over the app while
  you play.

### Presets

**Presets** in the editor's bar offers ready-made layouts so you don't
start from nothing: five general ones (pan with WASD, a stick with
action buttons, twin-stick, a row of taps, swipes on the arrow keys) and
starting layouts for thirteen well-known games. When a game has one, the
editor offers it.

They are **starting points to adjust**, not the games' real button
positions: none was checked against its game. Load one, then drag each
control onto the button it belongs to.

### Limits

- Keyboard and mouse only. Gamepads and mouse-look (aiming with the
  mouse in shooters) are not built yet.
- A key means the key with that label on your layout, so a profile made
  on QWERTY uses the same letters on AZERTY, in other places on the
  keyboard.
- In 0.3.0, moving the mouse while holding a D-pad key can cancel the
  D-pad's finger, and a click can make the game ignore the pad until its
  key is pressed again. This is fixed in 0.4.0, seen in Honkai: Star
  Rail.
- Honkai: Star Rail ignores a held D-pad key after a loading screen
  until it is pressed again. That is the game's doing.
- To see where your controls really touch, 0.4.0 and later have
  `zxctl adb touches-on` (it needs `android-tools`): Android then draws
  every finger and a bar of coordinates along the top, also across
  restarts, until `zxctl adb touches-off`.

## Display settings that matter for games

Settings, **Display**. Most of these take effect **from Android's next
start**: stop and start Android (the power button in the top bar) after
changing them.

### Android's screen shape

*Since 0.4.0.* Games lay their buttons out for a 16:9 screen, and
some (Honkai: Star Rail is one) don't cope with the screen changing
shape while they run: mapped controls then land beside the buttons. So
Android's screen is **16:9 by default**, whatever shape the window has.
The picture is scaled to the window. A tiled, maximized or fullscreen
window of another shape gets bars at the sides or at top and bottom; a
floating window takes the screen's shape itself (next section).

The other choice, the **window's shape**, fills the window. Games move
their buttons when the shape changes; zx-player moves your controls to
match by a rule that fits how most games scale, but it is a guess, and
you may have to drag controls back into place.

In 0.3.0, Android's screen always has the window's shape. If your
controls are off after a resize there, set them up at the window size
you play at, and start Android at that size.

With the 16:9 shape at 2560 × 1440, mapped controls lined up in Honkai:
Star Rail both windowed and fullscreen on the test machine. The moving
controls of the window's shape did not match that game.

### Fit a floating window to Android's screen

*Since 0.4.0, on by default.* While an app shows and the screen's
shape is 16:9, a floating window takes that shape about half a second
after you resize it, so no bars are left: change its width and its
height follows, and the other way round. Tiled, maximized and fullscreen
windows keep the size the desktop gave them.

How a window learns that it floats differs by desktop. It has been seen
working on Hyprland only, where zx-player asks Hyprland to resize its
own window (through `hyprctl`). Sway, i3, niri and the usual stacking
desktops (GNOME, KDE Plasma, Xfce and others) are written for and
untested; on other tiling window managers the window never resizes
itself. Turn the switch off if it gets in your way.

### Android's resolution

How many pixels Android draws. Fewer pixels are less work for the
graphics card.

- **The window's size** (or 75 % or 50 % of it): follows the size the
  window has when Android starts.
- **A fixed resolution:** since 0.4.0, with the 16:9 shape,
  exactly 1280 × 720, 1600 × 900, 1920 × 1080, 2560 × 1440 or
  3840 × 2160, scaled to fit the window whatever its size. With a fixed
  resolution nothing about Android's screen changes when you resize or
  go fullscreen, which is the steadiest choice for games with mapped
  controls. (0.3.0 offers 720p, 1080p and 1440p, in the window's shape.)

### Frame rate limit

The most frames a second Android is told its screen shows: 30, 60, 90,
120, or the monitor's own rate. A lower limit keeps the machine cooler
and quieter. Many games top out at 60 anyway.

### Show frames per second

Puts a number at the foot of the rail: how many frames a second the app
is drawing.

### Android's screen follows the window

Off by default. On, Android's screen takes the window's new size after a
resize and apps lay themselves out again; off, the screen keeps its
size and the picture is scaled. It has nothing to do when a fixed
resolution is set. With waydroid-nvidia it also needs **Reconnect the
display on a new size** (see [[Nvidia]]).

### Screen density

How large Android draws everything: a lower number fits more on the
screen, a higher one makes everything bigger.

Since 0.4.2, with adb installed (the package
`android-tools`) a pick takes effect at once while Android runs,
without your password, and Android keeps it; picked while Android is
off, it takes when Android next comes up. **Android's own** takes the
density out again. If a density was also set the older way (below), a
line under the control says so and **Apply** takes that one out too.
From a terminal: `zxctl adb density 320`, `zxctl adb density 0` for
Android's own, and `zxctl adb density` to see what Android has.

Without adb, and in 0.4.1 and before, the pick waits for **Apply**,
which stops Android and asks for your password; it holds from
Android's next start. A density set over adb wins over one set this
way.

Neither way has been confirmed on hardware yet: both are built and
tested against stand-ins only.

### Device profile

Since 0.4.2. The phone Android says it is: **The
image's own**, or one of a few recent flagships (a Pixel 7 Pro, a
Galaxy S23 Ultra, a OnePlus 11, a ROG Phone 7). Some games offer their
higher graphics settings, or 90 and 120 frames a second, only on models
they know. Only the brand, the maker and the model's name change; the
rest of what Android says about itself stays the image's.

It is applied with **Apply**, which stops Android and asks for your
password, and holds from Android's next start. **It has not been
confirmed on hardware that Android takes the profile, or that any game
then offers more**. **The image's own** takes it out again, the same
way.

### Android's navigation bar

Hides the bar with Back, Home and Recents that Android draws under
every app, so apps get that space; the rail's Back and Android home do
its work. It takes effect at once and needs adb (the package
`android-tools`).

### Share the clipboard with Android

Since 0.4.3. Text you copy on your computer can be pasted in Android's
apps, and text you copy in an Android app can be pasted on your
computer. It is text only, and there is nothing to install for it.
Android gets what you copied elsewhere once you use zx-player's window
again, not while it is in the background.

It is on unless you turn it off (Settings, Display). While it is on,
Android's apps can read what you last copied on your computer whenever
the window is in use, a password included: turn it off if you don't
want that. It needs an Android image from March 2025 or newer.

## Other things that help games

- **GameMode while an app is open** (Settings, Performance): asks
  [GameMode](https://github.com/FeralInteractive/gamemode), where it is
  installed, to keep the processor at full speed while an Android app is
  open. Off unless you turn it on. Since 0.4.2 it has
  been tried against the real GameMode service: zx-player registers
  while an app is open and leaves again. GameMode itself changes the
  processor's settings only for users in the group `gamemode`
  (`sudo usermod -aG gamemode $USER`, then log in again); the row in
  Settings says so when you are not in it.
- **Rest Android while this window isn't in use** (Settings,
  Performance, since 0.4.2): with an app open and
  another window in front, Android's sound is muted after a minute and
  Android is frozen after five, so it uses no processor. Coming back to
  the window thaws it and brings the sound back, in that order. Off
  unless you turn it on. Nothing is frozen while an app installs, a
  store downloads or Android starts. Muting needs adb (the package
  `android-tools`); without it Android is only frozen, and the row says
  so. A frozen Android plays nothing and downloads nothing: leave it
  off for a game that should go on in the background. **It has not
  been tried against a running Android yet.**
- **A translation layer** for ARM-only games:
  [[ARM translation|ARM-translation]].
- **Hardware rendering** on Nvidia cards: [[Nvidia]].
