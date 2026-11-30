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
    // How Android renders, the daemon's Gpu (docs/api.md).
    required property string gpu
    // A word in the header when apps render on the CPU, the details in its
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

        Label {
            objectName: "gpuWarning"
            visible: header.gpuWarning !== ""
            text: header.gpuWarning
            leftPadding: 8
            rightPadding: 8
            topPadding: 2
            bottomPadding: 2
            ToolTip.text: header.gpuDetail
            ToolTip.visible: gpuHover.hovered
            ToolTip.delay: 500
            Accessible.description: header.gpuDetail

            HoverHandler {
                id: gpuHover
            }

            background: Rectangle {
                radius: height / 2
                color: Qt.rgba(header.palette.highlight.r, header.palette.highlight.g, header.palette.highlight.b, 0.25)
            }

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
