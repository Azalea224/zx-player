import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T

// A field with its choices in a card that opens under it.
T.ComboBox {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding, implicitIndicatorHeight + topPadding + bottomPadding)
    leftPadding: 12
    rightPadding: 34

    delegate: ItemDelegate {
        required property var model
        required property int index
        // The popup's list, which has the box's text role: a delegate is
        // a component of its own, outside this file's ids.
        readonly property var list: ListView.view

        width: ListView.view.width
        text: list ? model[list.textRole] : ""
        highlighted: ListView.view.currentIndex === index
    }

    indicator: ColorImage {
        x: control.width - width - 12
        y: (control.height - height) / 2
        width: 12
        height: 12
        sourceSize: Qt.size(12, 12)
        color: control.enabled ? Theme.subtext : Theme.faint
        source: "qrc:/qt-project.org/imports/QtQuick/Controls/Basic/images/double-arrow.png"
        fillMode: Image.PreserveAspectFit
    }

    contentItem: Text {
        text: control.displayText
        font: control.font
        color: control.enabled ? Theme.text : Theme.faint
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    background: Rectangle {
        implicitWidth: 140
        implicitHeight: Theme.controlHeight
        radius: Theme.radiusControl
        color: control.down ? Theme.controlHover : control.hovered && control.enabled ? Theme.control : Theme.page
        border.width: control.visualFocus ? 2 : 1
        border.color: control.visualFocus ? Theme.accent : Theme.outlineStrong
    }

    popup: T.Popup {
        y: control.height + 4
        width: control.width
        height: Math.min(contentItem.implicitHeight + topPadding + bottomPadding, 320)
        topMargin: 6
        bottomMargin: 6
        padding: 6

        contentItem: ListView {
            readonly property string textRole: control.textRole

            clip: true
            implicitHeight: contentHeight
            model: control.delegateModel
            currentIndex: control.highlightedIndex
            spacing: 2
        }

        background: Rectangle {
            radius: Theme.radiusCard
            color: Theme.card
            border.width: 1
            border.color: Theme.outlineStrong
        }

    }

}
