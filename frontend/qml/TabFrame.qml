import QtQuick
import QtQuick.Controls
import ZxPlayer.Style

// A tab's background in the top bar: the current tab is a pill filled with
// the accent, another one is shaded while hovered (docs/frontend.md, F7).
Rectangle {
    required property TabButton tab

    radius: height / 2
    color: tab.checked ? Theme.accent : tab.down ? Theme.controlHover : tab.hovered ? Theme.control : "transparent"
}
