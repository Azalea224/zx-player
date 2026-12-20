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

    function test_with_adb_the_density_is_asked_for_at_once() {
        const section = makeSection({
            "densityLive": true
        });
        const box = child(section, "density");
        // Nothing asked for over adb yet: what Android's properties say.
        compare(box.currentText, "240 dpi");
        verify(child(section, "densityNote").text.indexOf("at once") >= 0);
        box.activated(section.densities.indexOf(320));
        compare(settingSpy.count, 1);
        compare(settingSpy.signalArguments[0][0], "androidDensity");
        compare(settingSpy.signalArguments[0][1], 320);
        // Nothing waits for "Apply", and nothing goes the password's way.
        verify(!child(section, "displayApply").enabled);
        compare(changeSpy.count, 0);
        // The view shows what the setting says, over the property's.
        compare(box.currentText, "240 dpi");
        section.liveDensity = 320;
        compare(box.currentText, "320 dpi");
        // One that is no preset shows too.
        section.liveDensity = 300;
        compare(box.currentText, "300 dpi");
        verify(section.densities.indexOf(300) >= 0);
        // It works where the properties can't be changed.
        section.supported = false;
        verify(box.enabled);
        compare(child(section, "displayStatus").text, "Android's properties can't be changed on this system.");
    }

    function test_androids_own_density_takes_both_ways_out() {
        const section = makeSection({
            "densityLive": true,
            "liveDensity": 320
        });
        const box = child(section, "density");
        const note = child(section, "densityPropertyNote");
        compare(box.currentText, "320 dpi");
        verify(!note.visible);
        // The override goes at once; the property's 240 needs "Apply".
        box.activated(0);
        compare(settingSpy.count, 1);
        compare(settingSpy.signalArguments[0][0], "androidDensity");
        compare(settingSpy.signalArguments[0][1], 0);
        section.liveDensity = 0;
        compare(box.currentText, "Android's own");
        verify(note.visible);
        compare(note.text, "Android's properties still set 240 dpi: press Apply below to take that out too.");
        mouseClick(child(section, "displayApply"));
        compare(changeSpy.count, 1);
        compare(changeSpy.signalArguments[0][0], {
            "density": 0
        });
        // As SettingsPage does when the model says it changed.
        section.density = 0;
        section.reset();
        compare(box.currentText, "Android's own");
        verify(!note.visible);
        verify(!child(section, "displayApply").enabled);
        // With no density in the properties nothing is left to apply.
        box.activated(section.densities.indexOf(400));
        box.activated(0);
        compare(settingSpy.count, 3);
        verify(!child(section, "displayApply").enabled);
        verify(!note.visible);
        // Left unapplied, the property's density shows again: it holds.
        section.density = 240;
        section.reset();
        compare(box.currentText, "240 dpi");
        // Another density picked forgets the pick of Android's own.
        box.activated(0);
        verify(child(section, "displayApply").enabled);
        box.activated(section.densities.indexOf(400));
        verify(!child(section, "displayApply").enabled);
    }

    function test_the_density_says_what_android_refused_and_what_it_keeps() {
        const section = makeSection({
            "densityLive": true,
            "densityError": "adb: no such thing"
        });
        const error = child(section, "densityError");
        verify(error.visible);
        compare(error.text, "Android didn't take the density: adb: no such thing");
        section.densityError = "";
        verify(!error.visible);
        // Without adb the property's way, as before; a density set over
        // adb earlier is still Android's, and the section says so.
        const keeps = child(section, "densityOverrideNote");
        verify(!keeps.visible);
        section.densityLive = false;
        section.liveDensity = 320;
        verify(keeps.visible);
        verify(keeps.text.indexOf("320 dpi") >= 0);
        compare(child(section, "density").currentText, "240 dpi");
        verify(child(section, "densityNote").text.indexOf("Apply") >= 0);
        child(section, "density").activated(section.densities.indexOf(400));
        compare(settingSpy.count, 0);
        verify(child(section, "displayApply").enabled);
    }

    function test_the_device_profile_is_picked_from_the_daemons_list() {
        const section = makeSection({
            "devices": ["pixel-7-pro", "rog-phone-7"],
            "deviceNames": ["Google Pixel 7 Pro", "ASUS ROG Phone 7"]
        });
        const box = child(section, "device");
        const apply = child(section, "displayApply");
        verify(box.visible);
        compare(box.model, ["The image's own", "Google Pixel 7 Pro", "ASUS ROG Phone 7"]);
        compare(box.currentText, "The image's own");
        // What it is for, when it holds, and that nobody has seen it take.
        const note = child(section, "deviceNote").text;
        verify(note.indexOf("games") >= 0 && note.indexOf("next start") >= 0);
        // Picking changes nothing yet.
        box.activated(2);
        compare(box.currentText, "ASUS ROG Phone 7");
        compare(changeSpy.count, 0);
        verify(apply.enabled);
        mouseClick(apply);
        compare(changeSpy.count, 1);
        compare(changeSpy.signalArguments[0][0], {
            "device": "rog-phone-7"
        });
        // As SettingsPage does when the model says it changed.
        section.device = "rog-phone-7";
        section.reset();
        compare(box.currentText, "ASUS ROG Phone 7");
        verify(!apply.enabled);
        // Back to the image's own, with a density, in one change.
        box.activated(0);
        child(section, "density").activated(section.densities.indexOf(320));
        mouseClick(apply);
        compare(changeSpy.signalArguments[1][0], {
            "density": 320,
            "device": ""
        });
        // Picking what is already set leaves nothing to apply.
        section.reset();
        box.activated(2);
        verify(!apply.enabled);
        section.busy = true;
        verify(!box.enabled);
    }

    function test_a_device_set_by_hand_shows_and_cant_be_picked() {
        const section = makeSection({
            "devices": ["pixel-7-pro"],
            "deviceNames": ["Google Pixel 7 Pro"],
            "device": "custom"
        });
        const box = child(section, "device");
        compare(box.model, ["The image's own", "Google Pixel 7 Pro", "Set by hand"]);
        compare(box.currentText, "Set by hand");
        box.activated(2);
        verify(!child(section, "displayApply").enabled);
        box.activated(1);
        mouseClick(child(section, "displayApply"));
        compare(changeSpy.signalArguments[0][0], {
            "device": "pixel-7-pro"
        });
        // A name the daemon didn't send: the id instead.
        section.deviceNames = [];
        compare(box.model[1], "pixel-7-pro");
        // A daemon without profiles offers none.
        section.devices = [];
        verify(!box.visible);
    }

    function test_the_clipboard_is_shared_until_switched_off() {
        const section = makeSection({
        });
        const share = child(section, "shareClipboard");
        verify(share.visible && share.enabled && share.checked);
        settingSpy.target = section;
        settingSpy.clear();
        mouseClick(share);
        compare(settingSpy.count, 1);
        compare(settingSpy.signalArguments[0][0], "shareClipboard");
        compare(settingSpy.signalArguments[0][1], false);
        // The view shows what the setting says.
        verify(share.checked);
        section.shareClipboard = false;
        verify(!share.checked);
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
        verify(!child(section, "device").enabled);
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
            verify(!child(section, "device").visible);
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
