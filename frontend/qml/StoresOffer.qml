import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Style

// Home's offer of an app store, while Android has none: neither the Play
// Store (an image without Google apps) nor one of the stores zx-player can
// add (docs/frontend.md, "Stores"). One button a store. A view: Main binds
// it to a StoresModel and the change queue, and the tests to plain values.
Pane {
    id: offer

    // Maps with `id`, `name`, `summary`, `reason` and `job` (ListStores).
    property var stores: []
    // Android is up, so an app can be installed now.
    property bool androidReady: false
    // The ids of the stores this window is installing or about to.
    property var pending: []

    signal installRequested(string id, string name)
    signal detailsRequested()
    signal hideRequested()

    padding: 14
    leftPadding: 18

    Buttons {
        anchors.fill: parent
        spacing: 12
        androidReady: offer.androidReady
        pending: offer.pending
        onPicked: (id, name) => {
            return offer.installRequested(id, name);
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2

            Label {
                text: qsTr("Android has no app store yet")
                font.weight: Font.DemiBold
            }

            Label {
                objectName: "offerNote"
                Layout.fillWidth: true
                text: offer.androidReady ? qsTr("This image comes without the Play Store. Add a store to get apps from.") : qsTr("This image comes without the Play Store. Start Android to add a store.")
                color: Theme.subtext
                wrapMode: Text.Wrap
            }

        }

        Repeater {
            model: offer.stores

            Button {
                id: button

                required property var modelData
                // Through the parent: a delegate can't use the offer's id.
                readonly property Buttons buttons: parent as Buttons
                readonly property bool busy: modelData.job !== "" || (buttons !== null && buttons.pending.indexOf(modelData.id) >= 0)

                objectName: "offer-" + modelData.id
                visible: modelData.reason === ""
                enabled: buttons !== null && buttons.androidReady && !busy
                text: busy ? qsTr("Installing %1…").arg(modelData.name) : modelData.name
                Accessible.name: qsTr("Install %1").arg(modelData.name)
                ToolTip.visible: hovered
                ToolTip.text: modelData.summary
                onClicked: buttons.picked(modelData.id, modelData.name)
            }

        }

        Button {
            objectName: "offerDetails"
            flat: true
            text: qsTr("About these")
            onClicked: offer.detailsRequested()
        }

        Button {
            objectName: "offerHide"
            flat: true
            text: qsTr("Hide")
            onClicked: offer.hideRequested()
        }

    }

    background: Rectangle {
        radius: Theme.radiusCard
        color: Theme.tint(Theme.info, 0.12)
        border.width: 1
        border.color: Theme.tint(Theme.info, 0.35)
    }

    // The row; its delegates reach it as their parent.
    component Buttons: RowLayout {
        property bool androidReady: false
        property var pending: []

        signal picked(string id, string name)
    }

}
