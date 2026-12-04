import "../../qml"
import QtQuick
import QtTest

TestCase {
    id: testCase

    // One of ListStores' entries (docs/api.md), as StoresModel gives it.
    function store(id, name, props) {
        return Object.assign({
            "id": id,
            "name": name,
            "package": "org.example." + id,
            "summary": "Apps from " + name,
            "source": id + ".example.org",
            "installed": false,
            "reason": "",
            "job": ""
        }, props ?? {
        });
    }

    // Android up, and two stores, neither installed.
    function makeSection(props) {
        const section = createTemporaryObject(sectionComponent, testCase, Object.assign({
            "available": true,
            "loaded": true,
            "androidReady": true,
            "stores": [store("fdroid", "F-Droid"), store("aurora", "Aurora Store")]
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

    function part(section, id: string, name: string) {
        return child(child(section, "store-" + id), name);
    }

    function test_each_store_says_what_it_is_and_where_from() {
        const section = makeSection();
        verify(section.visible);
        compare(part(section, "fdroid", "name").text, "F-Droid");
        compare(part(section, "fdroid", "about").text, "Apps from F-Droid. From fdroid.example.org.");
        compare(part(section, "aurora", "about").text, "Apps from Aurora Store. From aurora.example.org.");
        verify(part(section, "fdroid", "install").visible);
        verify(part(section, "fdroid", "install").enabled);
        verify(!part(section, "fdroid", "installed").visible);
        verify(!child(section, "storesStatus").visible);
    }

    function test_install_asks_for_that_store() {
        const section = makeSection();
        mouseClick(part(section, "aurora", "install"));
        compare(requestSpy.count, 1);
        compare(requestSpy.signalArguments[0][0], "aurora");
        compare(requestSpy.signalArguments[0][1], "Aurora Store");
    }

    function test_a_store_being_installed_waits() {
        // Queued in this window.
        const section = makeSection({
            "pending": ["fdroid"]
        });
        const button = part(section, "fdroid", "install");
        verify(!button.enabled);
        compare(button.text, "Installing…");
        verify(part(section, "aurora", "install").enabled);
        // Or underway in the daemon, asked for elsewhere.
        const other = makeSection({
            "stores": [store("fdroid", "F-Droid", {
                "job": "downloading"
            })]
        });
        verify(!part(other, "fdroid", "install").enabled);
        compare(part(other, "fdroid", "install").text, "Installing…");
    }

    function test_an_installed_store_says_so() {
        const section = makeSection({
            "stores": [store("fdroid", "F-Droid", {
                "installed": true
            }), store("aurora", "Aurora Store")]
        });
        verify(!part(section, "fdroid", "install").visible);
        verify(part(section, "fdroid", "installed").visible);
        verify(part(section, "aurora", "install").visible);
    }

    function test_android_must_be_up() {
        const section = makeSection({
            "androidReady": false
        });
        verify(!part(section, "fdroid", "install").enabled);
        compare(child(section, "storesStatus").text, "Start Android to install one.");
        verify(child(section, "storesStatus").visible);
        // Nothing left to install: nothing to start Android for.
        const all = makeSection({
            "androidReady": false,
            "stores": [store("fdroid", "F-Droid", {
                "installed": true
            })]
        });
        verify(!child(all, "storesStatus").visible);
    }

    function test_where_it_cant_be_done() {
        const section = makeSection({
            "stores": [store("fdroid", "F-Droid", {
                "reason": "it needs curl"
            })]
        });
        verify(!part(section, "fdroid", "install").enabled);
        compare(part(section, "fdroid", "about").text, "Not available on this system: it needs curl.");
        // A daemon without stores, before it has answered, or with none.
        verify(!makeSection({
            "available": false
        }).visible);
        verify(!makeSection({
            "loaded": false
        }).visible);
        verify(!makeSection({
            "stores": []
        }).visible);
    }

    name: "StoresSettings"
    when: windowShown
    // TestCase is invisible by default, and clicks only reach visible items.
    visible: true
    width: 600
    height: 400

    Component {
        id: sectionComponent

        StoresSettings {
            width: 600
        }

    }

    SignalSpy {
        id: requestSpy

        signalName: "installRequested"
    }

}
