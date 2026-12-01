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
    // Android starts (F7, "Match the window").
    required property size stageSize

    socketName: AndroidDisplay.socketName
    Component.onCompleted: AndroidDisplay.setUp(waylandCompositor, output)

    WaylandOutput {
        id: output

        window: waylandCompositor.outputWindow
        sizeFollowsWindow: false
    }

    XdgShell {
        // Android's screen takes the first configure's size for the boot:
        // the stage's, as Android's first window comes.
        onToplevelCreated: (toplevel, xdgSurface) => {
            if (!AndroidDisplay.screenFixed)
                AndroidDisplay.fixScreenSize(waylandCompositor.stageSize);

            toplevel.sendMaximized(AndroidDisplay.screenSize);
            waylandCompositor.windows.add(toplevel, xdgSurface);
        }
    }

}
