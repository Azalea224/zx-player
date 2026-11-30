import QtQuick
import QtQuick.Controls

// The apps as a grid of tiles (docs/frontend.md, "App grid"). A click, or
// Enter on the current tile, asks to launch the app.
GridView {
    id: grid

    // Android is up, so tiles can open their app.
    property bool canLaunch: true
    // The keyboard moved through the grid since the last click: only then
    // does the current tile show it.
    property bool keyboardNavigating: false

    signal launchRequested(string packageName)

    function launchCurrent() {
        const tile = currentItem as AppTile;
        if (canLaunch && tile)
            launchRequested(tile.packageName);

    }

    cellWidth: 128
    cellHeight: 136
    clip: true
    focus: true
    keyNavigationEnabled: true
    boundsBehavior: Flickable.StopAtBounds
    Keys.onPressed: (event) => {
        keyboardNavigating = true;
        event.accepted = false;
    }
    Keys.onReturnPressed: launchCurrent()
    Keys.onEnterPressed: launchCurrent()

    ScrollBar.vertical: ScrollBar {
    }

    // The grid through its attached property: a delegate is a component of
    // its own, outside this file's ids.
    delegate: AppTile {
        required property int index
        readonly property AppGrid view: GridView.view as AppGrid

        width: view.cellWidth - 8
        height: view.cellHeight - 8
        enabled: view.canLaunch
        current: GridView.isCurrentItem && view.activeFocus && view.keyboardNavigating
        onClicked: {
            view.keyboardNavigating = false;
            view.currentIndex = index;
            view.launchRequested(packageName);
        }
    }

}
