import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// Android's state across the top of the window, with Start or Stop
// (docs/frontend.md, "States"). `frozen` is Android's normal idle state,
// never "off".
ToolBar {
    id: header

    required property bool available
    required property string daemonState
    required property bool ready
    required property bool busy
    readonly property string headline: {
        if (!available)
            return qsTr("zx-player service not available");

        switch (daemonState) {
        case "unavailable":
            return qsTr("Waydroid is not installed");
        case "uninitialized":
            return qsTr("Waydroid is not set up");
        case "stopped":
            return qsTr("Android is off");
        case "starting":
            return qsTr("Starting Android…");
        case "running":
            return ready ? qsTr("Android is running") : qsTr("Android is booting…");
        case "frozen":
            return qsTr("Android is idle");
        case "stopping":
            return qsTr("Stopping Android…");
        }
        return daemonState;
    }
    readonly property bool canStart: available && daemonState === "stopped"
    readonly property bool canStop: available && (daemonState === "running" || daemonState === "frozen")
    readonly property bool working: available && (busy || daemonState === "starting" || daemonState === "stopping" || (daemonState === "running" && !ready))

    signal startRequested()
    signal stopRequested()

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: 12
        anchors.rightMargin: 6
        spacing: 8

        Label {
            Layout.fillWidth: true
            text: header.headline
            elide: Text.ElideRight
            font.bold: true
        }

        BusyIndicator {
            Layout.preferredWidth: 28
            Layout.preferredHeight: 28
            running: header.working
            visible: running
        }

        Button {
            objectName: "action"
            visible: header.canStart || header.canStop
            enabled: !header.busy
            text: header.canStart ? qsTr("Start Android") : qsTr("Stop Android")
            onClicked: header.canStart ? header.startRequested() : header.stopRequested()
        }

    }

}
