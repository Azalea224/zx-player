import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T

T.ItemDelegate {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding)
    padding: 8
    horizontalPadding: 10
    spacing: 8
    icon.width: 16
    icon.height: 16
    icon.color: Theme.text

    contentItem: IconLabel {
        spacing: control.spacing
        mirrored: control.mirrored
        display: control.display
        alignment: control.display === IconLabel.IconOnly || control.display === IconLabel.TextUnderIcon ? Qt.AlignCenter : Qt.AlignLeft
        icon: control.icon
        text: control.text
        font: control.font
        color: control.highlighted ? Theme.accentText : Theme.text
    }

    background: Rectangle {
        implicitWidth: 100
        implicitHeight: 34
        radius: 8
        color: control.highlighted ? Theme.accent : control.down ? Theme.controlHover : control.hovered ? Theme.control : "transparent"
    }

}
