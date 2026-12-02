import QtQuick
import QtQuick.Controls

// The apps as a grid of tiles (docs/frontend.md, "App grid"). A click, or
// Enter on the current tile, asks to launch the app.
GridView {
    id: grid

    // Tiles can open their app: Android is up, or the app waits for it.
    property bool canLaunch: true
    // The keyboard moved through the grid since the last click: only then
    // does the current tile show it.
    property bool keyboardNavigating: false
    // The app being shown for a moment, e.g. just installed.
    property string flashPackage: ""
    // Apps can be uninstalled: tiles have a menu.
    property bool canRemove: false

    signal launchRequested(string packageName)
    signal removeRequested(string packageName, string name)

    // A tile's menu, under `at` (the tile, or its "⋮" button).
    function openMenu(at: Item, packageName: string, name: string) {
        if (!canRemove)
            return ;

        tileMenu.packageName = packageName;
        tileMenu.name = name;
        tileMenu.popup(at, 0, at.height);
    }

    // Scroll to an app and show it for a moment.
    function reveal(row: int, packageName: string) {
        positionViewAtIndex(row, GridView.Contain);
        flashPackage = packageName;
        flashTimer.restart();
    }

    function launchCurrent() {
        const tile = currentItem as AppTile;
        if (canLaunch && tile)
            launchRequested(tile.packageName);

    }

    cellWidth: 126
    cellHeight: 126
    clip: true
    focus: true
    keyNavigationEnabled: true
    boundsBehavior: Flickable.StopAtBounds
    Keys.onPressed: (event) => {
        keyboardNavigating = true;
        event.accepted = false;
    }
    Keys.onMenuPressed: {
        const tile = currentItem as AppTile;
        if (tile)
            openMenu(tile, tile.packageName, tile.name);

    }
    Keys.onReturnPressed: launchCurrent()
    Keys.onEnterPressed: launchCurrent()

    Menu {
        id: tileMenu

        property string packageName
        property string name

        objectName: "tileMenu"

        MenuItem {
            objectName: "uninstall"
            text: qsTr("Uninstall %1").arg(tileMenu.name)
            onTriggered: grid.removeRequested(tileMenu.packageName, tileMenu.name)
        }

    }

    Timer {
        id: flashTimer

        interval: 3000
        onTriggered: grid.flashPackage = ""
    }

    ScrollBar.vertical: ScrollBar {
    }

    // The grid through its attached property: a delegate is a component of
    // its own, outside this file's ids.
    delegate: AppTile {
        required property int index
        readonly property AppGrid view: GridView.view as AppGrid

        width: view.cellWidth - 10
        height: view.cellHeight - 10
        enabled: view.canLaunch
        current: GridView.isCurrentItem && view.activeFocus && view.keyboardNavigating
        flashing: packageName === view.flashPackage
        hasMenu: view.canRemove
        onMenuRequested: (at) => {
            view.openMenu(at, packageName, name);
        }
        onClicked: {
            view.keyboardNavigating = false;
            view.currentIndex = index;
            view.launchRequested(packageName);
        }
    }

}
