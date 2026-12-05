import "../../qml"
import QtQuick
import QtTest

TestCase {
    id: testCase

    function makeSection(props) {
        const section = createTemporaryObject(sectionComponent, testCase, Object.assign({
            "gameModeAvailable": true
        }, props ?? {
        }));
        verify(section);
        settingSpy.target = section;
        settingSpy.clear();
        return section;
    }

    function child(item, name: string) {
        const found = findChild(item, name);
        verify(found, name);
        return found;
    }

    function test_the_switch_asks_and_shows_what_is() {
        const section = makeSection();
        const toggle = child(section, "gameMode");
        verify(toggle.enabled);
        verify(!toggle.checked);
        verify(!child(section, "gameModeStatus").visible);
        mouseClick(toggle);
        compare(settingSpy.count, 1);
        compare(settingSpy.signalArguments[0][0], "gameMode");
        compare(settingSpy.signalArguments[0][1], true);
        // The store hasn't changed yet.
        verify(!toggle.checked);
        section.gameMode = true;
        verify(toggle.checked);
    }

    function test_says_when_it_is_on() {
        const section = makeSection({
            "gameMode": true
        });
        verify(!child(section, "gameModeStatus").visible);
        section.gameModeActive = true;
        compare(child(section, "gameModeStatus").text, "On now.");
    }

    function test_without_gamemode_it_says_so() {
        const section = makeSection({
            "gameModeAvailable": false,
            "gameMode": true
        });
        verify(!child(section, "gameMode").enabled);
        verify(child(section, "gameModeStatus").text.startsWith("GameMode isn't installed."));
    }

    function test_a_group_gamemode_the_user_isnt_in_is_said() {
        const section = makeSection({
            "gameMode": true,
            "gameModeLacksGroup": true
        });
        const status = child(section, "gameModeStatus");
        verify(status.visible);
        verify(status.text.startsWith("You aren't in the group \"gamemode\""));
        section.gameModeActive = true;
        verify(status.text.startsWith("On now. You aren't in the group"));
    }

    function test_the_background_mode_is_off_and_asks() {
        const section = makeSection({
            "backgroundAvailable": true,
            "backgroundCanMute": true
        });
        const toggle = child(section, "backgroundMode");
        verify(toggle.visible);
        verify(!toggle.checked);
        verify(!child(section, "backgroundStatus").visible);
        const body = child(section, "backgroundBody").text;
        verify(body.indexOf("muted after a minute and frozen after 5 minutes") > 0, body);
        mouseClick(toggle);
        compare(settingSpy.count, 1);
        compare(settingSpy.signalArguments[0][0], "backgroundMode");
        compare(settingSpy.signalArguments[0][1], true);
        // The store hasn't changed yet.
        verify(!toggle.checked);
        section.backgroundMode = true;
        verify(toggle.checked);
    }

    function test_the_background_mode_says_where_android_is() {
        const section = makeSection({
            "backgroundAvailable": true,
            "backgroundCanMute": true,
            "backgroundMode": true
        });
        const status = child(section, "backgroundStatus");
        section.backgroundLevel = "muted";
        verify(status.visible);
        compare(status.text, "Muted now.");
        section.backgroundLevel = "frozen";
        compare(status.text, "Frozen now.");
        section.backgroundLevel = "";
        verify(!status.visible);
    }

    function test_without_adb_it_says_android_is_only_frozen() {
        const section = makeSection({
            "backgroundAvailable": true,
            "backgroundCanMute": false,
            "freezeSeconds": 90
        });
        verify(child(section, "backgroundMode").enabled);
        const status = child(section, "backgroundStatus");
        verify(status.visible);
        verify(status.text.startsWith("Android can't be muted here: that needs adb"));
        const body = child(section, "backgroundBody").text;
        verify(body.indexOf("frozen after 90 seconds") > 0, body);
        verify(body.indexOf("muted") < 0, body);
    }

    function test_a_service_without_the_background_mode_shows_no_row() {
        const section = makeSection();
        verify(!child(section, "backgroundMode").visible);
        verify(!child(section, "backgroundStatus").visible);
    }

    name: "PerformanceSettings"
    when: windowShown
    // TestCase is invisible by default, and clicks only reach visible items.
    visible: true
    width: 600
    height: 400

    Component {
        id: sectionComponent

        PerformanceSettings {
            width: 600
        }

    }

    SignalSpy {
        id: settingSpy

        signalName: "settingRequested"
    }

}
