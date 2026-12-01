import QtQuick
import ZxPlayer.Core

// An app's controls over Android's screen (docs/frontend.md, F8): faint
// while playing, and while editing, markers to drag into place, select and
// give keys. It covers the screen exactly: places are fractions of it.
Item {
    id: overlay

    required property ControlsModel model
    property bool editing: false
    // The selected control's row, or -1.
    property int selected: -1
    // The key slot of the selected control waiting for a key, or -1.
    property int listening: -1

    // Starts listening for a key for `slot` of control `row`.
    function listen(row: int, slot: int) {
        selected = row;
        listening = slot;
    }

    // A key while editing: a control's new key, or Delete removing the
    // selected one. False when it means nothing here.
    function keyPressed(key: int) : bool {
        if (listening >= 0 && selected >= 0) {
            if (key !== Qt.Key_Escape)
                model.setKey(selected, listening, key);

            listening = -1;
            return true;
        }
        if (selected >= 0 && (key === Qt.Key_Delete || key === Qt.Key_Backspace)) {
            model.remove(selected);
            selected = -1;
            return true;
        }
        return false;
    }

    // A new control in the middle of the screen, selected, and waiting for
    // its key unless it has them (a D-pad comes with W, A, S and D).
    function addControl(type: string) {
        const row = model.add(type, 0.5, 0.5);
        if (row >= 0)
            listen(row, type === "dpad" ? -1 : 0);

    }

    enabled: editing
    opacity: editing ? 1 : 0.4
    onEditingChanged: listen(-1, -1)

    // A click beside the markers selects nothing.
    MouseArea {
        anchors.fill: parent
        onClicked: overlay.listen(-1, -1)
    }

    Repeater {
        model: overlay.model

        ControlMarker {
        }

    }

}
