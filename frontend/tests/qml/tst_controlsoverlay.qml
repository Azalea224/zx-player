import "../../qml"
import QtQuick
import QtTest
import ZxPlayer.Core

// The controls editor (docs/frontend.md, F8): markers where their controls
// are, adding, moving, keys, deleting, and the toolbar. The model has no
// package, so nothing is saved.
TestCase {
    id: testCase

    function makeOverlay(editing) {
        const model = createTemporaryObject(modelComponent, testCase);
        const overlay = createTemporaryObject(overlayComponent, testCase, {
            "model": model,
            "editing": editing
        });
        verify(overlay);
        return overlay;
    }

    // Drags `item`'s middle by dx, dy, relative to the overlay: mouseDrag's
    // steps are relative to the item given, and markers move as dragged.
    function drag(overlay, item, dx, dy) {
        const p = item.mapToItem(overlay, item.width / 2, item.height / 2);
        mouseDrag(overlay, p.x, p.y, dx, dy);
    }

    function marker(overlay, row) {
        let found = null;
        tryVerify(() => {
            found = findChild(overlay, "control-" + row);
            return found !== null;
        }, 2000, "no marker for row " + row);
        return found;
    }

    function test_markers_sit_on_their_controls() {
        const overlay = makeOverlay(false);
        overlay.model.add("tap", 0.25, 0.5);
        const m = marker(overlay, 0);
        compare(m.x + m.width / 2, 250);
        compare(m.y + m.height / 2, 250);
        // While playing: faint, and out of the mouse's way.
        compare(overlay.opacity, 0.4);
        verify(!overlay.enabled);
    }

    function test_a_new_control_waits_for_its_key() {
        const overlay = makeOverlay(true);
        overlay.addControl("tap");
        compare(overlay.selected, 0);
        compare(overlay.listening, 0);
        verify(overlay.keyPressed(Qt.Key_Q));
        verify(overlay.model.hasKey(Qt.Key_Q));
        compare(overlay.listening, -1);
        // A D-pad comes with W, A, S and D.
        overlay.addControl("dpad");
        compare(overlay.selected, 1);
        compare(overlay.listening, -1);
        verify(overlay.model.hasKey(Qt.Key_W));
    }

    function test_escape_keeps_the_key() {
        const overlay = makeOverlay(true);
        overlay.addControl("repeat");
        overlay.keyPressed(Qt.Key_F);
        overlay.listen(0, 0);
        verify(overlay.keyPressed(Qt.Key_Escape));
        verify(overlay.model.hasKey(Qt.Key_F));
        // Nothing waiting, nothing selected: Escape means nothing here.
        overlay.listen(-1, -1);
        verify(!overlay.keyPressed(Qt.Key_Escape));
    }

    function test_dragging_moves_a_control() {
        const overlay = makeOverlay(true);
        overlay.model.add("tap", 0.5, 0.5);
        const m = marker(overlay, 0);
        drag(overlay, m, 100, 50);
        tryVerify(() => {
            return Math.abs(m.atX - 0.6) < 0.02 && Math.abs(m.atY - 0.6) < 0.02;
        }, 2000, "at " + m.atX + ", " + m.atY);
        compare(overlay.selected, 0);
    }

    function test_a_pads_keys_change_on_click() {
        const overlay = makeOverlay(true);
        overlay.model.add("dpad", 0.5, 0.5);
        const m = marker(overlay, 0);
        const up = findChild(m, "key-0");
        verify(up);
        compare(up.children[0].text, "W");
        mouseClick(up);
        compare(overlay.selected, 0);
        compare(overlay.listening, 0);
        verify(overlay.keyPressed(Qt.Key_Up));
        verify(overlay.model.hasKey(Qt.Key_Up));
        verify(!overlay.model.hasKey(Qt.Key_W));
    }

    function test_handles_change_reach_and_ends() {
        const overlay = makeOverlay(true);
        overlay.model.add("dpad", 0.3, 0.5);
        const pad = marker(overlay, 0);
        mouseClick(pad, pad.width / 2, pad.height - 4);
        const handle = findChild(pad, "radiusHandle");
        verify(handle.visible);
        // 0.12 of 500 pixels, then 50 more: 0.22.
        drag(overlay, handle, 50, 0);
        tryVerify(() => {
            return Math.abs(pad.radius - 0.22) < 0.02;
        }, 2000, "radius " + pad.radius);
        overlay.model.add("swipe", 0.7, 0.5);
        const swipe = marker(overlay, 1);
        const end = findChild(swipe, "swipeEnd");
        verify(end.visible);
        drag(overlay, end, 0, 100);
        tryVerify(() => {
            return Math.abs(swipe.toY - 0.5) < 0.02 && Math.abs(swipe.toX - 0.7) < 0.02;
        }, 2000, "end " + swipe.toX + ", " + swipe.toY);
    }

    function test_delete_removes_the_selected_control() {
        const overlay = makeOverlay(true);
        overlay.model.add("tap", 0.5, 0.5);
        verify(!overlay.keyPressed(Qt.Key_Delete));
        overlay.listen(0, -1);
        verify(overlay.keyPressed(Qt.Key_Delete));
        compare(overlay.model.count, 0);
        compare(overlay.selected, -1);
    }

    function test_the_toolbar_adds_and_switches() {
        const overlay = makeOverlay(true);
        const toolbar = createTemporaryObject(toolbarComponent, testCase, {
            "overlay": overlay
        });
        verify(toolbar);
        compare(findChild(toolbar, "hint").text, "Add a control, then give it a key.");
        mouseClick(findChild(toolbar, "add-swipe"));
        compare(overlay.model.count, 1);
        compare(findChild(toolbar, "hint").text, "Press a key for this control, or Escape to keep its key.");
        verify(findChild(toolbar, "deleteControl").enabled);
        mouseClick(findChild(toolbar, "mouseAsFinger"));
        verify(!overlay.model.mouseAsFinger);
        mouseClick(findChild(toolbar, "shownWhilePlaying"));
        verify(!overlay.model.shownWhilePlaying);
        let done = false;
        toolbar.done.connect(() => {
            done = true;
        });
        mouseClick(findChild(toolbar, "doneEditing"));
        verify(done);
    }

    name: "ControlsOverlay"
    when: windowShown
    width: 1000
    height: 600
    visible: true

    Component {
        id: modelComponent

        ControlsModel {
        }

    }

    Component {
        id: overlayComponent

        ControlsOverlay {
            width: 1000
            height: 500
        }

    }

    Component {
        id: toolbarComponent

        ControlsToolbar {
            y: 520
        }

    }

}
