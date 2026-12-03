import "../../qml"
import QtQuick
import QtTest

TestCase {
    id: testCase

    function makeGrid(props) {
        const grid = props ? createTemporaryObject(gridComponent, testCase, props) : createTemporaryObject(gridComponent, testCase);
        verify(grid);
        tryCompare(grid, "count", 2);
        launchSpy.target = grid;
        launchSpy.clear();
        return grid;
    }

    function test_a_click_asks_to_launch_that_app() {
        const grid = makeGrid();
        const tile = grid.itemAtIndex(1);
        verify(tile);
        mouseClick(tile);
        compare(launchSpy.count, 1);
        compare(launchSpy.signalArguments[0][0], "org.example.b");
        compare(grid.currentIndex, 1);
    }

    function test_enter_launches_the_current_app() {
        const grid = makeGrid();
        grid.forceActiveFocus();
        grid.currentIndex = 0;
        keyClick(Qt.Key_Return);
        compare(launchSpy.count, 1);
        compare(launchSpy.signalArguments[0][0], "org.example.a");
    }

    function test_the_current_tile_shows_only_after_a_key() {
        const grid = makeGrid();
        grid.forceActiveFocus();
        verify(!grid.itemAtIndex(0).current);
        keyClick(Qt.Key_Right);
        compare(grid.currentIndex, 1);
        verify(grid.itemAtIndex(1).current);
        mouseClick(grid.itemAtIndex(0));
        verify(!grid.itemAtIndex(0).current);
    }

    function test_reveal_shows_the_app_for_a_moment() {
        const grid = makeGrid();
        grid.reveal(1, "org.example.b");
        verify(grid.itemAtIndex(1).flashing);
        verify(!grid.itemAtIndex(0).flashing);
        tryVerify(() => {
            return !grid.itemAtIndex(1).flashing;
        }, 5000);
    }

    function test_uninstall_is_asked_for_from_a_tile_menu() {
        const grid = makeGrid({
            "canRemove": true
        });
        removeSpy.target = grid;
        removeSpy.clear();
        const menu = findChild(grid, "tileMenu");
        verify(menu);
        grid.openMenu(grid.itemAtIndex(1), "org.example.b", "bravo");
        tryCompare(menu, "opened", true);
        const uninstall = menu.itemAt(0);
        compare(uninstall.text, "Uninstall bravo");
        uninstall.triggered();
        compare(removeSpy.count, 1);
        compare(removeSpy.signalArguments[0][0], "org.example.b");
        compare(removeSpy.signalArguments[0][1], "bravo");
        menu.close();
    }

    function test_tiles_and_the_menu_show_what_the_list_knows() {
        const grid = makeGrid({
            "canRemove": true,
            "compatOf": (packageName) => {
                return packageName === "org.example.b" ? {
                    "state": "unsupported",
                    "note": "It bans accounts."
                } : {
                };
            }
        });
        verify(!findChild(grid.itemAtIndex(0), "compatBadge").visible);
        verify(findChild(grid.itemAtIndex(1), "compatBadge").visible);
        compare(grid.itemAtIndex(1).compatNote, "It bans accounts.");
        compatSpy.target = grid;
        compatSpy.clear();
        const menu = findChild(grid, "tileMenu");
        const item = findChild(menu, "compat");
        grid.openMenu(grid.itemAtIndex(0), "org.example.a", "alpha");
        tryCompare(menu, "opened", true);
        verify(!item.visible);
        menu.close();
        tryCompare(menu, "visible", false);
        grid.openMenu(grid.itemAtIndex(1), "org.example.b", "bravo");
        tryCompare(menu, "opened", true);
        verify(item.visible);
        item.triggered();
        compare(compatSpy.count, 1);
        compare(compatSpy.signalArguments[0][0], "org.example.b");
    }

    function test_the_menu_key_opens_the_current_tiles_menu() {
        const grid = makeGrid({
            "canRemove": true
        });
        const menu = findChild(grid, "tileMenu");
        grid.forceActiveFocus();
        grid.currentIndex = 0;
        keyClick(Qt.Key_Menu);
        tryCompare(menu, "opened", true);
        compare(menu.itemAt(0).text, "Uninstall alpha");
        menu.close();
    }

    function test_no_menu_without_removal() {
        const grid = makeGrid();
        const menu = findChild(grid, "tileMenu");
        grid.openMenu(grid.itemAtIndex(0), "org.example.a", "alpha");
        wait(50);
        verify(!menu.opened);
    }

    function test_nothing_launches_while_android_is_down() {
        const grid = makeGrid({
            "canLaunch": false
        });
        mouseClick(grid.itemAtIndex(0));
        grid.forceActiveFocus();
        keyClick(Qt.Key_Return);
        compare(launchSpy.count, 0);
    }

    name: "AppGrid"
    when: windowShown
    // TestCase is invisible by default, and clicks only reach visible items.
    visible: true
    width: 600
    height: 400

    ListModel {
        id: apps

        ListElement {
            packageName: "org.example.a"
            name: "alpha"
            iconUrl: ""
            busy: ""
        }

        ListElement {
            packageName: "org.example.b"
            name: "bravo"
            iconUrl: ""
            busy: ""
        }

    }

    Component {
        id: gridComponent

        AppGrid {
            width: 600
            height: 400
            model: apps
        }

    }

    SignalSpy {
        id: compatSpy

        signalName: "compatRequested"
    }

    SignalSpy {
        id: removeSpy

        signalName: "removeRequested"
    }

    SignalSpy {
        id: launchSpy

        signalName: "launchRequested"
    }

}
