import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Style

// The Settings tab's Network section (docs/frontend.md, F9): whether
// Android's apps download over TCP, with QUIC blocked for Android. Play
// Store downloads crawl over QUIC inside Waydroid (integration doc §7). A
// view: SettingsPage binds it to a NetworkModel, and the tests to plain
// values.
ColumnLayout {
    id: section

    // The daemon has network options (capability `network`), and has told
    // them (GetNetwork, docs/api.md).
    property bool available: false
    property bool loaded: false
    // QUIC can be blocked on this machine, or why not.
    property bool supported: false
    property string reason: ""
    property bool quicBlocked: false
    // A change is underway: the password dialog, then the change.
    property bool busy: false
    // Why the last change failed, or empty.
    property string error: ""
    // What the switch asked for, shown while the change is underway.
    property bool requested: false

    signal quicBlockRequested(bool blocked)

    visible: available && loaded
    spacing: 8

    Label {
        text: qsTr("Network")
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
                        id: title

                        text: qsTr("Download apps over TCP")
                    }

                    Label {
                        objectName: "tcpOnlyNote"
                        Layout.fillWidth: true
                        text: qsTr("Play Store downloads crawl over QUIC inside Waydroid. This blocks QUIC for Android only, so its apps download over TCP, which is fast. Changing it asks for your password.")
                        color: Theme.subtext
                        wrapMode: Text.Wrap
                    }

                }

                Switch {
                    objectName: "tcpOnly"
                    Accessible.name: title.text
                    enabled: section.supported && !section.busy
                    checked: section.busy ? section.requested : section.quicBlocked
                    // The model changes nothing until the password is given,
                    // so show what is, or what was asked while it waits.
                    onToggled: {
                        section.requested = checked;
                        section.quicBlockRequested(checked);
                        checked = Qt.binding(() => {
                            return section.busy ? section.requested : section.quicBlocked;
                        });
                    }
                }

            }

            Label {
                objectName: "networkStatus"
                Layout.fillWidth: true
                visible: text !== ""
                wrapMode: Text.Wrap
                text: {
                    if (!section.supported)
                        return section.reason !== "" ? qsTr("Not available on this system: %1.").arg(section.reason) : qsTr("Not available on this system.");

                    if (section.busy)
                        return qsTr("Waiting for your password…");

                    if (section.error !== "")
                        return qsTr("Couldn't change it: %1").arg(section.error);

                    return "";
                }
            }

        }

    }

}
