import "../../qml"
import QtQuick
import QtTest

TestCase {
    id: testCase

    function test_action_button_only_with_an_action() {
        const notice = createTemporaryObject(noticeComponent, testCase, {
            "title": "Android is off"
        });
        const button = findChild(notice, "action");
        verify(button);
        verify(!button.visible);
        notice.title = "Couldn't list your apps";
        notice.action = "Try again";
        verify(button.visible);
        compare(button.text, "Try again");
    }

    function test_action_button_asks_for_the_action() {
        const notice = createTemporaryObject(noticeComponent, testCase, {
            "title": "Couldn't list your apps",
            "action": "Try again"
        });
        actionSpy.target = notice;
        actionSpy.clear();
        const button = findChild(notice, "action");
        verify(button);
        mouseClick(button);
        compare(actionSpy.count, 1);
    }

    name: "Notice"
    when: windowShown
    // TestCase is invisible by default, and clicks only reach visible items.
    visible: true
    width: 640
    height: 400

    Component {
        id: noticeComponent

        Notice {
            width: 640
            height: 400
        }

    }

    SignalSpy {
        id: actionSpy

        signalName: "actionRequested"
    }

}
