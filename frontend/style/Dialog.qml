import QtQuick
import QtQuick.Templates as T

T.Dialog {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset, contentWidth + leftPadding + rightPadding, implicitHeaderWidth, implicitFooterWidth)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset, contentHeight + topPadding + bottomPadding + (implicitHeaderHeight > 0 ? implicitHeaderHeight + spacing : 0) + (implicitFooterHeight > 0 ? implicitFooterHeight + spacing : 0))
    padding: 18
    topPadding: 8

    background: Rectangle {
        radius: Theme.radiusPage
        color: Theme.card
        border.width: 1
        border.color: Theme.outlineStrong
    }

    header: Label {
        text: control.title
        visible: control.title !== ""
        elide: Label.ElideRight
        font.weight: Font.DemiBold
        font.pixelSize: Theme.textTitle
        padding: 18
        bottomPadding: 6
    }

    footer: DialogButtonBox {
        visible: count > 0
    }

    T.Overlay.modal: Rectangle {
        color: Theme.tint(Theme.window, 0.65)
    }

    T.Overlay.modeless: Rectangle {
        color: "transparent"
    }

}
