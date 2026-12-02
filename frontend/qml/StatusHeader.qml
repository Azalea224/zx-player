import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Style

// The window's top bar (docs/frontend.md, "States", F7): the tabs, given as
// its content, then how Android renders, Android's state, Settings (F9),
// and Start or Stop. `frozen` is Android's normal idle state, never "off".
ToolBar {
    id: header

    required property bool available
    required property string daemonState
    required property bool ready
    required property bool busy
    // How Android renders, the daemon's Gpu (docs/api.md).
    required property string gpu
    // Qt is not the one zx-player was built with (AndroidDisplay), and the
    // two versions.
    property bool qtMismatch: false
    property string qtBuiltWith: ""
    property string qtRunning: ""
    // The tabs, on the left.
    default property alias tabArea: tabSlot.data
    // A word in the bar when apps render on the CPU, the details in its
    // tooltip. Empty on the GPU, and while it isn't known.
    readonly property string gpuWarning: {
        if (!available)
            return "";

        switch (gpu) {
        case "software":
            return qsTr("Software rendering");
        case "mixed":
            return qsTr("Vulkan on the CPU");
        }
        return "";
    }
    readonly property string gpuDetail: {
        switch (gpu) {
        case "software":
            return qsTr("Android draws apps on the CPU, because Waydroid didn't find a GPU it supports. Apps and games may be slow.");
        case "mixed":
            return qsTr("Android draws apps on the GPU, but Vulkan runs on the CPU. Apps and games that use Vulkan may be slow.");
        }
        return "";
    }
    // The same for another Qt than the one built with, which stays for as
    // long as the window does.
    readonly property string qtWarning: qtMismatch ? qsTr("Qt version mismatch") : ""
    readonly property string qtDetail: qtMismatch ? qsTr("zx-player was built with Qt %1 but runs with Qt %2. Rebuild it, or opening a second app can end Android's display.").arg(qtBuiltWith).arg(qtRunning) : ""
    // Android's state as a sentence, the status badge's tooltip.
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
    // The same in a word or two, the badge itself.
    readonly property string status: {
        if (!available)
            return qsTr("Service not available");

        switch (daemonState) {
        case "unavailable":
            return qsTr("Waydroid not installed");
        case "uninitialized":
            return qsTr("Waydroid not set up");
        case "stopped":
            return qsTr("Off");
        case "starting":
            return qsTr("Starting");
        case "running":
            return ready ? qsTr("Running") : qsTr("Booting");
        case "frozen":
            return qsTr("Idle");
        case "stopping":
            return qsTr("Stopping");
        }
        return daemonState;
    }
    readonly property bool up: available && (daemonState === "running" || daemonState === "frozen")
    readonly property bool canStart: available && daemonState === "stopped"
    readonly property bool canStop: available && (daemonState === "running" || daemonState === "frozen")
    readonly property bool working: available && (busy || daemonState === "starting" || daemonState === "stopping" || (daemonState === "running" && !ready))

    signal startRequested()
    signal stopRequested()
    signal settingsRequested()

    implicitHeight: 48
    leftPadding: 8
    rightPadding: 8

    RowLayout {
        anchors.fill: parent
        spacing: 8

        Item {
            id: tabSlot

            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
        }

        Label {
            objectName: "gpuWarning"
            visible: header.gpuWarning !== ""
            text: header.gpuWarning
            font.pointSize: Application.font.pointSize * 0.9
            leftPadding: 10
            rightPadding: 10
            topPadding: 5
            bottomPadding: 5
            color: Theme.warning
            ToolTip.text: header.gpuDetail
            ToolTip.visible: gpuHover.hovered
            ToolTip.delay: 500
            Accessible.description: header.gpuDetail

            HoverHandler {
                id: gpuHover
            }

            background: Rectangle {
                radius: height / 2
                color: Theme.control
            }

        }

        Label {
            objectName: "qtWarning"
            visible: header.qtWarning !== ""
            text: header.qtWarning
            font.pointSize: Application.font.pointSize * 0.9
            leftPadding: 10
            rightPadding: 10
            topPadding: 5
            bottomPadding: 5
            color: Theme.warning
            ToolTip.text: header.qtDetail
            ToolTip.visible: qtHover.hovered
            ToolTip.delay: 500
            Accessible.description: header.qtDetail

            HoverHandler {
                id: qtHover
            }

            background: Rectangle {
                radius: height / 2
                color: Theme.control
            }

        }

        Label {
            objectName: "status"
            text: header.status
            color: header.up ? Theme.accent : Theme.subtext
            font.pointSize: Application.font.pointSize * 0.9
            leftPadding: 24
            rightPadding: 10
            topPadding: 5
            bottomPadding: 5
            ToolTip.text: header.headline
            ToolTip.visible: statusHover.hovered
            ToolTip.delay: 500
            Accessible.name: header.headline

            HoverHandler {
                id: statusHover
            }

            background: Rectangle {
                radius: height / 2
                color: header.up ? Theme.tint(Theme.accent, 0.16) : Theme.control

                // Up: the highlight; down: a muted dot; in between: a spinner.
                Rectangle {
                    x: 11
                    anchors.verticalCenter: parent.verticalCenter
                    width: 6
                    height: 6
                    radius: 3
                    visible: !header.working
                    color: header.up ? Theme.accent : Theme.faint
                }

                BusyIndicator {
                    x: 6
                    anchors.verticalCenter: parent.verticalCenter
                    width: 16
                    height: 16
                    padding: 0
                    running: header.working
                    visible: running
                }

            }

        }

        ToolButton {
            objectName: "settings"
            text: qsTr("Settings")
            icon.name: "preferences-system-symbolic"
            display: AbstractButton.IconOnly
            ToolTip.text: text
            ToolTip.visible: hovered
            ToolTip.delay: 500
            onClicked: header.settingsRequested()
        }

        ToolButton {
            objectName: "action"
            visible: header.canStart || header.canStop
            enabled: !header.busy
            text: header.canStart ? qsTr("Start Android") : qsTr("Stop Android")
            icon.name: "system-shutdown-symbolic"
            display: AbstractButton.IconOnly
            ToolTip.text: text
            ToolTip.visible: hovered
            ToolTip.delay: 500
            onClicked: header.canStart ? header.startRequested() : header.stopRequested()
        }

    }

}
