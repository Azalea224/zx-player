import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Style

// Installs and removals as rows (docs/frontend.md, "Install", "Uninstall").
// The rows are the change queue's. Finished ones close by themselves after
// a few seconds, failures stay until dismissed.
ListView {
    id: panel

    // The app's name for a package, as far as the app list knows it.
    property var nameOf: (packageName) => {
        return packageName;
    }
    // Removals need no answer in Android (the daemon removes through adb).
    property bool silentRemoval: false
    // How long a done or cancelled row stays.
    property int autoDismissMs: 5000

    signal dismissRequested(int row)

    function appName(packageName: string) : string {
        return nameOf(packageName);
    }

    implicitHeight: contentHeight
    interactive: false
    spacing: 6

    delegate: Pane {
        id: row

        required property int index
        required property string kind
        required property string label
        // "waiting", "running", "done", "cancelled" or "failed".
        required property string status
        required property string message
        // The installed package.
        required property string result
        readonly property ChangesPanel view: ListView.view as ChangesPanel
        readonly property bool finished: status !== "waiting" && status !== "running"
        readonly property string text: {
            switch (kind + "/" + status) {
            case "install/waiting":
                return qsTr("Waiting to install %1").arg(label);
            case "install/running":
                return qsTr("Installing %1…").arg(label);
            case "install/done":
                return qsTr("Installed %1").arg(view.appName(result));
            case "install/failed":
                return qsTr("Couldn't install %1: %2").arg(label).arg(message);
            case "store/waiting":
                return qsTr("Waiting to install %1").arg(label);
            case "store/running":
                return qsTr("Downloading and installing %1…").arg(label);
            case "store/done":
                return qsTr("Installed %1").arg(label);
            case "store/failed":
                return qsTr("Couldn't install %1: %2").arg(label).arg(message);
            case "remove/waiting":
                return qsTr("Waiting to uninstall %1").arg(label);
            case "remove/running":
                return view.silentRemoval ? qsTr("Uninstalling %1…").arg(label) : qsTr("Uninstalling %1: answer Android's dialog, in the open Android app's window or a new App info window").arg(label);
            case "remove/done":
                return qsTr("Uninstalled %1").arg(label);
            case "remove/cancelled":
                return qsTr("Kept %1").arg(label);
            case "remove/failed":
                return qsTr("Couldn't uninstall %1: %2").arg(label).arg(message);
            }
            return label;
        }

        width: view.width
        padding: 4
        leftPadding: 14

        Timer {
            interval: row.view.autoDismissMs
            running: row.status === "done" || row.status === "cancelled"
            onTriggered: row.view.dismissRequested(row.index)
        }

        RowLayout {
            anchors.fill: parent
            spacing: 8

            BusyIndicator {
                Layout.preferredWidth: 22
                Layout.preferredHeight: 22
                running: row.status === "running"
                visible: running
            }

            Label {
                Layout.fillWidth: true
                text: row.text
                wrapMode: Text.Wrap
                font.pixelSize: Theme.textSmall + 1
                opacity: row.status === "waiting" ? 0.7 : 1
            }

            Button {
                visible: row.finished
                flat: true
                text: qsTr("Dismiss")
                onClicked: row.view.dismissRequested(row.index)
            }

        }

        background: Rectangle {
            // Opaque: it lies over the page or an app.
            color: row.status === "failed" ? Theme.mix(Theme.card, Theme.danger, 0.14) : Theme.card
            radius: Theme.radiusCard
            border.width: 1
            border.color: row.status === "failed" ? Theme.tint(Theme.danger, 0.4) : Theme.outline
        }

    }

}
