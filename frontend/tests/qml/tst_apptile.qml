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

    function test_a_mark_for_trouble_the_list_knows_of() {
        const tile = makeTile();
        const badge = findChild(tile, "compatBadge");
        verify(badge);
        verify(!badge.visible);
        tile.compat = "works";
        verify(!badge.visible);
        tile.compat = "unsupported";
        tile.compatNote = "It bans accounts.";
        verify(badge.visible);
        compare(badge.meaning, "Not supported");
        compare(badge.hint, "Not supported: It bans accounts.");
        tile.compat = "issues";
        tile.compatNote = "";
        compare(badge.hint, "Runs with trouble");
        tile.compat = "broken";
        compare(badge.meaning, "Doesn't run");
    }

    function test_a_menu_only_where_there_is_one() {
        const tile = makeTile();
        menuSpy.target = tile;
        menuSpy.clear();
        const more = findChild(tile, "more");
        verify(more);
        mouseMove(tile, 10, 10);
        verify(!more.visible);
        mouseClick(tile, 10, 10, Qt.RightButton);
        compare(menuSpy.count, 0);
        tile.hasMenu = true;
        mouseMove(tile, 12, 12);
        verify(more.visible);
        mouseClick(more);
        compare(menuSpy.count, 1);
        compare(menuSpy.signalArguments[0][0], more);
        mouseClick(tile, 10, 10, Qt.RightButton);
        compare(menuSpy.count, 2);
        compare(menuSpy.signalArguments[1][0], tile);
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

    SignalSpy {
        id: menuSpy

        signalName: "menuRequested"
    }

}
