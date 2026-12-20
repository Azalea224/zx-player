// qmllint disable import unresolved-type
// Qt's type files don't name XdgShell's base, QWaylandShellTemplate.
import QtQuick
import QtWayland.Compositor
import QtWayland.Compositor.XdgShell
import ZxPlayer.Core

// The window as Android's display (docs/frontend.md, F7): a Wayland
// compositor on a socket of this process, which Android's session is
// started on. Android's windows go to `windows`, one per open app.
WaylandCompositor {
    id: waylandCompositor

    // The window that shows Android's windows.
    required property Window outputWindow
    required property AndroidWindows windows
    // The stage beside the control rail, in pixels: Android's screen when
    // Android starts (F7, "Match the window"), and again after the window
    // was resized.
    required property size stageSize
    // Android's screen follows the window after a resize (followWindow).
    // Off unless asked for: waydroid-nvidia's hwcomposer keeps its size
    // without a property of its own, and taps then miss (integration doc
    // §7, 2026-12-03).
    property bool followsWindow: false
    // How many of the stage's pixels Android's screen gets
    // (AndroidDisplay.renderSize), and the most frames a second it is told
    // of, 0 for the monitor's rate. Both hold from Android's next start;
    // the size also from the next resize that is followed.
    property string renderMode: ""
    // The screen's shape: "16:9", or anything else for the stage's own.
    property string shape: ""
    property int fpsCap: 0
    // Text copied on the desktop can be pasted in Android, and the other
    // way (the setting `shareClipboard`).
    property bool sharesClipboard: true
    // Android's screen for the stage as it is.
    readonly property size screenTarget: AndroidDisplay.renderSize(stageSize, renderMode, shape)
    // Every window of Android's that is open, overlays too, which get no
    // tab (AndroidWindows) but the same screen.
    property var toplevels: []

    // Android's screen at the stage's size, once a resize of the window
    // has settled: a configure of another size re-plugs Android's display
    // (integration doc §6.16, Size). Only the window's own size starts it:
    // a banner that takes room from the stage for a moment doesn't.
    function followWindow() {
        if (!followsWindow || !AndroidDisplay.resizeScreen(screenTarget))
            return ;

        for (const toplevel of toplevels) (toplevel as XdgToplevel).sendMaximized(AndroidDisplay.screenSize)
        AndroidDisplay.flush();
    }

    socketName: AndroidDisplay.socketName
    onFpsCapChanged: AndroidDisplay.fpsCap = fpsCap
    onSharesClipboardChanged: AndroidDisplay.shareClipboard = sharesClipboard
    Component.onCompleted: {
        AndroidDisplay.fpsCap = fpsCap;
        AndroidDisplay.shareClipboard = sharesClipboard;
        AndroidDisplay.setUp(waylandCompositor, output);
    }

    Connections {
        function onWidthChanged() {
            resized.restart();
        }

        function onHeightChanged() {
            resized.restart();
        }

        target: waylandCompositor.outputWindow
    }

    Timer {
        id: resized

        interval: 400
        onTriggered: waylandCompositor.followWindow()
    }

    WaylandOutput {
        id: output

        window: waylandCompositor.outputWindow
        sizeFollowsWindow: false
    }

    XdgShell {
        // Android's screen takes the first configure's size: the stage's,
        // as Android's first window comes.
        onToplevelCreated: (toplevel, xdgSurface) => {
            if (!AndroidDisplay.screenFixed)
                AndroidDisplay.fixScreenSize(waylandCompositor.screenTarget);

            toplevel.sendMaximized(AndroidDisplay.screenSize);
            waylandCompositor.toplevels.push(toplevel);
            xdgSurface.surface.surfaceDestroyed.connect(() => {
                waylandCompositor.toplevels = waylandCompositor.toplevels.filter((other) => {
                    return other !== toplevel;
                });
            });
            waylandCompositor.windows.add(toplevel, xdgSurface);
        }
    }

}
