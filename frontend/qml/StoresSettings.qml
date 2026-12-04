import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Style

// The Settings tab's App stores section (docs/frontend.md, "Stores"):
// stores to add to Android, above all for an image without Google apps,
// which has no Play Store. zx-player ships none: installing one downloads
// it from its project's own site, and the section says from where. A
// view: SettingsPage binds it to a StoresModel, and the tests to plain
// values.
ColumnLayout {
    id: section

    // The daemon has stores to add (capability `stores`), and has listed
    // them (ListStores, docs/api.md).
    property bool available: false
    property bool loaded: false
    // Maps with `id`, `name`, `summary`, `source`, `installed`, `reason`
    // and `job`.
    property var stores: []
    // Android is up, so an app can be installed now.
    property bool androidReady: false
    // The ids of the stores this window is installing or about to.
    property var pending: []

    signal installRequested(string id, string name)

    visible: available && loaded && stores.length > 0
    spacing: 8

    Label {
        text: qsTr("App stores")
        font.weight: Font.DemiBold
        topPadding: 8
    }

    Frame {
        Layout.fillWidth: true
        padding: 12

        Rows {
            anchors.fill: parent
            spacing: 10
            androidReady: section.androidReady
            pending: section.pending
            onPicked: (id, name) => {
                return section.installRequested(id, name);
            }

            Label {
                objectName: "storesNote"
                Layout.fillWidth: true
                text: qsTr("Where apps come from when Android has no Play Store, or beside it. Each store is downloaded from its own project, and installed only if it is signed with that project's certificate.")
                color: Theme.subtext
                wrapMode: Text.Wrap
            }

            Repeater {
                model: section.stores

                RowLayout {
                    id: row

                    required property var modelData
                    // Through the parent: a delegate can't use the section's id.
                    readonly property Rows rows: parent as Rows
                    readonly property bool busy: modelData.job !== "" || (rows !== null && rows.pending.indexOf(modelData.id) >= 0)

                    objectName: "store-" + modelData.id
                    Layout.fillWidth: true
                    spacing: 12

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2

                        Label {
                            objectName: "name"
                            text: row.modelData.name
                        }

                        Label {
                            objectName: "about"
                            Layout.fillWidth: true
                            text: row.modelData.reason !== "" ? qsTr("Not available on this system: %1.").arg(row.modelData.reason) : qsTr("%1. From %2.").arg(row.modelData.summary).arg(row.modelData.source)
                            color: Theme.subtext
                            wrapMode: Text.Wrap
                        }

                    }

                    BusyIndicator {
                        Layout.preferredWidth: 22
                        Layout.preferredHeight: 22
                        running: row.busy
                        visible: running
                    }

                    Label {
                        objectName: "installed"
                        visible: row.modelData.installed && !row.busy
                        text: qsTr("Installed")
                        color: Theme.subtext
                    }

                    Button {
                        objectName: "install"
                        Accessible.name: qsTr("Install %1").arg(row.modelData.name)
                        visible: !row.modelData.installed || row.busy
                        enabled: row.rows !== null && row.rows.androidReady && !row.busy && row.modelData.reason === ""
                        text: row.busy ? qsTr("Installing…") : qsTr("Install")
                        onClicked: row.rows.picked(row.modelData.id, row.modelData.name)
                    }

                }

            }

            Label {
                objectName: "storesStatus"
                Layout.fillWidth: true
                visible: !section.androidReady && section.stores.some((store) => {
                    return !store.installed;
                })
                wrapMode: Text.Wrap
                text: qsTr("Start Android to install one.")
            }

        }

    }

    // The stores' rows; its delegates reach it as their parent.
    component Rows: ColumnLayout {
        property bool androidReady: false
        property var pending: []

        signal picked(string id, string name)
    }

}
