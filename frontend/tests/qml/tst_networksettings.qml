import "../../qml"
import QtQuick
import QtTest

TestCase {
    id: testCase

    // A machine that can block QUIC, with it not blocked (docs/api.md,
    // GetNetwork).
    function makeSection(props) {
        const section = createTemporaryObject(sectionComponent, testCase, Object.assign({
            "available": true,
            "loaded": true,
            "supported": true,
            "reason": "",
            "quicBlocked": false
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

    function test_shows_the_block() {
        const section = makeSection({
            "quicBlocked": true
        });
        verify(section.visible);
        const toggle = child(section, "tcpOnly");
        verify(toggle.checked);
        verify(toggle.enabled);
        verify(!child(section, "networkStatus").visible);
    }

    function test_the_switch_asks_then_waits() {
        const section = makeSection();
        const toggle = child(section, "tcpOnly");
        mouseClick(toggle);
        compare(requestSpy.count, 1);
        compare(requestSpy.signalArguments[0][0], true);
        // Nothing has changed yet, so it shows what is.
        verify(!toggle.checked);
        // While the password dialog is open: what was asked, and no more.
        section.busy = true;
        verify(toggle.checked);
        verify(!toggle.enabled);
        compare(child(section, "networkStatus").text, "Waiting for your password…");
        // Done: what is, again.
        section.quicBlocked = true;
        section.busy = false;
        verify(toggle.checked);
        verify(toggle.enabled);
        verify(!child(section, "networkStatus").visible);
    }

    function test_a_dismissed_dialog_shows_what_is() {
        const section = makeSection();
        const toggle = child(section, "tcpOnly");
        mouseClick(toggle);
        section.busy = true;
        // Cancelled: nothing was blocked.
        section.busy = false;
        verify(!toggle.checked);
        compare(requestSpy.count, 1);
    }

    function test_a_failure_says_why() {
        const section = makeSection({
            "error": "Error: Could not process rule"
        });
        compare(child(section, "networkStatus").text, "Couldn't change it: Error: Could not process rule");
    }

    function test_where_it_cant_be_done() {
        const section = makeSection({
            "supported": false,
            "reason": "it needs nftables (nft)"
        });
        verify(!child(section, "tcpOnly").enabled);
        compare(child(section, "networkStatus").text, "Not available on this system: it needs nftables (nft).");
        // A daemon without network options, or before it has answered.
        verify(!makeSection({
            "available": false
        }).visible);
        verify(!makeSection({
            "loaded": false
        }).visible);
    }

    name: "NetworkSettings"
    when: windowShown
    // TestCase is invisible by default, and clicks only reach visible items.
    visible: true
    width: 600
    height: 400

    Component {
        id: sectionComponent

        NetworkSettings {
            width: 600
        }

    }

    SignalSpy {
        id: requestSpy

        signalName: "quicBlockRequested"
    }

}
