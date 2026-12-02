import "../../qml"
import QtQuick
import QtTest
import ZxPlayer.Core

// The window end to end against the real daemon (docs/frontend.md), with
// simulated input on the real window: Start, on the window's own display
// (F7), launching Calculator into a tab of its own, uninstalling an app
// twice through Android's dialog, installing it again
// from its APK, Stop, then opening Calculator while Android is off, which
// starts it, and Stop again. Someone, or adb, must answer the two
// uninstall dialogs: Cancel the first, OK the second. Run by tst_e2e
// (ZX_E2E=1).
TestCase {
    id: testCase

    property var window: null
    property var apps: null
    property var changes: null
    property var grid: null

    function find(name) {
        const object = findChild(window, name);
        verify(object, "no " + name);
        return object;
    }

    // An item inside the visual tree, such as in an Android tab, where
    // findChild doesn't look (F7).
    function findItem(item, name) {
        if (!item)
            return null;

        if (item.objectName === name)
            return item;

        for (let i = 0; i < item.children.length; ++i) {
            const found = findItem(item.children[i], name);
            if (found)
                return found;

        }
        return null;
    }

    // The app's tile, scrolled into view, on Home (F7: apps have tabs).
    function tileOf(packageName) {
        const tabs = find("tabs");
        if (tabs.currentIndex !== 0)
            mouseClick(find("homeTab"));

        tryCompare(tabs, "currentIndex", 0);
        const row = apps.rowOf(packageName);
        verify(row >= 0, packageName + " is not listed");
        grid.positionViewAtIndex(row, GridView.Contain);
        tryVerify(() => {
            return grid.itemAtIndex(row) !== null;
        });
        return grid.itemAtIndex(row);
    }

    function lastStatus() {
        return changes.data(changes.index(changes.count - 1, 0), ChangeQueue.StateRole);
    }

    // Through the tile's menu, waiting up to Android's answer time and more.
    function uninstall(packageName) {
        const tile = tileOf(packageName);
        mouseClick(tile, tile.width / 2, tile.height / 2, Qt.RightButton);
        const menu = find("tileMenu");
        tryCompare(menu, "opened", true);
        mouseClick(menu.itemAt(0));
        tryCompare(changes, "active", true);
        console.log("e2e: waiting for an answer in Android's uninstall dialog for " + packageName);
        tryCompare(changes, "active", false, 400000);
        return lastStatus();
    }

    function initTestCase() {
        window = mainComponent.createObject(testCase);
        verify(window);
        apps = find("apps");
        changes = find("changes");
        grid = find("grid");
        tryCompare(DaemonClient, "available", true, 10000);
    }

    function cleanupTestCase() {
        if (window)
            window.destroy();

    }

    function test_1_start() {
        if (DaemonClient.state !== "stopped")
            skip("Android is " + DaemonClient.state + " already");

        const button = find("action");
        compare(button.text, "Start Android");
        mouseClick(button);
        tryCompare(DaemonClient, "state", "running", 120000);
        tryCompare(DaemonClient, "ready", true, 120000);
        tryCompare(apps, "loaded", true, 60000);
        verify(apps.count > 0);
        verify(grid.visible);
        verify(grid.canLaunch);
        // F7: on this window's display.
        compare(DaemonClient.display, DaemonClient.ownDisplay);
    }

    // The daemon learns how Android renders shortly after Ready (Gpu), and
    // the header warns when apps render on the CPU.
    function test_1b_gpu() {
        tryVerify(() => {
            return DaemonClient.gpu !== "";
        }, 60000, "no Gpu after Ready");
        console.log("e2e: Gpu is " + DaemonClient.gpu);
        const onCpu = DaemonClient.gpu === "software" || DaemonClient.gpu === "mixed";
        compare(find("gpuWarning").visible, onCpu);
    }

    function test_2_launch() {
        const tile = tileOf("com.android.calculator2");
        mouseClick(tile);
        compare(tile.busy, "opening");
        tryCompare(tile, "busy", "", 120000);
        verify(!find("failure").shown, "launching failed: " + find("failure").text);
        // F7: Calculator in a tab of its own, which shows.
        const windows = find("androidWindows");
        tryVerify(() => {
            return windows.rowOf("com.android.calculator2") >= 0;
        }, 30000, "no window for Calculator");
        tryCompare(find("tabs"), "currentIndex", windows.rowOf("com.android.calculator2") + 1, 5000);
        tryVerify(() => {
            const surface = findItem(window.contentItem, "androidSurface");
            return surface !== null && surface.surface !== null;
        }, 10000, "Calculator's tab shows no surface");
    }

    // A second app beside the first: both keep their tabs.
    function test_2b_second_app() {
        mouseClick(find("homeTab"));
        const tile = tileOf("com.android.deskclock");
        mouseClick(tile);
        tryCompare(tile, "busy", "", 120000);
        const windows = find("androidWindows");
        tryVerify(() => {
            return windows.rowOf("com.android.deskclock") >= 0;
        }, 30000, "no window for Clock");
        wait(3000);
        verify(windows.rowOf("com.android.calculator2") >= 0, "Calculator's window went away");
        verify(!find("failure").shown, find("failure").text);
    }

    function test_3_uninstall_cancelled() {
        compare(uninstall(e2ePackage), "cancelled");
        verify(apps.rowOf(e2ePackage) >= 0);
    }

    function test_4_uninstall() {
        compare(uninstall(e2ePackage), "done");
        tryVerify(() => {
            return apps.rowOf(e2ePackage) < 0;
        }, 30000, "the tile is still there");
    }

    function test_5_install() {
        verify(changes.install(Qt.resolvedUrl("file://" + e2eApk)));
        tryCompare(changes, "active", false, 600000);
        compare(lastStatus(), "done");
        tryVerify(() => {
            return apps.rowOf(e2ePackage) >= 0;
        }, 30000, "no tile for the installed app");
        // Scrolled to and shown for a moment.
        tryCompare(grid, "flashPackage", e2ePackage, 5000);
    }

    function test_6_stop() {
        const button = find("action");
        compare(button.text, "Stop Android");
        mouseClick(button);
        tryCompare(DaemonClient, "state", "stopped", 120000);
        // The apps stay, and a click would start Android (F6).
        verify(apps.count > 0);
        verify(grid.canLaunch);
    }

    // F6: with Android off, the apps come from their launcher entries, and
    // a click on one starts Android and opens it.
    function test_7_launch_while_off() {
        compare(DaemonClient.state, "stopped");
        verify(DaemonClient.capabilities.indexOf("cached-list") >= 0, "the daemon has no ListCachedApps");
        tryVerify(() => {
            return apps.rowOf("com.android.calculator2") >= 0;
        }, 10000, "Calculator isn't listed while Android is off");
        const tile = tileOf("com.android.calculator2");
        mouseClick(tile);
        compare(tile.busy, "starting");
        tryCompare(DaemonClient, "ready", true, 180000);
        tryCompare(tile, "busy", "", 120000);
        verify(!find("failure").shown, "launching failed: " + find("failure").text);
    }

    function test_8_stop_again() {
        const button = find("action");
        compare(button.text, "Stop Android");
        mouseClick(button);
        tryCompare(DaemonClient, "state", "stopped", 120000);
        verify(apps.count > 0);
    }

    name: "EndToEnd"

    Component {
        id: mainComponent

        Main {
        }

    }

}
