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
        "stopping": {
            "title": qsTr("Stopping Android")
        },
        "loading": {
            "title": qsTr("Loading your apps…")
        },
        "empty": {
            "title": qsTr("No apps yet"),
            "body": qsTr("Apps installed in Android show up here.")
        }
    })
    // Situations with nothing to show but a notice.
    readonly property bool blocked: situation === "noDaemon" || situation === "unavailable" || situation === "uninitialized"
    // The apps, also while Android is down, dimmed.
    readonly property bool showGrid: !blocked && apps.count > 0
    readonly property var content: {
        if (situation === "ready")
            return apps.loaded ? contents.empty : contents.loading;

        return contents[situation] ?? contents.loading;
    }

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

        // A call asked for here failing: Start, Stop, opening an app.
        Banner {
            id: failure

            Layout.fillWidth: true
            timeout: 10000
        }

        Notice {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: !window.showGrid
            title: window.content.title
            body: window.content.body ?? ""
            command: window.content.command ?? ""
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: window.showGrid
            spacing: 0

            RowLayout {
                Layout.fillWidth: true
                Layout.leftMargin: 16
                Layout.rightMargin: 12
                Layout.topMargin: 4

                Label {
                    Layout.fillWidth: true
                    text: apps.count === 1 ? qsTr("1 app") : qsTr("%1 apps").arg(apps.count)
                    opacity: 0.7
                }

                Switch {
                    text: qsTr("All packages")
                    checked: apps.showAll
                    onToggled: apps.showAll = checked
                }

            }

            AppGrid {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.margins: 8
                model: apps
                canLaunch: window.situation === "ready"
                onLaunchRequested: (packageName) => {
                    return apps.launch(packageName);
                }
            }

        }

    }

    AppListModel {
        id: apps

        client: DaemonClient
    }

    Connections {
        function onFailed(method: string, packageName: string, error: string, message: string) {
            failure.show(qsTr("Couldn't open %1: %2").arg(apps.nameOf(packageName)).arg(message));
        }

        target: apps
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
