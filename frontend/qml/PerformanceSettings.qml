import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Style

// The Settings tab's Performance section (docs/frontend.md): GameMode
// while an app is open, and the background mode. A view: SettingsPage
// binds it to the settings' store and the tests to plain values.
ColumnLayout {
    id: section

    // The setting, whether GameMode is installed, and whether it is on
    // right now.
    property bool gameMode: false
    property bool gameModeAvailable: false
    property bool gameModeActive: false
    // This system has a group "gamemode" without the user in it.
    property bool gameModeLacksGroup: false
    // The background mode: the setting, whether the service can do it at
    // all and whether it can mute Android (that needs adb), where
    // Android is now ("", "muted" or "frozen"), and the two waits.
    property bool backgroundMode: false
    property bool backgroundAvailable: false
    property bool backgroundCanMute: false
    property string backgroundLevel: ""
    property int muteSeconds: 60
    property int freezeSeconds: 300

    // A setting by its key in the store: `gameMode`, `backgroundMode`.
    signal settingRequested(string key, var value)

    // A wait in words: "a minute", "5 minutes", "45 seconds".
    function span(seconds: int) : string {
        if (seconds % 60 !== 0)
            return qsTr("%1 seconds").arg(seconds);

        return seconds === 60 ? qsTr("a minute") : qsTr("%1 minutes").arg(seconds / 60);
    }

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

            RowLayout {
                Layout.fillWidth: true
                visible: section.backgroundAvailable
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Label {
                        id: backgroundTitle

                        text: qsTr("Rest Android while this window isn't in use")
                    }

                    Label {
                        objectName: "backgroundBody"
                        Layout.fillWidth: true
                        text: section.backgroundCanMute ? qsTr("With an app open and another window in use, Android is muted after %1 and frozen after %2, so it uses no processor time. Coming back to this window wakes it.").arg(section.span(section.muteSeconds)).arg(section.span(section.freezeSeconds)) : qsTr("With an app open and another window in use, Android is frozen after %1, so it uses no processor time. Coming back to this window wakes it.").arg(section.span(section.freezeSeconds))
                        color: Theme.subtext
                        wrapMode: Text.Wrap
                    }

                }

                Switch {
                    objectName: "backgroundMode"
                    Accessible.name: backgroundTitle.text
                    checked: section.backgroundMode
                    onToggled: {
                        section.settingRequested("backgroundMode", checked);
                        checked = Qt.binding(() => {
                            return section.backgroundMode;
                        });
                    }
                }

            }

            Label {
                objectName: "backgroundStatus"
                Layout.fillWidth: true
                visible: section.backgroundAvailable && text !== ""
                wrapMode: Text.Wrap
                color: section.backgroundLevel !== "" ? Theme.accent : Theme.text
                text: {
                    if (section.backgroundLevel === "frozen")
                        return qsTr("Frozen now.");

                    if (section.backgroundLevel === "muted")
                        return qsTr("Muted now.");

                    return section.backgroundCanMute ? "" : qsTr("Android can't be muted here: that needs adb (Android's platform tools). It is only frozen.");
                }
            }

        }

    }

}
