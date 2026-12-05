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
