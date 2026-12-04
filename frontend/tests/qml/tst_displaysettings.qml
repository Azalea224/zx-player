import "../../qml"
import QtQuick
import QtTest

TestCase {
    id: testCase

    // A machine whose properties can be changed, with waydroid-nvidia's
    // hwcomposer (docs/api.md, GetTuning).
    function makeSection(props) {
        const section = createTemporaryObject(sectionComponent, testCase, Object.assign({
            "available": true,
            "loaded": true,
            "supported": true,
            "density": 240,
            "reconnect": false,
            "reconnectKnown": true
        }, props ?? {
        }));
        verify(section);
        followSpy.target = section;
        followSpy.clear();
        changeSpy.target = section;
        changeSpy.clear();
        settingSpy.target = section;
        settingSpy.clear();
        return section;
    }

    function child(item, name: string) {
        const found = findChild(item, name);
        verify(found, name);
        return found;
    }

    function test_the_follow_switch_asks_and_shows_what_is() {
        const section = makeSection();
        const toggle = child(section, "followWindow");
        verify(!toggle.checked);
        mouseClick(toggle);
        compare(followSpy.count, 1);
        compare(followSpy.signalArguments[0][0], true);
        // The store hasn't changed yet.
        verify(!toggle.checked);
        section.followWindow = true;
        verify(toggle.checked);
    }

    function test_the_windows_other_settings_ask_by_their_key() {
        const section = makeSection();
        const render = child(section, "renderMode");
        compare(render.currentText, "The window's size");
        render.activated(section.renderModes.findIndex((entry) => {
            return entry.mode === "720";
        }));
        compare(settingSpy.count, 1);
        compare(settingSpy.signalArguments[0][0], "renderSize");
        compare(settingSpy.signalArguments[0][1], "720");
        // What the store has shows, also a value it doesn't know.
        // On a 16:9 screen a fixed resolution is named whole.
        section.renderMode = "720";
        compare(render.currentText, "1280 × 720");
        section.renderMode = "2160";
        compare(render.currentText, "3840 × 2160 (4K)");
        section.screenShape = "window";
        compare(render.currentText, "2160p (4K)");
        section.screenShape = "16:9";
        section.renderMode = "junk";
        compare(render.currentText, "The window's size");
        // The screen's shape: 16:9 unless the window's is asked for.
        const shape = child(section, "screenShape");
        compare(shape.currentText, "16:9");
        shape.activated(1);
        compare(settingSpy.signalArguments[1][0], "screenShape");
        compare(settingSpy.signalArguments[1][1], "window");
        section.screenShape = "window";
        compare(shape.currentText, "The window's");
        const cap = child(section, "fpsCap");
        compare(cap.currentText, "The monitor's");
        cap.activated(section.fpsCaps.indexOf(30));
        compare(settingSpy.signalArguments[2][0], "fpsCap");
        compare(settingSpy.signalArguments[2][1], 30);
        section.fpsCap = 30;
        compare(cap.currentText, "30 fps");
        const fps = child(section, "showFps");
        verify(!fps.checked);
        mouseClick(fps);
        compare(settingSpy.signalArguments[3][0], "showFps");
        compare(settingSpy.signalArguments[3][1], true);
        verify(!fps.checked);
        section.showFps = true;
        verify(fps.checked);
    }

    function test_following_says_when_the_driver_wants_the_reconnect() {
        const section = makeSection({
            "followWindow": true
        });
        const note = child(section, "followNeedsReconnect");
        verify(note.visible);
        section.reconnect = true;
        verify(!note.visible);
        // Upstream's hwcomposer re-plugs anyway.
        section.reconnect = false;
        section.reconnectKnown = false;
        verify(!note.visible);
        verify(!child(section, "reconnect").visible);
    }

    function test_shows_the_density_also_one_that_is_not_a_preset() {
        const section = makeSection();
        const box = child(section, "density");
        compare(box.currentText, "240 dpi");
        compare(box.model[0], "Android's own");
        section.density = 0;
        compare(box.currentText, "Android's own");
        section.density = 300;
        compare(box.currentText, "300 dpi");
        compare(section.densities, [0, 160, 200, 240, 280, 300, 320, 400, 480]);
    }

    function test_picks_are_applied_together_and_only_what_differs() {
        const section = makeSection();
        const apply = child(section, "displayApply");
        const box = child(section, "density");
        verify(!apply.enabled);
        verify(!child(section, "displayApplyNote").visible);
        // Picking changes nothing yet.
        box.activated(section.densities.indexOf(320));
        compare(box.currentText, "320 dpi");
        compare(changeSpy.count, 0);
        verify(apply.enabled);
        verify(child(section, "displayApplyNote").visible);
        verify(!child(section, "reconnectPending").visible);
        mouseClick(child(section, "reconnect"));
        verify(child(section, "reconnect").checked);
        // Picked is not on: the section says so until it is applied.
        verify(child(section, "reconnectPending").visible);
        compare(child(section, "reconnectPending").text, "Not on yet: press Apply below.");
        mouseClick(apply);
        compare(changeSpy.count, 1);
        compare(changeSpy.signalArguments[0][0], {
            "density": 320,
            "reconnect": true
        });
        // Picking what is already set leaves nothing to apply.
        section.reset();
        box.activated(section.densities.indexOf(240));
        verify(!apply.enabled);
        mouseClick(child(section, "reconnect"));
        mouseClick(apply);
        compare(changeSpy.count, 2);
        compare(changeSpy.signalArguments[1][0], {
            "reconnect": true
        });
    }

    function test_the_navigation_bar_switches_at_once() {
        const section = makeSection({
            "navbarAvailable": true
        });
        const bar = child(section, "navbar");
        verify(bar.visible && bar.enabled && bar.checked);
        settingSpy.target = section;
        settingSpy.clear();
        mouseClick(bar);
        compare(settingSpy.count, 1);
        compare(settingSpy.signalArguments[0][0], "androidNavbar");
        compare(settingSpy.signalArguments[0][1], false);
        // The view shows what the setting says, and nothing waits for "Apply".
        verify(bar.checked);
        section.navbar = false;
        verify(!bar.checked);
        verify(!child(section, "displayApply").enabled);
        // Without adb it says why it can't.
        section.navbarAvailable = false;
        verify(!bar.enabled);
        verify(child(section, "navbarNote").text.indexOf("adb") >= 0);
    }

    function test_a_change_underway_then_done() {
        const section = makeSection();
        child(section, "density").activated(section.densities.indexOf(320));
        section.busy = true;
        verify(!child(section, "displayApply").enabled);
        verify(!child(section, "density").enabled);
        verify(!child(section, "reconnect").enabled);
        compare(child(section, "displayStatus").text, "Stopping Android, then waiting for your password…");
        // As SettingsPage does when the model says it changed.
        section.density = 320;
        section.busy = false;
        section.result = "changed";
        section.reset();
        compare(child(section, "density").currentText, "320 dpi");
        verify(!child(section, "displayApply").enabled);
        compare(child(section, "displayStatus").text, "Done. Start Android to see it.");
    }

    function test_a_dismissed_dialog_keeps_the_picks() {
        const section = makeSection();
        child(section, "density").activated(section.densities.indexOf(320));
        section.busy = true;
        section.busy = false;
        compare(child(section, "density").currentText, "320 dpi");
        verify(child(section, "displayApply").enabled);
        verify(!child(section, "displayStatus").visible);
    }

    function test_a_failure_says_why() {
        const section = makeSection({
            "error": "ARM translation is being changed"
        });
        compare(child(section, "displayStatus").text, "Couldn't change it: ARM translation is being changed");
    }

    function test_where_the_properties_cant_be_changed() {
        const section = makeSection({
            "supported": false,
            "reason": "it needs polkit's pkexec"
        });
        verify(!child(section, "density").enabled);
        verify(!child(section, "displayApply").visible);
        compare(child(section, "displayStatus").text, "Density can't be changed on this system: it needs polkit's pkexec.");
    }

    function test_without_the_daemons_properties_only_the_windows_setting() {
        for (const props of [{
            "available": false
        }, {
            "loaded": false
        }]) {
            const section = makeSection(props);
            verify(section.visible);
            verify(child(section, "followWindow").visible);
            verify(child(section, "renderMode").visible);
            verify(child(section, "fpsCap").visible);
            verify(child(section, "showFps").visible);
            verify(!child(section, "density").visible);
            verify(!child(section, "reconnect").visible);
            verify(!child(section, "displayApply").visible);
            verify(!child(section, "displayStatus").visible);
            verify(!child(section, "followNeedsReconnect").visible);
        }
    }

    name: "DisplaySettings"
    when: windowShown
    // TestCase is invisible by default, and clicks only reach visible items.
    visible: true
    width: 600
    height: 900

    Component {
        id: sectionComponent

        DisplaySettings {
            width: 600
        }

    }

    SignalSpy {
        id: followSpy

        signalName: "followWindowRequested"
    }

    SignalSpy {
        id: settingSpy

        signalName: "settingRequested"
    }

    SignalSpy {
        id: changeSpy

        signalName: "changeRequested"
    }

}
