import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Core

// The window's tabs (docs/frontend.md, F7): Home, the app grid, then one
// per open Android app, which a click brings to the front in Android.
TabBar {
    id: bar

    required property AndroidWindows windows

    // Android draws only the app in front: bring this one there.
    signal openRequested(string packageName)

    TabButton {
        objectName: "homeTab"
        width: implicitWidth
        text: qsTr("Home")
    }

    Repeater {
        model: bar.windows

        TabButton {
            id: appTab

            required property string packageName
            required property string title
            required property var toplevel
            readonly property AppTabs tabs: TabBar.tabBar as AppTabs
            // In the content with the close button, not as the button's text,
            // which some styles draw a second time.
            readonly property string label: title !== "" ? title : packageName

            objectName: "appTab"
            // From the content: some styles size a tab by its text alone.
            implicitWidth: contentItem.implicitWidth + leftPadding + rightPadding
            width: implicitWidth
            Accessible.name: label
            onClicked: {
                if (tabs && packageName !== "")
                    tabs.openRequested(packageName);

            }

            contentItem: RowLayout {
                spacing: 4

                Label {
                    Layout.maximumWidth: 200
                    text: appTab.label
                    elide: Text.ElideRight
                }

                ToolButton {
                    objectName: "closeTab"
                    text: "✕"
                    flat: true
                    focusPolicy: Qt.NoFocus
                    Accessible.name: qsTr("Close %1").arg(appTab.label)
                    // Android closes the app, its task, and then the window.
                    onClicked: appTab.toplevel.sendClose()
                }

            }

        }

    }

}
