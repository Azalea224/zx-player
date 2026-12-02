import QtQuick
import QtQuick.Templates as T

T.Popup {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset, contentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset, contentHeight + topPadding + bottomPadding)
    padding: Theme.pad

    background: Rectangle {
        radius: Theme.radiusCard
        color: Theme.card
        border.width: 1
        border.color: Theme.outlineStrong
    }

    T.Overlay.modal: Rectangle {
        color: Theme.tint(Theme.window, 0.6)
    }

    T.Overlay.modeless: Rectangle {
        color: "transparent"
    }

}
