import "../../qml"
import QtQuick
import QtTest

TestCase {
    id: testCase

    function makeHeader(props) {
        const header = createTemporaryObject(headerComponent, testCase, props);
        verify(header);
        return header;
    }

    // docs/frontend.md, "States".
    function test_state_data() {
        return [{
            "tag": "no daemon",
            "props": {
                "available": false,
                "daemonState": "running",
                "ready": true
            },
            "headline": "zx-player service not available",
            "canStart": false,
            "canStop": false,
            "working": false
        }, {
            "tag": "unavailable",
            "props": {
                "daemonState": "unavailable"
            },
            "headline": "Waydroid is not installed",
            "canStart": false,
            "canStop": false,
            "working": false
        }, {
            "tag": "uninitialized",
            "props": {
                "daemonState": "uninitialized"
            },
            "headline": "Waydroid is not set up",
            "canStart": false,
            "canStop": false,
            "working": false
        }, {
            "tag": "stopped",
            "props": {
                "daemonState": "stopped"
            },
            "headline": "Android is off",
            "canStart": true,
            "canStop": false,
            "working": false
        }, {
            "tag": "starting",
            "props": {
                "daemonState": "starting"
            },
            "headline": "Starting Android…",
            "canStart": false,
            "canStop": false,
            "working": true
        }, {
            "tag": "booting",
            "props": {
                "daemonState": "running",
                "ready": false
            },
            "headline": "Android is booting…",
            "canStart": false,
            "canStop": true,
            "working": true
        }, {
            "tag": "running",
            "props": {
                "daemonState": "running",
                "ready": true
            },
            "headline": "Android is running",
            "canStart": false,
            "canStop": true,
            "working": false
        }, {
            "tag": "frozen, before Ready too: idle, never off",
            "props": {
                "daemonState": "frozen",
                "ready": false
            },
            "headline": "Android is idle",
            "canStart": false,
            "canStop": true,
            "working": false
        }, {
            "tag": "stopping",
            "props": {
                "daemonState": "stopping"
            },
            "headline": "Stopping Android…",
            "canStart": false,
            "canStop": false,
            "working": true
        }, {
            "tag": "a call running",
            "props": {
                "daemonState": "running",
                "ready": true,
                "busy": true
            },
            "headline": "Android is running",
            "canStart": false,
            "canStop": true,
            "working": true
        }];
    }

    function test_state(data) {
        const header = makeHeader(data.props);
        compare(header.headline, data.headline);
        compare(header.canStart, data.canStart);
        compare(header.canStop, data.canStop);
        compare(header.working, data.working);
    }

    // The badge's word for each state; the sentence is its tooltip.
    function test_status_data() {
        return [{
            "tag": "no daemon",
            "props": {
                "available": false
            },
            "status": "Service not available"
        }, {
            "tag": "stopped",
            "props": {
                "daemonState": "stopped"
            },
            "status": "Off"
        }, {
            "tag": "booting",
            "props": {
                "daemonState": "running",
                "ready": false
            },
            "status": "Booting"
        }, {
            "tag": "running",
            "props": {
                "daemonState": "running",
                "ready": true
            },
            "status": "Running"
        }, {
            "tag": "frozen",
            "props": {
                "daemonState": "frozen",
                "ready": true
            },
            "status": "Idle"
        }];
    }

    function test_status(data) {
        const header = makeHeader(data.props);
        compare(header.status, data.status);
        const badge = findChild(header, "status");
        verify(badge);
        compare(badge.text, data.status);
        compare(badge.Accessible.name, header.headline);
    }

    // docs/frontend.md, "Other notices".
    function test_gpu_warning_data() {
        return [{
            "tag": "software",
            "props": {
                "daemonState": "running",
                "ready": true,
                "gpu": "software"
            },
            "text": "Software rendering"
        }, {
            "tag": "mixed",
            "props": {
                "daemonState": "frozen",
                "ready": true,
                "gpu": "mixed"
            },
            "text": "Vulkan on the CPU"
        }, {
            "tag": "hardware",
            "props": {
                "daemonState": "running",
                "ready": true,
                "gpu": "hardware"
            },
            "text": ""
        }, {
            "tag": "unknown",
            "props": {
                "daemonState": "running",
                "ready": true,
                "gpu": "unknown"
            },
            "text": ""
        }, {
            "tag": "not known yet",
            "props": {
                "daemonState": "running",
                "ready": false,
                "gpu": ""
            },
            "text": ""
        }, {
            "tag": "no daemon",
            "props": {
                "available": false,
                "daemonState": "running",
                "ready": true,
                "gpu": "software"
            },
            "text": ""
        }];
    }

    function test_gpu_warning(data) {
        const header = makeHeader(data.props);
        const warning = findChild(header, "gpuWarning");
        verify(warning);
        compare(header.gpuWarning, data.text);
        compare(warning.visible, data.text !== "");
        if (data.text !== "")
            verify(header.gpuDetail !== "");

    }

    // Another Qt than the one built with (src/viewporter.h).
    function test_qt_warning() {
        const header = makeHeader({
            "daemonState": "running",
            "ready": true
        });
        const warning = findChild(header, "qtWarning");
        verify(warning);
        verify(!warning.visible);
        compare(header.qtDetail, "");
        header.qtBuiltWith = "6.10.1";
        header.qtRunning = "6.10.2";
        header.qtMismatch = true;
        verify(warning.visible);
        compare(warning.text, "Qt version mismatch");
        compare(header.qtDetail, "zx-player was built with Qt 6.10.1 but runs with Qt 6.10.2. Rebuild it, or opening a second app can end Android's display.");
        compare(warning.Accessible.description, header.qtDetail);
        // Whatever Android does, and without the daemon.
        header.available = false;
        verify(warning.visible);
        header.qtMismatch = false;
        verify(!warning.visible);
    }

    function test_button_asks_for_start_or_stop() {
        const header = makeHeader({
            "daemonState": "stopped"
        });
        startSpy.target = header;
        stopSpy.target = header;
        startSpy.clear();
        stopSpy.clear();
        const button = findChild(header, "action");
        verify(button);
        compare(button.text, "Start Android");
        mouseClick(button);
        compare(startSpy.count, 1);
        compare(stopSpy.count, 0);
        header.daemonState = "frozen";
        compare(button.text, "Stop Android");
        mouseClick(button);
        compare(stopSpy.count, 1);
        // No second request while one is running.
        header.busy = true;
        verify(!button.enabled);
    }

    name: "StatusHeader"
    when: windowShown
    // TestCase is invisible by default, and clicks only reach visible items.
    visible: true
    width: 640
    height: 100

    Component {
        id: headerComponent

        StatusHeader {
            width: 640
            available: true
            daemonState: "stopped"
            ready: false
            busy: false
            gpu: ""
        }

    }

    SignalSpy {
        id: startSpy

        signalName: "startRequested"
    }

    SignalSpy {
        id: stopSpy

        signalName: "stopRequested"
    }

}
