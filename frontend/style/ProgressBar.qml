import QtQuick
import QtQuick.Templates as T

// A thin pill; without a known amount, a piece of it travels.
T.ProgressBar {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding)

    contentItem: Item {
        implicitWidth: 160
        implicitHeight: 6
        clip: true

        Rectangle {
            id: bar

            height: parent.height
            radius: height / 2
            color: Theme.accent
            width: control.indeterminate ? parent.width * 0.3 : parent.width * control.position
            x: 0

            SequentialAnimation on x {
                running: control.indeterminate && control.visible
                loops: Animation.Infinite

                NumberAnimation {
                    from: -bar.width
                    to: control.width
                    duration: Theme.durationCycle
                    easing.type: Easing.InOutSine
                }

            }

        }

    }

    background: Rectangle {
        implicitWidth: 160
        implicitHeight: 6
        radius: height / 2
        color: Theme.control
    }

}
