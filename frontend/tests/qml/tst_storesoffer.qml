import "../../qml"
import QtQuick
import QtTest

TestCase {
    id: testCase

    function store(id, name, props) {
        return Object.assign({
            "id": id,
            "name": name,
            "summary": "Apps from " + name,
            "reason": "",
            "job": ""
        }, props ?? {
        });
    }

    function makeOffer(props) {
        const offer = createTemporaryObject(offerComponent, testCase, Object.assign({
            "androidReady": true,
            "stores": [store("fdroid", "F-Droid"), store("aurora", "Aurora Store")]
        }, props ?? {
        }));
        verify(offer);
        for (const spy of [installSpy, detailsSpy, hideSpy]) {
            spy.target = offer;
            spy.clear();
        }
        return offer;
    }

    function child(item, name: string) {
        const found = findChild(item, name);
        verify(found, name);
        return found;
    }

    function test_one_button_a_store() {
        const offer = makeOffer();
        compare(child(offer, "offer-fdroid").text, "F-Droid");
        compare(child(offer, "offer-aurora").text, "Aurora Store");
        mouseClick(child(offer, "offer-fdroid"));
        compare(installSpy.count, 1);
        compare(installSpy.signalArguments[0][0], "fdroid");
        compare(installSpy.signalArguments[0][1], "F-Droid");
    }

    function test_a_store_being_installed_says_so() {
        const offer = makeOffer({
            "pending": ["aurora"]
        });
        const button = child(offer, "offer-aurora");
        compare(button.text, "Installing Aurora Store…");
        verify(!button.enabled);
        verify(child(offer, "offer-fdroid").enabled);
    }

    function test_android_must_be_up() {
        const offer = makeOffer({
            "androidReady": false
        });
        verify(!child(offer, "offer-fdroid").enabled);
        verify(child(offer, "offerNote").text.endsWith("Start Android to add a store."));
        offer.androidReady = true;
        verify(child(offer, "offer-fdroid").enabled);
    }

    function test_a_store_that_cant_be_installed_here_has_no_button() {
        const offer = makeOffer({
            "stores": [store("fdroid", "F-Droid", {
                "reason": "it needs curl"
            })]
        });
        verify(!child(offer, "offer-fdroid").visible);
    }

    function test_the_rest_is_in_settings_and_it_can_be_hidden() {
        const offer = makeOffer();
        mouseClick(child(offer, "offerDetails"));
        compare(detailsSpy.count, 1);
        mouseClick(child(offer, "offerHide"));
        compare(hideSpy.count, 1);
        compare(installSpy.count, 0);
    }

    name: "StoresOffer"
    when: windowShown
    // TestCase is invisible by default, and clicks only reach visible items.
    visible: true
    width: 900
    height: 300

    Component {
        id: offerComponent

        StoresOffer {
            width: 900
        }

    }

    SignalSpy {
        id: installSpy

        signalName: "installRequested"
    }

    SignalSpy {
        id: detailsSpy

        signalName: "detailsRequested"
    }

    SignalSpy {
        id: hideSpy

        signalName: "hideRequested"
    }

}
