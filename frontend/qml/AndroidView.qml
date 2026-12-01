import QtQuick
import QtWayland.Compositor
import ZxPlayer.Core

// An Android window in its tab (docs/frontend.md, F7), scaled to fit with
// its aspect ratio kept. The mouse is a finger, touch point 0. The wheel
// stays a wheel, so lists scroll, and Ctrl and the wheel pinch with two
// fingers. The keyboard goes to Android with the desktop's scan codes, which
// the surface item sends (compositor.md, F7a results).
Item {
    id: view

    // The window's xdg surface.
    required property var shellSurface
    // Showing: the keyboard then goes to Android.
    property bool current: visible
    readonly property var surface: shellSurface ? shellSurface.surface : null
    // The seat Android's input goes through.
    readonly property WaylandSeat seat: AndroidDisplay.seat
    // Android's screen, fixed for the boot.
    readonly property size screenSize: AndroidDisplay.screenSize
    // How much Android's screen is scaled to fit.
    readonly property real fit: Math.min(width / screenSize.width, height / screenSize.height)

    // A point in the view on Android's screen, kept on it.
    function toScreen(x: real, y: real) : point {
        const p = input.mapToItem(surfaceItem, x, y);
        return Qt.point(Math.max(0, Math.min(p.x, screenSize.width - 1)), Math.max(0, Math.min(p.y, screenSize.height - 1)));
    }

    // A touch point going "down", "move" or "up". Android takes them once
    // `frame()` ends the group.
    function touch(kind: string, id: int, p: point) {
        if (!seat)
            return ;

        if (kind === "down")
            seat.sendTouchPointPressed(surface, id, p);
        else if (kind === "move")
            seat.sendTouchPointMoved(surface, id, p);
        else
            seat.sendTouchPointReleased(surface, id, p);
    }

    function frame() {
        if (seat)
            seat.sendTouchFrameEvent(surface.client);

    }

    // Two fingers, touch points 1 and 2, `distance` apart around `center`.
    function fingers(kind: string, center: point, distance: real) {
        touch(kind, 1, Qt.point(Math.max(0, center.x - distance / 2), center.y));
        touch(kind, 2, Qt.point(Math.min(screenSize.width - 1, center.x + distance / 2), center.y));
        frame();
    }

    function pinch(center: point, zoomIn: bool) {
        if (pincher.running)
            return ;

        pincher.center = center;
        pincher.from = zoomIn ? 120 : 200;
        pincher.to = zoomIn ? 200 : 120;
        pincher.step = 0;
        fingers("down", center, pincher.from);
        pincher.start();
    }

    function takeKeyboard() {
        if (current && surface)
            surfaceItem.takeFocus();

    }

    onCurrentChanged: takeKeyboard()
    onSurfaceChanged: takeKeyboard()

    Rectangle {
        anchors.fill: parent
        color: "black"
    }

    WaylandQuickItem {
        id: surfaceItem

        objectName: "androidSurface"
        surface: view.surface
        // The touches come from the mouse area above.
        touchEventsEnabled: false
        focusOnClick: false
        transformOrigin: Item.TopLeft
        scale: view.fit
        x: Math.round((view.width - view.screenSize.width * view.fit) / 2)
        y: Math.round((view.height - view.screenSize.height * view.fit) / 2)
    }

    MouseArea {
        id: input

        anchors.fill: parent
        onPressed: (mouse) => {
            view.touch("down", 0, view.toScreen(mouse.x, mouse.y));
            view.frame();
            view.takeKeyboard();
        }
        onPositionChanged: (mouse) => {
            view.touch("move", 0, view.toScreen(mouse.x, mouse.y));
            view.frame();
        }
        onReleased: (mouse) => {
            view.touch("up", 0, view.toScreen(mouse.x, mouse.y));
            view.frame();
        }
        onCanceled: {
            if (view.seat)
                view.seat.sendTouchCancelEvent(view.surface.client);

        }
        // A plain wheel goes on to the surface item, which sends it as a
        // wheel.
        onWheel: (wheel) => {
            if (!(wheel.modifiers & Qt.ControlModifier)) {
                wheel.accepted = false;
                return ;
            }
            view.pinch(view.toScreen(wheel.x, wheel.y), wheel.angleDelta.y > 0);
        }
    }

    Timer {
        id: pincher

        property point center
        property real from
        property real to
        property int step
        readonly property int steps: 6

        interval: 16
        repeat: true
        onTriggered: {
            step += 1;
            view.fingers("move", center, from + (to - from) * step / steps);
            if (step === steps) {
                view.fingers("up", center, to);
                stop();
            }
        }
    }

}
