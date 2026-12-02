import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl
import QtQuick.Layouts
import ZxPlayer.Core
import ZxPlayer.Style

// The window's tabs (docs/frontend.md, F7): Home, the app grid, then one
// per open Android app, with its icon, which a click brings to the front in
// Android, and last Settings while it is open (F9).
TabBar {
    id: bar

    required property AndroidWindows windows
    // For the apps' icons.
    required property AppListModel appModel
    // The Settings tab shows.
    property bool settingsOpen: false
    // Its index, after the apps' tabs.
    readonly property int settingsIndex: windows.count + 1

    // Android draws only the app in front: bring this one there.
    signal openRequested(string packageName)
    signal settingsCloseRequested()

    spacing: 4
    background: null

    TabButton {
        id: homeTab

        readonly property color tabInk: checked ? Theme.accentText : Theme.text

        objectName: "homeTab"
        width: implicitWidth
        height: 32
        leftPadding: 12
        rightPadding: 14
        text: qsTr("Home")
        icon.name: "view-grid-symbolic"
        icon.width: 16
        icon.height: 16
        icon.color: tabInk
        display: AbstractButton.TextBesideIcon

        // Its own content: some styles draw a tab's text with its
        // background, which TabFrame replaces.
        contentItem: IconLabel {
            spacing: 8
            display: homeTab.display
            icon: homeTab.icon
            text: homeTab.text
            font: homeTab.font
            color: homeTab.tabInk
        }

        background: TabFrame {
            tab: homeTab
        }

    }

    Repeater {
        model: bar.windows

        TabButton {
            id: appTab

            required property string packageName
            required property string title
            required property var toplevel
            readonly property AppTabs tabs: TabBar.tabBar as AppTabs
            // In the content with the icon and the close button, not as the
            // button's text, which some styles draw a second time.
            readonly property string label: title !== "" ? title : packageName
            readonly property color tabInk: checked ? Theme.accentText : Theme.text

            objectName: "appTab"
            height: 32
            leftPadding: 10
            rightPadding: 5
            // From the content: some styles size a tab by its text alone.
            implicitWidth: contentItem.implicitWidth + leftPadding + rightPadding
            width: implicitWidth
            Accessible.name: label
            onClicked: {
                if (tabs && packageName !== "")
                    tabs.openRequested(packageName);

            }

            contentItem: RowLayout {
                spacing: 8

                Image {
                    Layout.preferredWidth: 16
                    Layout.preferredHeight: 16
                    source: appTab.tabs ? appTab.tabs.appModel.iconUrlOf(appTab.packageName) : ""
                    sourceSize: Qt.size(32, 32)
                    fillMode: Image.PreserveAspectFit
                    asynchronous: true
                }

                Label {
                    Layout.maximumWidth: 180
                    text: appTab.label
                    color: appTab.tabInk
                    elide: Text.ElideRight
                }

                ToolButton {
                    objectName: "closeTab"
                    Layout.preferredWidth: 22
                    Layout.preferredHeight: 22
                    padding: 3
                    icon.name: "window-close-symbolic"
                    icon.width: 14
                    icon.height: 14
                    icon.color: appTab.tabInk
                    display: AbstractButton.IconOnly
                    focusPolicy: Qt.NoFocus
                    text: qsTr("Close %1").arg(appTab.label)
                    ToolTip.text: text
                    ToolTip.visible: hovered
                    ToolTip.delay: 500
                    // Android closes the app, its task, and then the window.
                    onClicked: appTab.toplevel.sendClose()
                }

            }

            background: TabFrame {
                tab: appTab
            }

        }

    }

    TabButton {
        id: settingsTab

        readonly property color tabInk: checked ? Theme.accentText : Theme.text

        objectName: "settingsTab"
        visible: bar.settingsOpen
        width: visible ? implicitWidth : 0
        height: 32
        leftPadding: 12
        rightPadding: 5
        implicitWidth: contentItem.implicitWidth + leftPadding + rightPadding
        text: qsTr("Settings")
        icon.name: "preferences-system-symbolic"
        icon.width: 16
        icon.height: 16
        icon.color: tabInk
        Accessible.name: text

        contentItem: RowLayout {
            spacing: 8

            IconLabel {
                spacing: 8
                display: AbstractButton.TextBesideIcon
                icon: settingsTab.icon
                text: settingsTab.text
                font: settingsTab.font
                color: settingsTab.tabInk
            }

            ToolButton {
                objectName: "closeSettings"
                Layout.preferredWidth: 22
                Layout.preferredHeight: 22
                padding: 3
                icon.name: "window-close-symbolic"
                icon.width: 14
                icon.height: 14
                icon.color: settingsTab.tabInk
                display: AbstractButton.IconOnly
                focusPolicy: Qt.NoFocus
                text: qsTr("Close Settings")
                ToolTip.text: text
                ToolTip.visible: hovered
                ToolTip.delay: 500
                onClicked: bar.settingsCloseRequested()
            }

        }

        background: TabFrame {
            tab: settingsTab
        }

    }

}
