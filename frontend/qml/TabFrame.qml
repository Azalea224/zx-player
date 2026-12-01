import QtQuick
import QtQuick.Controls

// A tab's background in the top bar: the current tab in a rounded outline
// of the desktop's highlight, another one shaded while hovered
// (docs/frontend.md, F7).
Rectangle {
    required property TabButton tab

    radius: 6
    color: tab.hovered && !tab.checked ? tab.palette.button : "transparent"
    border.width: tab.checked ? 1 : 0
    border.color: tab.palette.highlight
}
