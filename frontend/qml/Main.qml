import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Core

ApplicationWindow {
    id: window

    // Where Android is, for the main area (docs/frontend.md, "States").
    readonly property string situation: {
        if (!DaemonClient.available)
            return "noDaemon";

        if (DaemonClient.state === "running")
            return DaemonClient.ready ? "ready" : "booting";

        if (DaemonClient.state === "frozen")
            return "ready";

        return DaemonClient.state;
    }
    // What the main area says in each situation.
    readonly property var contents: ({
        "noDaemon": {
            "title": qsTr("The zx-player service isn't running"),
            "body": qsTr("zx-player needs its background service, zx-playerd. From the zx-player source tree, install it with:"),
            "command": "./install.fish"
        },
        "unavailable": {
            "title": qsTr("Waydroid isn't installed"),
            "body": qsTr("zx-player runs Android apps through Waydroid. Install it with your distribution's package manager, then set it up with:"),
            "command": "sudo waydroid init"
        },
        "uninitialized": {
            "title": qsTr("Waydroid isn't set up"),
            "body": qsTr("Waydroid needs Android's system images once. Set it up with:"),
            "command": "sudo waydroid init"
        },
        "stopped": {
            "title": qsTr("Android is off"),
            "body": qsTr("Start Android to see and open your apps.")
        },
        "starting": {
            "title": qsTr("Starting Android"),
            "body": qsTr("This takes a few seconds, about a minute the first time.")
        },
        "booting": {
            "title": qsTr("Android is booting"),
            "body": qsTr("Your apps show up once it has finished.")
        },
        "ready": {
            "title": qsTr("Android is ready")
        },
        "stopping": {
            "title": qsTr("Stopping Android")
        }
    })
    readonly property var content: contents[situation] ?? contents.ready

    width: 960
    height: 640
    minimumWidth: 480
    minimumHeight: 320
    visible: true
    title: qsTr("zx-player")

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // The daemon's reason for its last failed transition.
        Banner {
            Layout.fillWidth: true
            text: DaemonClient.available ? DaemonClient.lastError : ""
        }

        // Start or Stop failing here.
        Banner {
            id: failure

            Layout.fillWidth: true
            timeout: 10000
        }

        Notice {
            Layout.fillWidth: true
            Layout.fillHeight: true
            title: window.content.title
            body: window.content.body ?? ""
            command: window.content.command ?? ""
        }

    }

    Connections {
        function onFailed(method: string, error: string, message: string) {
            failure.show(method === "Start" ? qsTr("Couldn't start Android: %1").arg(message) : qsTr("Couldn't stop Android: %1").arg(message));
        }

        target: DaemonClient
    }

    header: StatusHeader {
        available: DaemonClient.available
        daemonState: DaemonClient.state
        ready: DaemonClient.ready
        busy: DaemonClient.busy
        onStartRequested: DaemonClient.start()
        onStopRequested: DaemonClient.stop()
    }

}
