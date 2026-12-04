import "../../qml"
import QtQuick
import QtTest

TestCase {
    id: testCase

    function makePanel() {
        changes.clear();
        const panel = createTemporaryObject(panelComponent, testCase);
        verify(panel);
        dismissSpy.target = panel;
        dismissSpy.clear();
        return panel;
    }

    function add(kind, status, label, message, result) {
        changes.append({
            "kind": kind,
            "label": label,
            "status": status,
            "message": message ?? "",
            "result": result ?? ""
        });
    }

    function rowText(panel, row) {
        tryVerify(() => {
            return panel.itemAtIndex(row) !== null;
        });
        return panel.itemAtIndex(row).text;
    }

    function test_each_row_says_where_its_change_is() {
        const panel = makePanel();
        add("install", "running", "F-Droid.apk");
        add("install", "waiting", "b.apk");
        add("install", "done", "F-Droid.apk", "", "org.fdroid.fdroid");
        add("install", "failed", "c.apk", "Android did not install it");
        add("remove", "cancelled", "Calculator");
        compare(rowText(panel, 0), "Installing F-Droid.apk…");
        compare(rowText(panel, 1), "Waiting to install b.apk");
        // The app list's name for the installed package.
        compare(rowText(panel, 2), "Installed F-Droid");
        compare(rowText(panel, 3), "Couldn't install c.apk: Android did not install it");
        compare(rowText(panel, 4), "Kept Calculator");
    }

    function test_a_store_is_called_by_its_name() {
        const panel = makePanel();
        add("store", "running", "F-Droid");
        add("store", "waiting", "Aurora Store");
        add("store", "done", "F-Droid", "", "org.fdroid.fdroid");
        add("store", "failed", "Obtainium", "the download failed");
        compare(rowText(panel, 0), "Downloading and installing F-Droid…");
        compare(rowText(panel, 1), "Waiting to install Aurora Store");
        compare(rowText(panel, 2), "Installed F-Droid");
        compare(rowText(panel, 3), "Couldn't install Obtainium: the download failed");
    }

    function test_a_removal_says_where_to_answer() {
        const panel = makePanel();
        add("remove", "running", "Calculator");
        const text = rowText(panel, 0);
        verify(text.startsWith("Uninstalling Calculator"));
        verify(text.indexOf("Android's dialog") >= 0);
    }

    function test_finished_rows_close_by_themselves_failures_stay() {
        const panel = makePanel();
        add("install", "failed", "c.apk", "no");
        add("remove", "done", "Calculator");
        tryCompare(dismissSpy, "count", 1, 2000);
        compare(dismissSpy.signalArguments[0][0], 1);
        wait(150);
        compare(dismissSpy.count, 1);
    }

    name: "ChangesPanel"
    when: windowShown
    width: 600
    height: 400

    ListModel {
        id: changes
    }

    Component {
        id: panelComponent

        ChangesPanel {
            width: 600
            model: changes
            autoDismissMs: 50
            nameOf: (packageName) => {
                return packageName === "org.fdroid.fdroid" ? "F-Droid" : packageName;
            }
        }

    }

    SignalSpy {
        id: dismissSpy

        signalName: "dismissRequested"
    }

}
