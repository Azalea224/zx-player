import QtQuick
import QtQuick.Templates as T

// A thin thumb that shows while it is of use.
T.ScrollBar {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding)
    padding: 3
    visible: control.policy !== T.ScrollBar.AlwaysOff
    minimumSize: orientation === Qt.Horizontal ? height / width : width / height

    contentItem: Rectangle {
        implicitWidth: control.interactive ? 6 : 3
        implicitHeight: control.interactive ? 6 : 3
        radius: width / 2
        color: control.pressed ? Theme.subtext : control.hovered ? Theme.controlDown : Theme.controlHover
        opacity: control.size < 1 && (control.active || control.policy === T.ScrollBar.AlwaysOn) ? 1 : 0

        Behavior on opacity {
            NumberAnimation {
                duration: Theme.durationMedium
            }

        }

    }

}
