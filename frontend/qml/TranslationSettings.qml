import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// The Settings tab's ARM apps section (docs/frontend.md): the translation
// layer that lets Android on an x86 machine run apps built only for ARM,
// and makes app stores offer them. Neither layer is free software, so
// zx-player ships none: installing one downloads it, and the section says
// from where before the user asks. A view: SettingsPage binds it to a
// TranslationModel, and the tests to plain values.
ColumnLayout {
    id: section

    // The daemon knows about ARM translation (capability `translation`),
    // and has told its state (GetTranslation, docs/api.md).
    property bool available: false
    property bool loaded: false
    // A layer can be installed on this machine, or why not.
    property bool supported: false
    property string reason: ""
    // The installed layer's id, or empty; and the one for this processor.
    property string installed: ""
    property string recommended: ""
    // Maps with `id`, `name`, `source` and `size` (bytes).
    property var layers: []
    // A change is underway, its step, and the download's bytes.
    property bool busy: false
    property string job: ""
    property real done: 0
    property real total: 0
    // Why the last change failed, or empty.
    property string error: ""
    // How the last change ended here: "changed" until the next one starts.
    property string result: ""
    // The layer picked in the list.
    readonly property var picked: layers[picker.currentIndex] ?? null
    readonly property string pickedId: picked ? picked.id : ""

    // Install `layer` in place of any other; empty removes the installed one.
    signal changeRequested(string layer)

    function megabytes(bytes: real) : string {
        return Math.round(bytes / 1e+06).toString();
    }

    function nameOf(id: string) : string {
        for (const layer of layers) {
            if (layer.id === id)
                return layer.name;

        }
        return id;
    }

    // The installed layer in the list, or else the recommended one.
    function pickDefault() {
        const want = installed !== "" ? installed : recommended;
        for (let i = 0; i < layers.length; i++) {
            if (layers[i].id === want) {
                picker.currentIndex = i;
                return ;
            }
        }
        picker.currentIndex = layers.length > 0 ? 0 : -1;
    }

    visible: available && loaded
    spacing: 8
    onLayersChanged: pickDefault()
    onInstalledChanged: pickDefault()
    onRecommendedChanged: pickDefault()

    Label {
        text: qsTr("ARM apps")
        font.weight: Font.DemiBold
        topPadding: 8
    }

    Frame {
        Layout.fillWidth: true
        padding: 12

        ColumnLayout {
            anchors.fill: parent
            spacing: 10

            Label {
                objectName: "translationNote"
                Layout.fillWidth: true
                text: qsTr("Most Android games are built only for ARM processors. A translation layer lets Android run them on this computer, and makes app stores list them as compatible.")
                color: palette.placeholderText
                wrapMode: Text.Wrap
            }

            Label {
                objectName: "translationInstalled"
                Layout.fillWidth: true
                visible: section.supported
                wrapMode: Text.Wrap
                text: section.installed !== "" ? qsTr("Installed: %1").arg(section.nameOf(section.installed)) : qsTr("Not installed")
            }

            RowLayout {
                Layout.fillWidth: true
                visible: section.supported
                spacing: 12

                ComboBox {
                    id: picker

                    objectName: "translationLayer"
                    Accessible.name: qsTr("Translation layer")
                    Layout.preferredWidth: 280
                    enabled: !section.busy
                    model: section.layers.map((layer) => {
                        return layer.id === section.recommended ? qsTr("%1 (recommended here)").arg(layer.name) : layer.name;
                    })
                }

                Button {
                    objectName: "translationInstall"
                    enabled: !section.busy && section.pickedId !== "" && section.pickedId !== section.installed
                    text: section.installed === "" ? qsTr("Download and install") : qsTr("Switch to it")
                    onClicked: {
                        section.result = "";
                        section.changeRequested(section.pickedId);
                    }
                }

                Button {
                    objectName: "translationRemove"
                    visible: section.installed !== ""
                    enabled: !section.busy
                    text: qsTr("Remove")
                    onClicked: {
                        section.result = "";
                        section.changeRequested("");
                    }
                }

                Item {
                    Layout.fillWidth: true
                }

            }

            Label {
                objectName: "translationSource"
                Layout.fillWidth: true
                visible: section.supported && section.picked !== null && section.pickedId !== section.installed
                wrapMode: Text.Wrap
                color: palette.placeholderText
                text: section.picked ? qsTr("Installing downloads %1 MB from %2. It is proprietary software that zx-player doesn't ship or check beyond its checksum. Android stops while it is installed, and you are asked for your password.").arg(section.megabytes(section.picked.size)).arg(section.picked.source) : ""
            }

            ProgressBar {
                objectName: "translationProgress"
                Layout.fillWidth: true
                visible: section.busy
                indeterminate: section.job !== "downloading" || section.total <= 0
                // A share of 1: a `to` that changes would clamp the value.
                value: section.total > 0 ? section.done / section.total : 0
            }

            Label {
                objectName: "translationStatus"
                Layout.fillWidth: true
                visible: text !== ""
                wrapMode: Text.Wrap
                text: {
                    if (!section.supported)
                        return section.reason !== "" ? qsTr("Not available on this system: %1.").arg(section.reason) : qsTr("Not available on this system.");

                    if (section.busy) {
                        switch (section.job) {
                        case "stopping":
                            return qsTr("Stopping Android…");
                        case "downloading":
                            return section.total > 0 ? qsTr("Downloading: %1 of %2 MB").arg(section.megabytes(section.done)).arg(section.megabytes(section.total)) : qsTr("Downloading…");
                        case "unpacking":
                            return qsTr("Unpacking…");
                        case "installing":
                            return qsTr("Waiting for your password, then installing…");
                        default:
                            return qsTr("Starting…");
                        }
                    }
                    if (section.error !== "")
                        return qsTr("Couldn't change it: %1").arg(section.error);

                    if (section.result === "changed" && section.installed !== "")
                        return qsTr("Done. ARM apps run from Android's next start. If a store still hides them, clear that store's data in Android's settings so it reads this device again.");

                    if (section.result === "changed")
                        return qsTr("Removed. Android is back to x86 apps only from its next start.");

                    return "";
                }
            }

        }

    }

}
