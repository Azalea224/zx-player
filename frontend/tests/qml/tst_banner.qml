import "../../qml"
import QtQuick
import QtTest

TestCase {
    id: testCase

    function test_shows_text_until_dismissed() {
        const banner = createTemporaryObject(bannerComponent, testCase);
        verify(!banner.shown);
        banner.text = "Waydroid session unit failed";
        verify(banner.shown);
        banner.dismissed = true;
        verify(!banner.shown);
        // A new text shows again.
        banner.text = "no Wayland socket";
        verify(banner.shown);
    }

    function test_closes_itself_after_its_timeout() {
        const banner = createTemporaryObject(bannerComponent, testCase, {
            "timeout": 50
        });
        banner.show("Couldn't start Android");
        verify(banner.shown);
        tryCompare(banner, "shown", false, 2000);
        // The same message again shows again.
        banner.show("Couldn't start Android");
        verify(banner.shown);
    }

    function test_an_action_is_a_button() {
        const banner = createTemporaryObject(bannerComponent, testCase);
        banner.show("Android is running outside this window");
        const button = findChild(banner, "bannerAction");
        verify(button);
        verify(!button.visible);
        banner.action = "Restart it here";
        verify(button.visible);
        actionSpy.target = banner;
        mouseClick(button);
        compare(actionSpy.count, 1);
    }

    function test_without_timeout_it_stays() {
        const banner = createTemporaryObject(bannerComponent, testCase);
        banner.show("stays");
        wait(100);
        verify(banner.shown);
    }

    name: "Banner"
    when: windowShown
    // Visible, for the action button's clicks.
    visible: true
    width: 640
    height: 100

    SignalSpy {
        id: actionSpy

        signalName: "actionRequested"
    }

    Component {
        id: bannerComponent

        Banner {
            width: 640
        }

    }

}
