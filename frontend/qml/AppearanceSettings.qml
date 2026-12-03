import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Style

// The Settings tab's Appearance section (docs/frontend.md, docs/themes.md):
// the window's theme and its accent. A view: SettingsPage binds it to the
// ThemeStore and the settings' store, and the tests to plain values.
ColumnLayout {
    id: section

    // Every theme: objects with `id`, `name`, `kind` (`builtin`, `custom`,
    // `system`, `caelestia`) and `swatch`, its window, card, text and
    // accent colors. And the one in use.
    property var themes: []
    property string current: ""
    // The theme's accents, objects with `name` and `color`, and the one
    // in use.
    property var accents: []
    property string currentAccent: ""
    // The user's theme files that were refused, each "<file>: <why>", and
    // where their files go.
    property var problems: []
    property string customDirectory: ""

    signal themeRequested(string id)
    signal accentRequested(string name)
    signal folderRequested()

    spacing: 8

    Label {
        text: qsTr("Appearance")
        font.weight: Font.DemiBold
        topPadding: 8
    }

    Frame {
        Layout.fillWidth: true
        padding: 12

        ColumnLayout {
            anchors.fill: parent
            spacing: 14

            Label {
                text: qsTr("Theme")
            }

            // One tile per theme, drawn in its own colors.
            Choices {
                Layout.fillWidth: true
                spacing: 10
                current: section.current
                onPicked: (key) => {
                    return section.themeRequested(key);
                }

                Repeater {
                    model: section.themes

                    AbstractButton {
                        id: tile

                        required property var modelData
                        // Through the parent: a delegate can't use the section's id.
                        readonly property Choices choices: parent as Choices
                        readonly property bool chosen: choices !== null && modelData.id === choices.current
                        readonly property string note: modelData.kind === "system" ? qsTr("Your desktop's colors") : modelData.kind === "caelestia" ? qsTr("Follows Caelestia") : modelData.kind === "custom" ? qsTr("Yours") : ""

                        objectName: "theme-" + modelData.id
                        width: 166
                        height: 76
                        text: modelData.name
                        Accessible.name: note !== "" ? qsTr("%1, %2").arg(modelData.name).arg(note) : modelData.name
                        checkable: true
                        checked: chosen
                        onClicked: {
                            choices.picked(modelData.id);
                            checked = Qt.binding(() => {
                                return tile.chosen;
                            });
                        }

                        contentItem: Item {
                            // A card on the window, as the theme stacks them.
                            Rectangle {
                                x: 8
                                y: 8
                                width: parent.width - 16
                                height: 26
                                radius: 6
                                color: tile.modelData.swatch[1]

                                Rectangle {
                                    anchors.verticalCenter: parent.verticalCenter
                                    x: 8
                                    width: 34
                                    height: 10
                                    radius: 5
                                    color: tile.modelData.swatch[3]
                                }

                                Rectangle {
                                    anchors.verticalCenter: parent.verticalCenter
                                    x: 50
                                    width: parent.width - 60
                                    height: 4
                                    radius: 2
                                    color: tile.modelData.swatch[2]
                                    opacity: 0.6
                                }

                            }

                            Text {
                                x: 8
                                y: 38
                                width: parent.width - 16
                                text: tile.modelData.name
                                color: tile.modelData.swatch[2]
                                font: tile.font
                                elide: Text.ElideRight
                            }

                            Text {
                                x: 8
                                y: 55
                                width: parent.width - 16
                                visible: tile.note !== ""
                                text: tile.note
                                color: tile.modelData.swatch[2]
                                opacity: 0.7
                                font.family: tile.font.family
                                font.pixelSize: Theme.textSmall
                                elide: Text.ElideRight
                            }

                        }

                        background: Rectangle {
                            radius: Theme.radiusControl
                            color: tile.modelData.swatch[0]
                            border.width: tile.chosen || tile.visualFocus ? 2 : 1
                            border.color: tile.chosen ? Theme.accent : tile.hovered || tile.visualFocus ? Theme.outlineStrong : Theme.outline
                        }

                    }

                }

            }

            Label {
                visible: section.accents.length > 1
                text: qsTr("Accent")
            }

            Choices {
                Layout.fillWidth: true
                visible: section.accents.length > 1
                spacing: 8
                current: section.currentAccent
                onPicked: (key) => {
                    return section.accentRequested(key);
                }

                Repeater {
                    model: section.accents

                    AbstractButton {
                        id: dot

                        required property var modelData
                        readonly property Choices choices: parent as Choices
                        readonly property bool chosen: choices !== null && modelData.name === choices.current

                        objectName: "accent-" + modelData.name
                        width: 30
                        height: 30
                        text: modelData.name
                        Accessible.name: modelData.name
                        checkable: true
                        checked: chosen
                        ToolTip.text: modelData.name
                        ToolTip.visible: hovered
                        ToolTip.delay: 400
                        onClicked: {
                            choices.picked(modelData.name);
                            checked = Qt.binding(() => {
                                return dot.chosen;
                            });
                        }

                        contentItem: Item {
                        }

                        // The color, with a ring around the one in use.
                        background: Rectangle {
                            radius: width / 2
                            color: "transparent"
                            border.width: dot.chosen || dot.visualFocus ? 2 : 0
                            border.color: dot.chosen ? Theme.text : Theme.outlineStrong

                            Rectangle {
                                anchors.centerIn: parent
                                width: parent.width - 8
                                height: width
                                radius: width / 2
                                color: dot.modelData.color
                            }

                        }

                    }

                }

            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 12

                Label {
                    objectName: "themesNote"
                    Layout.fillWidth: true
                    text: qsTr("Themes of your own are JSON files in %1. They show up here as you save them.").arg(section.customDirectory)
                    color: Theme.subtext
                    wrapMode: Text.Wrap
                }

                Button {
                    objectName: "themesFolder"
                    text: qsTr("Open the folder")
                    onClicked: section.folderRequested()
                }

            }

            Label {
                objectName: "themeProblems"
                Layout.fillWidth: true
                visible: section.problems.length > 0
                text: qsTr("Left out:") + "\n" + section.problems.join("\n")
                color: Theme.warning
                wrapMode: Text.Wrap
            }

        }

    }

    // A row of things to pick one of; its delegates reach it as their parent.
    component Choices: Flow {
        property string current: ""

        signal picked(string key)
    }

}
