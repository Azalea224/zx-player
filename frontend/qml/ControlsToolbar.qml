import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Core

// The controls editor's bar over an app's tab (docs/frontend.md, F8): add
// a control, delete the selected one, the app's two switches, and Done,
// and under them what to do now, beside the presets to load. Its buttons
// never take the keyboard, which the editor listens to.
Pane {
    id: toolbar

    required property ControlsOverlay overlay
    readonly property ControlsModel model: overlay ? overlay.model : null
    // The presets to offer for this app, its own first (ControlPresets).
    readonly property var fitting: model ? presets.fitting(model.packageName) : []
    // With nothing placed yet, the preset made for this app, or null. Only
    // offered: a layout is never loaded unasked.
    readonly property var offered: model && model.count === 0 && fitting.length > 0 && fitting[0].forApp ? fitting[0] : null
    // The preset chosen while there are controls, until Replace or Cancel.
    property var pending: null
    // The list of presets, for the tests: a popup isn't among the children.
    property alias presetsMenu: menu
    // What to do now, or what went wrong.
    readonly property string hint: {
        if (!model)
            return "";

        if (pending)
            return qsTr("Replace the controls here with the preset “%1”?").arg(pending.name);

        if (model.error !== "")
            return model.error;

        if (overlay.listening >= 0)
            return qsTr("Press a key for this control, or Escape to keep its key.");

        if (overlay.selected >= 0)
            return qsTr("Drag it into place. Click its key to change it. Delete removes it.");

        if (offered)
            return qsTr("There is a preset for this app: %1.").arg(offered.name);

        if (model.count === 0)
            return qsTr("Add a control, then give it a key.");

        return qsTr("Drag controls into place, or click one to change it.");
    }

    signal done()

    // Loads preset `id` of the list, after asking if it would replace
    // controls.
    function choose(id: string) {
        menu.close();
        const preset = fitting.find((p) => {
            return p.id === id;
        });
        if (!preset)
            return ;

        if (model.count > 0)
            pending = preset;
        else
            load(preset);
    }

    function load(preset) {
        // The selected row may be gone.
        overlay.listen(-1, -1);
        presets.apply(preset.id, model);
        // Last: `preset` may be `pending` itself, gone with it.
        pending = null;
    }

    padding: 8
    onVisibleChanged: {
        pending = null;
        menu.close();
    }

    ControlPresets {
        id: presets
    }

    ColumnLayout {
        spacing: 6

        RowLayout {
            spacing: 4

            Label {
                text: qsTr("Add")
                rightPadding: 4
            }

            Button {
                objectName: "add-tap"
                text: qsTr("Tap")
                focusPolicy: Qt.NoFocus
                onClicked: toolbar.overlay.addControl("tap")
            }

            Button {
                objectName: "add-dpad"
                text: qsTr("D-pad")
                focusPolicy: Qt.NoFocus
                onClicked: toolbar.overlay.addControl("dpad")
            }

            Button {
                objectName: "add-swipe"
                text: qsTr("Swipe")
                focusPolicy: Qt.NoFocus
                onClicked: toolbar.overlay.addControl("swipe")
            }

            Button {
                objectName: "add-repeat"
                text: qsTr("Repeat")
                focusPolicy: Qt.NoFocus
                onClicked: toolbar.overlay.addControl("repeat")
            }

            ToolSeparator {
            }

            Button {
                objectName: "deleteControl"
                text: qsTr("Delete")
                icon.name: "edit-delete-symbolic"
                enabled: toolbar.overlay !== null && toolbar.overlay.selected >= 0
                focusPolicy: Qt.NoFocus
                onClicked: toolbar.overlay.keyPressed(Qt.Key_Delete)
            }

            ToolSeparator {
            }

            Switch {
                objectName: "mouseAsFinger"
                text: qsTr("Mouse as a finger")
                checked: toolbar.model !== null && toolbar.model.mouseAsFinger
                focusPolicy: Qt.NoFocus
                onToggled: toolbar.model.mouseAsFinger = checked
            }

            Switch {
                objectName: "shownWhilePlaying"
                text: qsTr("Show while playing")
                checked: toolbar.model !== null && toolbar.model.shownWhilePlaying
                focusPolicy: Qt.NoFocus
                onToggled: toolbar.model.shownWhilePlaying = checked
            }

            ToolSeparator {
            }

            Button {
                objectName: "doneEditing"
                text: qsTr("Done")
                highlighted: true
                focusPolicy: Qt.NoFocus
                onClicked: toolbar.done()
            }

        }

        RowLayout {
            spacing: 4

            Label {
                objectName: "hint"
                Layout.fillWidth: true
                text: toolbar.hint
                color: toolbar.pending || (toolbar.model && toolbar.model.error !== "") ? toolbar.palette.windowText : toolbar.palette.placeholderText
                elide: Text.ElideRight
            }

            Button {
                objectName: "loadOffered"
                visible: toolbar.offered !== null && toolbar.pending === null
                text: qsTr("Load it")
                focusPolicy: Qt.NoFocus
                onClicked: toolbar.load(toolbar.offered)
            }

            Button {
                objectName: "confirmPreset"
                visible: toolbar.pending !== null
                text: qsTr("Replace")
                focusPolicy: Qt.NoFocus
                onClicked: toolbar.load(toolbar.pending)
            }

            Button {
                objectName: "cancelPreset"
                visible: toolbar.pending !== null
                text: qsTr("Cancel")
                focusPolicy: Qt.NoFocus
                onClicked: toolbar.pending = null
            }

            Button {
                id: presetsButton

                objectName: "presets"
                text: qsTr("Presets")
                focusPolicy: Qt.NoFocus
                onClicked: {
                    if (menu.opened)
                        menu.close();
                    else
                        menu.open();
                }

                // Without focus, so that the editor keeps the keyboard.
                Popup {
                    id: menu

                    objectName: "presetsMenu"
                    // Under the button, their right edges in line: the
                    // button is at the bar's end.
                    x: presetsButton.width - width
                    y: presetsButton.height + 4
                    width: 380
                    padding: 4
                    // The button itself closes it: a press there that also
                    // closed it would open it again.
                    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent

                    PresetsList {
                        anchors.fill: parent
                        presets: toolbar.fitting
                        onChosen: (id) => {
                            toolbar.choose(id);
                        }
                    }

                }

            }

        }

    }

    background: Rectangle {
        radius: 8
        color: toolbar.palette.window
        border.width: 1
        border.color: toolbar.palette.mid
    }

}
