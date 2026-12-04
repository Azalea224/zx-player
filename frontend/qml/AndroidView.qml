import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtWayland.Compositor
import ZxPlayer.Core
import ZxPlayer.Style

// An Android window in its tab (docs/frontend.md, F7): Android's screen,
// scaled to fit with its aspect ratio kept, and the control rail beside it.
// The mouse is a finger, touch point 0. The wheel stays a wheel, so lists
// scroll, and Ctrl and the wheel pinch with two fingers. The keyboard goes
// to Android with the desktop's scan codes, which the surface item sends
// (compositor.md, F7a results); an outline shows while it does. Keys the
// app's controls use become touches instead, and the rail's Controls
// button edits them (F8).
Item {
    id: view

    // The window's xdg surface, its title, the app's label, and the app.
    required property var shellSurface
    required property string title
    required property string packageName
    // The app's controls are being edited: Android gets no input meanwhile.
    property bool editing: false
    // The rail shows how many frames a second the app draws.
    property bool showFps: false
    // Showing: the keyboard then goes to Android.
    property bool current: visible
    readonly property var surface: shellSurface ? shellSurface.surface : null
    // The seat Android's input goes through.
    readonly property WaylandSeat seat: AndroidDisplay.seat
    // Android's screen: the stage's size as Android started, or after a resize.
    readonly property size screenSize: AndroidDisplay.screenSize
    // The stage left of the rail, and how much the screen is scaled to fit.
    readonly property real stageWidth: width - AndroidDisplay.railWidth
    readonly property real fit: Math.min(stageWidth / screenSize.width, height / screenSize.height)
    readonly property bool fullScreen: Window.window !== null && Window.window.visibility === Window.FullScreen

    // A point in the view on Android's screen, kept on it.
    function toScreen(x: real, y: real) : point {
        const p = input.mapToItem(surfaceItem, x, y);
        return Qt.point(Math.max(0, Math.min(p.x, screenSize.width - 1)), Math.max(0, Math.min(p.y, screenSize.height - 1)));
    }

    // A touch point going "down", "move" or "up". `frame()` ends the group
    // and sends it to Android.
    function touch(kind: string, id: int, p: point) {
        if (!seat || !surface)
            return ;

        if (kind === "down")
            seat.sendTouchPointPressed(surface, id, p);
        else if (kind === "move")
            seat.sendTouchPointMoved(surface, id, p);
        else
            seat.sendTouchPointReleased(surface, id, p);
    }

    function frame() {
        if (!seat || !surface)
            return ;

        seat.sendTouchFrameEvent(surface.client);
        AndroidDisplay.flush();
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

    // One of Android's keys, by its Linux key code.
    function key(code: int) {
        takeKeyboard();
        AndroidDisplay.pressKey(code, surface);
    }

    function screenshot() {
        surfaceItem.grabToImage((result) => {
            AndroidDisplay.saveScreenshot(result, view.title);
        });
    }

    function toggleFullScreen() {
        const window = Window.window;
        if (!window)
            return ;

        if (fullScreen)
            window.showNormal();
        else
            window.showFullScreen();
    }

    // As this view comes to the front, the keyboard enters Android's
    // window, and again a moment later, once Android can focus it.
    onCurrentChanged: {
        takeKeyboard();
        refocus.restart();
        if (!current) {
            mapper.releaseAll();
            editing = false;
        }
    }
    onEditingChanged: mapper.releaseAll()
    onSurfaceChanged: {
        takeKeyboard();
        refocus.restart();
    }

    // Compositors give a window the keyboard once it shows: Android focuses
    // its window then.
    Connections {
        function onHasContentChanged() {
            if (view.surface.hasContent)
                refocus.restart();

        }

        target: view.surface
    }

    // The app's controls (F8), and the touches they make from keys.
    ControlsModel {
        id: profile

        packageName: view.packageName
        // Once Android's screen has its size: until then it is a default's.
        aspect: AndroidDisplay.screenFixed ? view.screenSize.width / view.screenSize.height : 0
    }

    TouchMapper {
        id: mapper

        controls: profile
        screenSize: view.screenSize
        onTouch: (finger, phase, point) => {
            view.touch(["down", "move", "up"][phase], finger, point);
        }
        onFrame: view.frame()
    }

    FrameCounter {
        id: frames

        surface: view.surface
        // Whether or not the window has the keyboard: a game is watched too.
        running: view.showFps && view.visible
    }

    Timer {
        id: refocus

        interval: 300
        onTriggered: {
            if (view.current && view.surface)
                AndroidDisplay.focus(view.surface);

        }
    }

    // The stage: behind the screen, where its aspect ratio leaves room.
    Rectangle {
        width: view.stageWidth
        height: view.height
        color: Theme.page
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
        x: Math.round((view.stageWidth - view.screenSize.width * view.fit) / 2)
        y: Math.round((view.height - view.screenSize.height * view.fit) / 2)
        onActiveFocusChanged: {
            if (!activeFocus)
                mapper.releaseAll();

        }
        // Keys the controls use become touches, not keys; while editing,
        // every key is the editor's. The rest goes on to Android.
        Keys.onPressed: (event) => {
            if (view.editing) {
                if (!event.isAutoRepeat && !controlsOverlay.keyPressed(event.key) && event.key === Qt.Key_Escape)
                    view.editing = false;

                event.accepted = true;
                return ;
            }
            if (event.isAutoRepeat ? profile.hasKey(event.key) : mapper.press(event.key))
                event.accepted = true;

        }
        Keys.onReleased: (event) => {
            if (view.editing || (event.isAutoRepeat ? profile.hasKey(event.key) : mapper.release(event.key)))
                event.accepted = true;

        }
    }

    // The keyboard goes to Android.
    Rectangle {
        objectName: "keyboardOutline"
        x: surfaceItem.x
        y: surfaceItem.y
        width: Math.round(view.screenSize.width * view.fit)
        height: Math.round(view.screenSize.height * view.fit)
        visible: surfaceItem.activeFocus && view.current
        color: "transparent"
        border.width: 1
        border.color: Theme.accent
    }

    MouseArea {
        id: input

        // Or else the mouse goes to Android as a mouse, through the surface
        // item.
        enabled: profile.mouseAsFinger && !view.editing
        // The mouse moving with no button down stays here. Under this area
        // the surface item would send it on as a mouse's, a second input
        // device beside the touch screen, and Android (13) gives a window
        // one device at a time: a mouse's hover cancels every finger that
        // is down, a D-pad's among them.
        hoverEnabled: true
        width: view.stageWidth
        height: view.height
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
            if (!view.seat || !view.surface)
                return ;

            view.seat.sendTouchCancelEvent(view.surface.client);
            AndroidDisplay.flush();
        }
        // A plain wheel goes on to the surface item, which sends it as a
        // wheel.
        onWheel: (wheel) => {
            if (!(wheel.modifiers & Qt.ControlModifier)) {
                // Android takes a wheel from the pointer, which has to be
                // in its window first.
                AndroidDisplay.pointAt(surfaceItem, input.mapToItem(surfaceItem, wheel.x, wheel.y));
                wheel.accepted = false;
                return ;
            }
            view.pinch(view.toScreen(wheel.x, wheel.y), wheel.angleDelta.y > 0);
        }
    }

    ControlsOverlay {
        id: controlsOverlay

        objectName: "controlsOverlay"
        x: surfaceItem.x
        y: surfaceItem.y
        width: Math.round(view.screenSize.width * view.fit)
        height: Math.round(view.screenSize.height * view.fit)
        model: profile
        editing: view.editing
        visible: view.editing || (profile.shownWhilePlaying && profile.count > 0)
    }

    ControlsToolbar {
        objectName: "controlsToolbar"
        x: Math.max(8, Math.round((view.stageWidth - width) / 2))
        y: 12
        width: Math.min(implicitWidth, view.stageWidth - 16)
        visible: view.editing
        overlay: controlsOverlay
        onDone: view.editing = false
    }

    // The control rail: Android's keys, then the window's own controls.
    Rectangle {
        objectName: "rail"
        anchors.right: parent.right
        width: AndroidDisplay.railWidth
        height: view.height
        color: Theme.window

        ColumnLayout {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: parent.top
            anchors.topMargin: 8
            spacing: 4

            RailButton {
                objectName: "back"
                text: qsTr("Back")
                icon.name: "go-previous-symbolic"
                onClicked: view.key(158)
            }

            RailButton {
                objectName: "androidHome"
                text: qsTr("Android home")
                icon.name: "go-home-symbolic"
                onClicked: view.key(172)
            }

            RailSeparator {
            }

            RailButton {
                text: qsTr("Volume down")
                icon.name: "audio-volume-low-symbolic"
                onClicked: view.key(114)
            }

            RailButton {
                text: qsTr("Volume up")
                icon.name: "audio-volume-high-symbolic"
                onClicked: view.key(115)
            }

            RailSeparator {
            }

            RailButton {
                objectName: "editControls"
                text: view.editing ? qsTr("Done editing controls") : qsTr("Controls")
                icon.name: "input-gaming-symbolic"
                checked: view.editing
                onClicked: view.editing = !view.editing
            }

            RailSeparator {
            }

            RailButton {
                objectName: "screenshot"
                text: qsTr("Screenshot")
                icon.name: "camera-photo-symbolic"
                onClicked: view.screenshot()
            }

            RailButton {
                objectName: "fullScreen"
                text: view.fullScreen ? qsTr("Leave fullscreen") : qsTr("Fullscreen")
                icon.name: view.fullScreen ? "view-restore-symbolic" : "view-fullscreen-symbolic"
                onClicked: view.toggleFullScreen()
            }

        }

        // What the app draws, not what the desktop shows: the number in
        // a cell of its own at the rail's foot, with its unit beneath.
        Rectangle {
            objectName: "fpsCell"
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 8
            visible: view.showFps
            width: parent.width - 8
            height: fpsColumn.implicitHeight + 10
            radius: Theme.radiusControl
            color: Theme.control
            border.width: 1
            border.color: Theme.outline
            Accessible.role: Accessible.StaticText
            Accessible.name: qsTr("%1 frames a second").arg(frames.fps)
            ToolTip.text: qsTr("Frames a second from this app")
            ToolTip.visible: fpsHover.hovered
            ToolTip.delay: 500

            Column {
                id: fpsColumn

                anchors.centerIn: parent
                spacing: -2

                Label {
                    objectName: "fps"
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: frames.fps
                    color: Theme.accent
                    font.pixelSize: Theme.textTitle
                    font.weight: Font.DemiBold
                    font.features: {
                        "tnum": 1
                    }
                }

                Label {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: qsTr("fps")
                    color: Theme.subtext
                    font.pixelSize: Theme.textSmall - 1
                }

            }

            HoverHandler {
                id: fpsHover
            }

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
