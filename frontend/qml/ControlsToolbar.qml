import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Core

// The controls editor's bar over an app's tab (docs/frontend.md, F8): add
// a control, delete the selected one, the app's two switches, and Done.
// Its buttons never take the keyboard, which the editor listens to.
Pane {
    id: toolbar

    required property ControlsOverlay overlay
    readonly property ControlsModel model: overlay ? overlay.model : null
    // What to do now, or what went wrong.
    readonly property string hint: {
        if (!model)
            return "";

        if (model.error !== "")
            return model.error;

        if (overlay.listening >= 0)
            return qsTr("Press a key for this control, or Escape to keep its key.");

        if (overlay.selected >= 0)
            return qsTr("Drag it into place. Click its key to change it. Delete removes it.");

        if (model.count === 0)
            return qsTr("Add a control, then give it a key.");

        return qsTr("Drag controls into place, or click one to change it.");
    }

    signal done()

    padding: 8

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

        Label {
            objectName: "hint"
            Layout.fillWidth: true
            text: toolbar.hint
            color: toolbar.model && toolbar.model.error !== "" ? toolbar.palette.windowText : toolbar.palette.placeholderText
            elide: Text.ElideRight
        }

    }

    background: Rectangle {
        radius: 8
        color: toolbar.palette.window
        border.width: 1
        border.color: toolbar.palette.mid
    }

}
