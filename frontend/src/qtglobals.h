#pragma once

struct wl_display;

/// A protocol global of our own in place of the one Qt's compositor made
/// for the same interface, which Qt owns and which can't be removed:
/// clients are shown only ours. A display has one filter for its globals,
/// so every such global goes through here.
namespace QtGlobals {

/// From now on `display`'s clients see, of the globals of `interface`,
/// only those whose user data is `ours`.
void showOnlyOurs(wl_display *display, const char *interface, void *ours);

/// `ours` is gone: before its global is destroyed, or after the display
/// was.
void forget(void *ours);

} // namespace QtGlobals
