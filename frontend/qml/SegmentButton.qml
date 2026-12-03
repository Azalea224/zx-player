import QtQuick
import QtQuick.Controls
import ZxPlayer.Style

// One choice of a sliding picker: its text, on the track or, while it is
// the one picked, on the thumb that slides under it (ImagesSettings.qml).
AbstractButton {
    id: segment

    checkable: true
    autoExclusive: true
    hoverEnabled: true
    leftPadding: 16
    rightPadding: 16
    implicitWidth: Math.max(64, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: 28

    contentItem: Label {
        text: segment.text
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        color: segment.checked ? Theme.accentText : segment.hovered && segment.enabled ? Theme.text : Theme.subtext

        Behavior on color {
            ColorAnimation {
                duration: Theme.durationMedium
            }

        }

    }

}
