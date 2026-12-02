import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T

// A tab: the current one is a filled pill.
T.TabButton {
    id: control

    readonly property color ink: checked ? Theme.accentText : Theme.text

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding)
    padding: 6
    horizontalPadding: 12
    spacing: 6
    icon.width: 16
    icon.height: 16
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
        implicitHeight: 32
        radius: Theme.radiusControl
        color: control.checked ? Theme.accent : control.down ? Theme.controlHover : control.hovered ? Theme.control : "transparent"
    }

}
