import QtQuick
import QtQuick.Dialogs
import QtTest
import ZxPlayer.Core

// What Main.qml asks of ChangeQueue for a drop and for the file dialog, as
// QML calls it: with the urls a drag carries.
TestCase {
    id: testCase

    name: "Installable"

    ChangeQueue {
        id: changes
    }

    FileDialog {
        id: dialog

        nameFilters: [qsTr("Android apps (%1)").arg(changes.installablePatterns().join(" "))]
    }

    function test_a_drop_takes_apks_and_archives_of_them() {
        const urls = [Qt.url("file:///srv/a.apk"), Qt.url("file:///srv/Game.XAPK"), Qt.url("file:///srv/Game.apks"), Qt.url("file:///srv/Game.apkm")];
        for (const url of urls)
            verify(changes.installable(url), url);

        const others = [Qt.url("file:///srv/photo.png"), Qt.url("file:///srv/main.1.org.example.obb"), Qt.url("https://example.org/Game.xapk")];
        for (const url of others)
            verify(!changes.installable(url), url);

        // A drop of both kinds: only what can be installed is.
        verify(urls.concat(others).some((url) => {
            return changes.installable(url);
        }));
        verify(!others.some((url) => {
            return changes.installable(url);
        }));
    }

    function test_the_file_dialog_lists_every_kind() {
        compare(dialog.nameFilters, ["Android apps (*.apk *.xapk *.apks *.apkm)"]);
    }

}
