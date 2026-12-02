import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Style

// One app in the grid: its icon and name (docs/frontend.md, "App grid").
// The properties are the model's roles.
AbstractButton {
    id: tile

    required property string packageName
    required property string name
    required property url iconUrl
    // What is being done to the app: "" or "opening".
    required property string busy
    // The grid's current item, while the grid has the keyboard.
    property bool current: false
    // Just installed: shown for a moment.
    property bool flashing: false
    // The tile has a menu: a right click or its "⋮" button opens it.
    property bool hasMenu: false
    readonly property bool hasIcon: image.status === Image.Ready

    signal menuRequested(Item at)

    text: name
    hoverEnabled: true
    focusPolicy: Qt.NoFocus
    topPadding: 16
    bottomPadding: 10
    leftPadding: 8
    rightPadding: 8
    implicitWidth: 116
    implicitHeight: 116
    opacity: enabled ? 1 : 0.5

    TapHandler {
        acceptedButtons: Qt.RightButton
        enabled: tile.hasMenu
        onTapped: tile.menuRequested(tile)
    }

    ToolButton {
        objectName: "more"
        anchors.top: parent.top
        anchors.right: parent.right
        visible: tile.hasMenu && (tile.hovered || tile.current)
        text: "⋮"
        Accessible.name: qsTr("More for %1").arg(tile.name)
        onClicked: tile.menuRequested(this)
    }

    contentItem: ColumnLayout {
        spacing: 10

        // Android's own icon, shaped by Android (round on this image).
        Item {
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredWidth: 52
            Layout.preferredHeight: 52

            Image {
                id: image

                anchors.fill: parent
                source: tile.iconUrl
                sourceSize: Qt.size(104, 104)
                fillMode: Image.PreserveAspectFit
                asynchronous: true
                visible: tile.hasIcon
            }

            // Without an icon: the name's first letter.
            Rectangle {
                anchors.fill: parent
                radius: width / 2
                visible: !tile.hasIcon
                color: Theme.control

                Label {
                    anchors.centerIn: parent
                    text: tile.name.charAt(0).toUpperCase()
                    font.pointSize: Application.font.pointSize * 1.5
                }

            }

            BusyIndicator {
                objectName: "spinner"
                anchors.centerIn: parent
                running: tile.busy !== ""
                visible: running
            }

        }

        // One line: long names end in an ellipsis.
        Label {
            Layout.fillWidth: true
            Layout.fillHeight: true
            text: tile.name
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignTop
            elide: Text.ElideRight
        }

    }

    background: Rectangle {
        radius: Theme.radiusCard
        color: tile.down ? Theme.controlHover : tile.flashing ? Theme.tint(Theme.accent, 0.3) : tile.hovered ? Theme.control : Theme.card
        border.width: tile.current ? 2 : 1
        border.color: tile.current || tile.flashing ? Theme.accent : tile.hovered ? Theme.outlineStrong : Theme.outline

        Behavior on color {
            ColorAnimation {
                duration: 120
            }

        }

    }

}
