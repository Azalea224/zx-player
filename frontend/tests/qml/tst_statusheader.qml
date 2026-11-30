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
