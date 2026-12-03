import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Style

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
    // What it is about: the theme's info, warning or danger color.
    property color tone: Theme.info
    // It lies over something else (Android's screen) rather than between
    // things: opaque then, so the text reads whatever is beneath.
    property bool floating: false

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
    leftInset: 8
    rightInset: 8
    bottomInset: 6
    leftPadding: 22
    rightPadding: 14
    topPadding: 6
    bottomPadding: 12

    Timer {
        id: timer

        interval: banner.timeout
        onTriggered: banner.dismissed = true
    }

    RowLayout {
        anchors.fill: parent
        spacing: 10

        Rectangle {
            implicitWidth: 8
            implicitHeight: 8
            radius: 4
            color: banner.tone
        }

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
        radius: Theme.radiusCard
        color: banner.floating ? Qt.tint(Theme.card, Theme.tint(banner.tone, 0.12)) : Theme.tint(banner.tone, 0.12)
        border.width: 1
        border.color: Theme.tint(banner.tone, 0.35)
    }

}
