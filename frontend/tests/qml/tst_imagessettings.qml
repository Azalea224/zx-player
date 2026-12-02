import "../../qml"
import QtQuick
import QtTest

TestCase {
    id: testCase

    // What the development machine has installed and is offered
    // (docs/api.md, GetImages and CheckImages).
    function installed() {
        return {
            "supported": true,
            "loaded": true,
            "initialized": true,
            "official": true,
            "systemType": "GAPPS",
            "systemChannel": "https://ota.waydro.id/system",
            "vendorChannel": "https://ota.waydro.id/vendor",
            "defaultSystemChannel": "https://ota.waydro.id/system",
            "defaultVendorChannel": "https://ota.waydro.id/vendor",
            "systemBuilt": new Date(Date.UTC(2026, 8, 27, 12)),
            "gpu": "software",
            "checked": true,
            "offered": [{
                "type": "VANILLA",
                "version": "20.0",
                "android": "13",
                "size": 8.47e+08
            }, {
                "type": "GAPPS",
                "version": "20.0",
                "android": "13",
                "size": 1.191e+09
            }],
            "installedVersion": "20.0",
            "installedAndroid": "13"
        };
    }

    function makePage(props) {
        const page = createTemporaryObject(pageComponent, testCase, Object.assign(installed(), props ?? {
        }));
        verify(page);
        changeSpy.target = page;
        changeSpy.clear();
        cancelSpy.target = page;
        cancelSpy.clear();
        return page;
    }

    function child(page, name: string) {
        const item = findChild(page, name);
        verify(item, name);
        return item;
    }

    function test_shows_the_installed_android() {
        const page = makePage();
        compare(child(page, "version").text, "Android 13");
        compare(child(page, "build").text, "LineageOS 20.0, built 27 Sep 2026");
        compare(child(page, "updateStatus").text, "Up to date");
        compare(child(page, "server").text, "Waydroid's own");
        verify(child(page, "type-GAPPS").checked);
        verify(!child(page, "type-VANILLA").checked);
        // The server offers no FOSS build.
        verify(!child(page, "type-FOSS").visible);
        verify(!child(page, "applyBar").visible);
        verify(!child(page, "unsupported").visible);
    }

    function test_switching_google_apps_asks_first() {
        const page = makePage();
        mouseClick(child(page, "type-VANILLA"));
        verify(page.typeChanges);
        const bar = child(page, "applyBar");
        verify(bar.visible);
        const summary = child(page, "summary").text;
        verify(summary.indexOf("Downloads 847 MB") === 0, summary);
        verify(summary.indexOf("Your apps and data stay.") >= 0, summary);
        verify(summary.indexOf("Apps that need Google services stop working.") >= 0, summary);
        compare(child(page, "apply").text, "Switch");
        // Picking the installed type again is nothing to apply.
        mouseClick(child(page, "type-GAPPS"));
        verify(!bar.visible);
        mouseClick(child(page, "type-VANILLA"));
        mouseClick(child(page, "apply"));
        compare(changeSpy.count, 1);
        compare(JSON.stringify(changeSpy.signalArguments[0][0]), JSON.stringify({
            "system_type": "VANILLA"
        }));
        // Applied: the picks go, and the bar with them.
        verify(!page.pending);
    }

    function test_cancel_keeps_what_is_installed() {
        const page = makePage();
        mouseClick(child(page, "type-VANILLA"));
        mouseClick(child(page, "discard"));
        verify(!page.pending);
        verify(child(page, "type-GAPPS").checked);
        compare(changeSpy.count, 0);
    }

    function test_an_update_is_picked_then_applied() {
        const page = makePage({
            "updateAvailable": true
        });
        compare(child(page, "updateStatus").text, "Update available");
        const update = child(page, "update");
        verify(update.visible);
        mouseClick(update);
        compare(child(page, "apply").text, "Update");
        mouseClick(child(page, "apply"));
        compare(JSON.stringify(changeSpy.signalArguments[0][0]), JSON.stringify({
            "update": true
        }));
    }

    function test_another_server() {
        const page = makePage();
        mouseClick(child(page, "changeServer"));
        const system = child(page, "systemChannel");
        verify(system.visible);
        compare(system.text, "https://ota.waydro.id/system");
        system.forceActiveFocus();
        system.selectAll();
        keyClick(Qt.Key_Delete);
        for (const c of "https://example.org/system") keyClick(c)
        compare(page.pickedSystemChannel, "https://example.org/system");
        const summary = child(page, "summary").text;
        verify(summary.indexOf("asks for your password") >= 0, summary);
        compare(child(page, "apply").text, "Apply");
        mouseClick(child(page, "apply"));
        compare(changeSpy.signalArguments[0][0].system_channel, "https://example.org/system");
        verify(changeSpy.signalArguments[0][0].vendor_channel === undefined);
    }

    function test_without_waydroid_nvidia_a_note() {
        const page = makePage();
        verify(!child(page, "driver-venus").visible);
        verify(!child(page, "nativeGl").visible);
        verify(child(page, "nvidiaNote").visible);
        verify(child(page, "aboutNvidia").visible);
        compare(child(page, "rendering").text, "Android draws on the CPU here, because Waydroid has no driver for this GPU.");
    }

    function test_waydroid_nvidias_modes() {
        const page = makePage({
            "nvidiaSetup": true
        });
        verify(child(page, "driver-official").checked);
        verify(!child(page, "nvidiaNote").visible);
        verify(!child(page, "nativeGl").visible);
        mouseClick(child(page, "driver-nvidia-prolapse"));
        verify(child(page, "nativeGl").visible);
        const summary = child(page, "summary").text;
        verify(summary.indexOf("Stops Android") === 0, summary);
        verify(summary.indexOf("asks for your password") >= 0, summary);
        mouseClick(child(page, "nativeGl"));
        mouseClick(child(page, "apply"));
        compare(JSON.stringify(changeSpy.signalArguments[0][0]), JSON.stringify({
            "nvidia_mode": "nvidia-prolapse",
            "nvidia_native_gl": true
        }));
    }

    function test_a_change_underway() {
        const page = makePage({
            "job": "downloading",
            "jobMessage": "Downloading the system image",
            "jobDone": 4.125e+08,
            "jobTotal": 8.47e+08
        });
        verify(child(page, "applyBar").visible);
        verify(!child(page, "summary").visible);
        compare(child(page, "jobMessage").text, "Downloading the system image");
        const progress = child(page, "progress");
        verify(!progress.indeterminate);
        fuzzyCompare(progress.value, 0.487, 0.001);
        compare(child(page, "amount").text, "413 of 847 MB");
        // Nothing else can change meanwhile.
        verify(!page.canChange);
        const cancel = child(page, "cancelJob");
        verify(cancel.enabled);
        mouseClick(cancel);
        compare(cancelSpy.count, 1);
        // waydroid-nvidia's setup runs as root, and can't be stopped.
        page.job = "driver";
        verify(!cancel.enabled);
    }

    function test_how_a_change_ended() {
        const page = makePage({
            "result": "failed",
            "resultMessage": "Downloaded system image hash doesn't match"
        });
        compare(child(page, "result").text, "Couldn't change Android's images: Downloaded system image hash doesn't match");
        page.result = "cancelled";
        page.resultMessage = "Cancelled";
        compare(child(page, "result").text, "Cancelled. Android's images stay as they were.");
        page.result = "changed";
        compare(child(page, "result").text, "Android's images changed. Start Android to use them.");
    }

    function test_what_cant_be_changed() {
        const old = makePage({
            "supported": false,
            "loaded": false
        });
        verify(child(old, "unsupported").visible);
        verify(!child(old, "version").visible);
        const pre = makePage({
            "preinstalled": true
        });
        verify(child(pre, "preinstalled").visible);
        verify(!pre.canChange);
    }

    name: "ImagesSettings"
    when: windowShown
    // TestCase is invisible by default, and clicks only reach visible items.
    visible: true
    width: 800
    height: 900

    Component {
        id: pageComponent

        ImagesSettings {
            width: 800
            height: 900
        }

    }

    SignalSpy {
        id: changeSpy

        signalName: "changeRequested"
    }

    SignalSpy {
        id: cancelSpy

        target: null
        signalName: "cancelRequested"
    }

}
