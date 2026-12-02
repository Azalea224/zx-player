import "../../qml"
import QtQuick
import QtTest

TestCase {
    id: testCase

    // An AMD machine with nothing installed (docs/api.md, GetTranslation).
    function makeSection(props) {
        const section = createTemporaryObject(sectionComponent, testCase, Object.assign({
            "available": true,
            "loaded": true,
            "supported": true,
            "recommended": "libndk",
            "layers": [{
                "id": "libndk",
                "name": "libndk_translation",
                "source": "github.com/a/ndk",
                "size": 1.78271e+07
            }, {
                "id": "libhoudini",
                "name": "libhoudini",
                "source": "github.com/a/houdini",
                "size": 7.5153e+07
            }]
        }, props ?? {
        }));
        verify(section);
        requestSpy.target = section;
        requestSpy.clear();
        return section;
    }

    function child(item, name: string) {
        const found = findChild(item, name);
        verify(found, name);
        return found;
    }

    function test_offers_the_recommended_layer_and_names_its_source() {
        const section = makeSection();
        verify(section.visible);
        const picker = child(section, "translationLayer");
        compare(picker.currentText, "libndk_translation (recommended here)");
        compare(child(section, "translationInstalled").text, "Not installed");
        const source = child(section, "translationSource");
        verify(source.visible);
        verify(source.text.includes("18 MB from github.com/a/ndk"), source.text);
        verify(source.text.includes("proprietary"));
        verify(!child(section, "translationRemove").visible);
        verify(!child(section, "translationProgress").visible);
        const install = child(section, "translationInstall");
        compare(install.text, "Download and install");
        mouseClick(install);
        compare(requestSpy.count, 1);
        compare(requestSpy.signalArguments[0][0], "libndk");
    }

    function test_the_other_layer_can_be_picked() {
        const section = makeSection();
        const picker = child(section, "translationLayer");
        picker.currentIndex = 1;
        verify(child(section, "translationSource").text.includes("75 MB from github.com/a/houdini"));
        mouseClick(child(section, "translationInstall"));
        compare(requestSpy.signalArguments[0][0], "libhoudini");
    }

    function test_shows_the_steps() {
        const section = makeSection({
            "busy": true
        });
        const status = child(section, "translationStatus");
        const bar = child(section, "translationProgress");
        verify(bar.visible);
        verify(!child(section, "translationInstall").enabled);
        verify(!child(section, "translationLayer").enabled);
        compare(status.text, "Starting…");
        section.job = "stopping";
        compare(status.text, "Stopping Android…");
        section.job = "downloading";
        section.done = 5e+06;
        section.total = 1.78271e+07;
        compare(status.text, "Downloading: 5 of 18 MB");
        verify(!bar.indeterminate);
        fuzzyCompare(bar.value, 5e+06 / 1.78271e+07, 0.001);
        section.job = "unpacking";
        verify(bar.indeterminate);
        section.job = "installing";
        compare(status.text, "Waiting for your password, then installing…");
    }

    function test_an_installed_layer_can_be_removed_or_switched() {
        const section = makeSection({
            "installed": "libhoudini"
        });
        compare(child(section, "translationInstalled").text, "Installed: libhoudini");
        // The installed one is the one picked, so there is nothing to install.
        const picker = child(section, "translationLayer");
        compare(picker.currentIndex, 1);
        const install = child(section, "translationInstall");
        verify(!install.enabled);
        verify(!child(section, "translationSource").visible);
        const remove = child(section, "translationRemove");
        verify(remove.visible);
        mouseClick(remove);
        compare(requestSpy.count, 1);
        compare(requestSpy.signalArguments[0][0], "");
        picker.currentIndex = 0;
        verify(install.enabled);
        compare(install.text, "Switch to it");
        mouseClick(install);
        compare(requestSpy.signalArguments[1][0], "libndk");
    }

    function test_says_how_it_ended() {
        const section = makeSection({
            "installed": "libndk",
            "result": "changed"
        });
        const status = child(section, "translationStatus");
        verify(status.text.startsWith("Done. ARM apps run from Android's next start."), status.text);
        section.installed = "";
        verify(status.text.startsWith("Removed."), status.text);
        section.error = "the download failed: curl: (6) no host";
        compare(status.text, "Couldn't change it: the download failed: curl: (6) no host");
    }

    function test_where_it_cant_be_done() {
        const section = makeSection({
            "supported": false,
            "reason": "it needs an Android 13 image, and this one is Android 11"
        });
        compare(child(section, "translationStatus").text, "Not available on this system: it needs an Android 13 image, and this one is Android 11.");
        verify(!child(section, "translationInstall").visible);
        // A daemon without ARM translation, or before it has answered.
        verify(!makeSection({
            "available": false
        }).visible);
        verify(!makeSection({
            "loaded": false
        }).visible);
    }

    name: "TranslationSettings"
    when: windowShown
    // TestCase is invisible by default, and clicks only reach visible items.
    visible: true
    width: 700
    height: 500

    Component {
        id: sectionComponent

        TranslationSettings {
            width: 700
        }

    }

    SignalSpy {
        id: requestSpy

        signalName: "changeRequested"
    }

}
