import "../../qml"
import QtQuick
import QtTest

TestCase {
    id: testCase

    function makeTile(props) {
        const tile = props ? createTemporaryObject(tileComponent, testCase, props) : createTemporaryObject(tileComponent, testCase);
        verify(tile);
        return tile;
    }

    function test_without_an_icon_it_shows_a_letter() {
        const tile = makeTile();
        verify(!tile.hasIcon);
        compare(tile.text, "alpha");
    }

    function test_a_busy_app_shows_a_spinner() {
        const tile = makeTile();
        const spinner = findChild(tile, "spinner");
        verify(spinner);
        verify(!spinner.running);
        tile.busy = "opening";
        verify(spinner.running);
        tile.busy = "";
        verify(!spinner.running);
    }

    function test_a_click_asks_only_while_enabled() {
        const tile = makeTile();
        clickSpy.target = tile;
        clickSpy.clear();
        mouseClick(tile);
        compare(clickSpy.count, 1);
        tile.enabled = false;
        mouseClick(tile);
        compare(clickSpy.count, 1);
    }

    name: "AppTile"
    when: windowShown
    // TestCase is invisible by default, and clicks only reach visible items.
    visible: true
    width: 400
    height: 200

    Component {
        id: tileComponent

        AppTile {
            packageName: "org.example.a"
            name: "alpha"
            iconUrl: ""
            busy: ""
        }

    }

    SignalSpy {
        id: clickSpy

        signalName: "clicked"
    }

}
