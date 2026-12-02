import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Style

// The controls' presets to choose from (docs/frontend.md): each with its
// name and what it is for. Its entries never take the keyboard, which the
// editor listens to.
ColumnLayout {
    id: list

    // The presets, as ControlPresets.fitting() gives them.
    property var presets: []

    signal chosen(string id)

    spacing: 0

    Repeater {
        model: list.presets

        ItemDelegate {
            id: entry

            required property var modelData

            objectName: "preset-" + modelData.id
            Layout.fillWidth: true
            focusPolicy: Qt.NoFocus
            // Through the parent: a delegate can't use the list's id.
            onClicked: (parent as PresetsList).chosen(modelData.id)

            contentItem: ColumnLayout {
                spacing: 2

                Label {
                    Layout.fillWidth: true
                    text: entry.modelData.name
                    font.bold: true
                    elide: Text.ElideRight
                }

                Label {
                    Layout.fillWidth: true
                    text: entry.modelData.description
                    color: Theme.subtext
                    wrapMode: Text.Wrap
                }

            }

        }

    }

}
