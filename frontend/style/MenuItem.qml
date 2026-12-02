import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T

T.MenuItem {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding)
    padding: 6
    horizontalPadding: 10
    spacing: 8
    icon.width: 16
    icon.height: 16
    icon.color: enabled ? Theme.text : Theme.faint

    contentItem: IconLabel {
        spacing: control.spacing
        mirrored: control.mirrored
        display: control.display
        alignment: Qt.AlignLeft
        icon: control.icon
        text: control.text
        font: control.font
        color: control.enabled ? Theme.text : Theme.faint
    }

    background: Rectangle {
        implicitWidth: 188
        implicitHeight: 32
        radius: 8
        color: control.down ? Theme.controlHover : control.highlighted ? Theme.control : "transparent"
    }

}
