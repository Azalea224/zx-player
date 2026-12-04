import "../../qml"
import QtQuick
import QtTest

TestCase {
    id: testCase

    // After a check that found 0.2.0 out, for a package from the AUR
    // (docs/api.md, CheckUpdate).
    function makeSection(props) {
        const section = createTemporaryObject(sectionComponent, testCase, Object.assign({
            "available": true,
            "checked": true,
            "current": "0.1.0",
            "latest": "0.2.0",
            "newer": true,
            "url": "https://github.com/Azalea224/zx-player/releases/tag/v0.2.0",
            "install": "pacman",
            "packageName": "zx-player-bin"
        }, props ?? {
        }));
        verify(section);
        checkSpy.target = section;
        checkSpy.clear();
        openSpy.target = section;
        openSpy.clear();
        return section;
    }

    function child(item, name: string) {
        const found = findChild(item, name);
        verify(found, name);
        return found;
    }

    function test_status_data() {
        return [{
            "tag": "up to date",
            "props": {
                "latest": "0.1.0",
                "newer": false
            },
            "text": "zx-player 0.1.0 is the newest version."
        }, {
            "tag": "pacman",
            "props": {
            },
            "text": "zx-player 0.2.0 is out. Take the package zx-player-bin, or its PKGBUILD, from the release's page and install it again."
        }, {
            "tag": "pacman, package not known",
            "props": {
                "packageName": ""
            },
            "text": "zx-player 0.2.0 is out. Take the package zx-player, or its PKGBUILD, from the release's page and install it again."
        }, {
            "tag": "appimage",
            "props": {
                "install": "appimage",
                "packageName": ""
            },
            "text": "zx-player 0.2.0 is out. Download the new AppImage from its release page."
        }, {
            "tag": "source",
            "props": {
                "install": "source",
                "packageName": ""
            },
            "text": "zx-player 0.2.0 is out. Update the source tree, then build and install it again."
        }, {
            "tag": "failed",
            "props": {
                "checked": false,
                "current": "",
                "latest": "",
                "newer": false,
                "error": "GitHub didn't answer"
            },
            "text": "Couldn't check for updates: GitHub didn't answer"
        }, {
            "tag": "failed after a check that worked",
            "props": {
                "error": "GitHub didn't answer"
            },
            "text": "Couldn't check for updates: GitHub didn't answer"
        }, {
            "tag": "not checked yet",
            "props": {
                "checked": false,
                "current": "",
                "latest": "",
                "newer": false
            },
            "text": ""
        }];
    }

    function test_status(data) {
        const section = makeSection(data.props);
        const status = child(section, "zxUpdateStatus");
        compare(status.text, data.text);
        compare(status.visible, data.text !== "");
    }

    function test_shows_the_installed_version_once_known() {
        const section = makeSection({
            "checked": false,
            "current": "",
            "newer": false
        });
        const version = child(section, "installedVersion");
        compare(version.text, "");
        section.current = "0.1.0";
        compare(version.text, "Version 0.1.0");
    }

    function test_shows_its_own_version_and_another_service() {
        const section = makeSection({
            "checked": false,
            "newer": false,
            "own": "0.3.1",
            "service": "0.3.1"
        });
        const version = child(section, "installedVersion");
        // Before any check, and whatever the daemon is.
        compare(version.text, "Version 0.3.1");
        section.service = "0.3.0";
        compare(version.text, "Version 0.3.1, its service 0.3.0");
        section.service = "";
        compare(version.text, "Version 0.3.1");
    }

    function test_the_button_asks_and_waits() {
        const section = makeSection({
            "checked": false,
            "newer": false
        });
        const button = child(section, "checkUpdate");
        compare(button.text, "Check for updates");
        verify(button.enabled);
        mouseClick(button);
        compare(checkSpy.count, 1);
        section.checking = true;
        compare(button.text, "Checking…");
        verify(!button.enabled);
        verify(!child(section, "zxUpdateStatus").visible);
        mouseClick(button);
        compare(checkSpy.count, 1);
        section.checking = false;
        verify(button.enabled);
    }

    function test_release_notes_open_the_release() {
        const section = makeSection();
        const button = child(section, "releaseNotes");
        verify(button.visible);
        mouseClick(button);
        compare(openSpy.count, 1);
        compare(openSpy.signalArguments[0][0], "https://github.com/Azalea224/zx-player/releases/tag/v0.2.0");
        compare(checkSpy.count, 0);
        // Only for a newer release.
        section.newer = false;
        verify(!button.visible);
    }

    function test_a_daemon_that_cant_check() {
        verify(makeSection().visible);
        verify(!makeSection({
            "available": false
        }).visible);
    }

    name: "UpdateSettings"
    when: windowShown
    // TestCase is invisible by default, and clicks only reach visible items.
    visible: true
    width: 600
    height: 400

    Component {
        id: sectionComponent

        UpdateSettings {
            width: 600
        }

    }

    SignalSpy {
        id: checkSpy

        signalName: "checkRequested"
    }

    SignalSpy {
        id: openSpy

        signalName: "openRequested"
    }

}
