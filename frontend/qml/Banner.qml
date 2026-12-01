import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// A message strip under the header. It closes with its button or, with a
// `timeout` in ms, by itself, and comes back when its text changes. With an
// `action`, a button offers it.
Pane {
    id: banner

    property string text
    property int timeout: 0
    property bool dismissed: false
    readonly property bool shown: text !== "" && !dismissed
    property string action

    signal actionRequested()

    // The same message again, e.g. a second failed Start.
    function show(message: string) {
        text = message;
        dismissed = false;
        if (timeout > 0)
            timer.restart();

    }

    onTextChanged: {
        dismissed = false;
        if (timeout > 0 && text !== "")
            timer.restart();

    }
    visible: shown
    padding: 8

    Timer {
        id: timer

        interval: banner.timeout
        onTriggered: banner.dismissed = true
    }

    RowLayout {
        anchors.fill: parent
        spacing: 8

        Label {
            Layout.fillWidth: true
            text: banner.text
            wrapMode: Text.Wrap
        }

        Button {
            objectName: "bannerAction"
            visible: banner.action !== ""
            text: banner.action
            onClicked: banner.actionRequested()
        }

        Button {
            flat: true
            text: qsTr("Dismiss")
            onClicked: banner.dismissed = true
        }

    }

    background: Rectangle {
        color: Qt.rgba(banner.palette.highlight.r, banner.palette.highlight.g, banner.palette.highlight.b, 0.15)
    }

}
