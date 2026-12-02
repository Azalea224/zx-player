import QtQuick
import QtQuick.Templates as T

T.Menu {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset, contentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset, contentHeight + topPadding + bottomPadding)
    margins: 0
    padding: 6
    overlap: 1

    delegate: MenuItem {
    }

    contentItem: ListView {
        implicitHeight: contentHeight
        model: control.contentModel
        interactive: Window.window ? contentHeight + control.topPadding + control.bottomPadding > control.height : false
        clip: true
        currentIndex: control.currentIndex
    }

    background: Rectangle {
        implicitWidth: 200
        implicitHeight: 36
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
