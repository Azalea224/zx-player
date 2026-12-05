import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Style

// The Settings tab's Performance section (docs/frontend.md): GameMode
// while an app is open. A view: SettingsPage binds it to the settings'
// store and the tests to plain values.
ColumnLayout {
    id: section

    // The setting, whether GameMode is installed, and whether it is on
    // right now.
    property bool gameMode: false
    property bool gameModeAvailable: false
    property bool gameModeActive: false
    // This system has a group "gamemode" without the user in it.
    property bool gameModeLacksGroup: false

    // A setting by its key in the store: `gameMode`.
    signal settingRequested(string key, var value)

    spacing: 8

    Label {
        text: qsTr("Performance")
        font.weight: Font.DemiBold
        topPadding: 8
    }

    Frame {
        Layout.fillWidth: true
        padding: 12

        ColumnLayout {
            anchors.fill: parent
            spacing: 10

            RowLayout {
                Layout.fillWidth: true
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Label {
                        id: gameModeTitle

                        text: qsTr("GameMode while an app is open")
                    }

                    Label {
                        Layout.fillWidth: true
                        text: qsTr("Asks GameMode to keep the processor at full speed for as long as an Android app is open in this window, and to let go when the last one closes.")
                        color: Theme.subtext
                        wrapMode: Text.Wrap
                    }

                }

                Switch {
                    objectName: "gameMode"
                    Accessible.name: gameModeTitle.text
                    enabled: section.gameModeAvailable
                    checked: section.gameMode
                    onToggled: {
                        section.settingRequested("gameMode", checked);
                        checked = Qt.binding(() => {
                            return section.gameMode;
                        });
                    }
                }

            }

            Label {
                objectName: "gameModeStatus"
                Layout.fillWidth: true
                visible: text !== ""
                wrapMode: Text.Wrap
                color: section.gameModeAvailable ? Theme.accent : Theme.text
                text: {
                    if (!section.gameModeAvailable)
                        return qsTr("GameMode isn't installed. It is the package \"gamemode\" on most systems.");

                    if (section.gameModeLacksGroup)
                        return section.gameModeActive ? qsTr("On now. You aren't in the group \"gamemode\", so GameMode may not be allowed to change the processor's speed setting.") : qsTr("You aren't in the group \"gamemode\", so GameMode may not be allowed to change the processor's speed setting.");

                    return section.gameModeActive ? qsTr("On now.") : "";
                }
            }

        }

    }

}
