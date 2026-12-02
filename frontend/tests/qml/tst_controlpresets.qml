import "../../qml"
import QtQuick
import QtTest
import ZxPlayer.Core

// The editor's presets (docs/frontend.md): the list for the app, loading
// one, asking before controls are replaced, and the offer of an app's own
// preset. The model has no directory, so nothing is read or saved.
TestCase {
    id: testCase

    function makeToolbar(packageName) {
        const model = createTemporaryObject(modelComponent, testCase);
        model.packageName = packageName;
        const overlay = createTemporaryObject(overlayComponent, testCase, {
            "model": model,
            "editing": true
        });
        const toolbar = createTemporaryObject(toolbarComponent, testCase, {
            "overlay": overlay
        });
        verify(toolbar);
        return toolbar;
    }

    // Opens the list and gives the entry of preset `id`, or null.
    function entry(toolbar, id) {
        if (!toolbar.presetsMenu.opened) {
            mouseClick(findChild(toolbar, "presets"));
            tryVerify(() => {
                return toolbar.presetsMenu.opened;
            });
        }
        return findChild(toolbar.presetsMenu.contentItem, "preset-" + id);
    }

    // Clicks the toolbar's button `name`, once the row is laid out with it:
    // the buttons under the hint come and go.
    function press(toolbar, name) {
        const button = findChild(toolbar, name);
        verify(button && button.visible);
        waitForRendering(toolbar);
        mouseClick(button);
    }

    function visibleChild(toolbar, name) {
        const child = findChild(toolbar, name);
        verify(child);
        return child.visible;
    }

    function test_the_list_has_the_templates() {
        const toolbar = makeToolbar("org.example.game");
        compare(toolbar.fitting.length, 5);
        verify(!toolbar.presetsMenu.opened);
        const pan = entry(toolbar, "pan-wasd");
        verify(pan);
        compare(pan.modelData.name, "Pan with WASD");
        verify(pan.modelData.description !== "");
        verify(entry(toolbar, "twin-stick"));
        verify(!entry(toolbar, "clash-of-clans"));
        // Nothing is offered for an app without a preset of its own.
        verify(!visibleChild(toolbar, "loadOffered"));
        compare(findChild(toolbar, "hint").text, "Add a control, then give it a key.");
        // The button closes the list again.
        mouseClick(findChild(toolbar, "presets"));
        tryVerify(() => {
            return !toolbar.presetsMenu.visible;
        });
    }

    function test_a_preset_loads_into_an_empty_layout() {
        const toolbar = makeToolbar("org.example.game");
        mouseClick(entry(toolbar, "tap-grid"));
        // At once: there was nothing to replace.
        compare(toolbar.model.count, 4);
        verify(toolbar.model.hasKey(Qt.Key_1));
        verify(toolbar.pending === null);
        verify(!visibleChild(toolbar, "confirmPreset"));
        tryVerify(() => {
            return !toolbar.presetsMenu.visible;
        });
        // Its markers are there to drag.
        tryVerify(() => {
            return findChild(toolbar.overlay, "control-3") !== null;
        });
    }

    function test_replacing_controls_asks_first() {
        const toolbar = makeToolbar("org.example.game");
        toolbar.overlay.addControl("tap");
        toolbar.overlay.keyPressed(Qt.Key_Q);
        compare(toolbar.overlay.selected, 0);
        mouseClick(entry(toolbar, "pan-wasd"));
        // Nothing changed yet.
        compare(toolbar.model.count, 1);
        verify(toolbar.model.hasKey(Qt.Key_Q));
        compare(findChild(toolbar, "hint").text, "Replace the controls here with the preset “Pan with WASD”?");
        verify(visibleChild(toolbar, "confirmPreset"));
        press(toolbar, "cancelPreset");
        verify(!visibleChild(toolbar, "confirmPreset"));
        compare(toolbar.model.count, 1);
        verify(toolbar.model.hasKey(Qt.Key_Q));
        // Again, and this time replaced.
        mouseClick(entry(toolbar, "pan-wasd"));
        press(toolbar, "confirmPreset");
        compare(toolbar.model.count, 1);
        verify(!toolbar.model.hasKey(Qt.Key_Q));
        verify(toolbar.model.hasKey(Qt.Key_W));
        verify(!visibleChild(toolbar, "confirmPreset"));
        // The control that was selected is gone.
        compare(toolbar.overlay.selected, -1);
    }

    function test_an_apps_own_preset_is_offered_not_loaded() {
        const toolbar = makeToolbar("com.supercell.clashofclans");
        compare(toolbar.fitting.length, 6);
        compare(toolbar.fitting[0].id, "clash-of-clans");
        // Offered, and nothing loaded.
        compare(toolbar.model.count, 0);
        compare(findChild(toolbar, "hint").text, "There is a preset for this app: Clash of Clans.");
        verify(visibleChild(toolbar, "loadOffered"));
        verify(entry(toolbar, "clash-of-clans"));
        mouseClick(findChild(toolbar, "presets"));
        press(toolbar, "loadOffered");
        compare(toolbar.model.count, 3);
        verify(toolbar.model.hasKey(Qt.Key_W));
        verify(toolbar.model.hasKey(Qt.Key_E));
        // With controls, no offer.
        verify(!visibleChild(toolbar, "loadOffered"));
    }

    function test_no_offer_once_there_are_controls() {
        const toolbar = makeToolbar("com.supercell.clashofclans");
        toolbar.overlay.addControl("dpad");
        verify(!visibleChild(toolbar, "loadOffered"));
        // The app's preset from the list asks like any other.
        mouseClick(entry(toolbar, "clash-of-clans"));
        compare(toolbar.model.count, 1);
        verify(visibleChild(toolbar, "confirmPreset"));
        // Leaving the editor forgets the question.
        toolbar.visible = false;
        verify(toolbar.pending === null);
        compare(toolbar.model.count, 1);
    }

    name: "ControlPresets"
    when: windowShown
    width: 1000
    height: 700
    visible: true

    Component {
        id: modelComponent

        ControlsModel {
            directory: ""
        }

    }

    Component {
        id: overlayComponent

        ControlsOverlay {
            y: 120
            width: 1000
            height: 500
        }

    }

    Component {
        id: toolbarComponent

        ControlsToolbar {
        }

    }

}
