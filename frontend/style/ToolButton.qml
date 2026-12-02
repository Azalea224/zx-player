import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T

// A bare button, mostly an icon: shaded while hovered, tinted with the
// accent while checked.
T.ToolButton {
    id: control

    readonly property color ink: !enabled ? Theme.faint : checked ? Theme.accent : Theme.text

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding)
    padding: 6
    spacing: 6
    icon.width: 18
    icon.height: 18
    icon.color: ink

    contentItem: IconLabel {
        spacing: control.spacing
        mirrored: control.mirrored
        display: control.display
        icon: control.icon
        text: control.text
        font: control.font
        color: control.ink
    }

    background: Rectangle {
        implicitWidth: Theme.controlHeight
        implicitHeight: Theme.controlHeight
        radius: Theme.radiusControl
        color: control.down ? Theme.controlHover : control.checked ? Theme.tint(Theme.accent, 0.16) : control.hovered && control.enabled ? Theme.control : "transparent"
        border.width: control.visualFocus ? 2 : 0
        border.color: Theme.accent
    }

}
