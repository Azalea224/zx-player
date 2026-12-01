import QtQuick
import QtQuick.Controls

// One control over Android's screen (docs/frontend.md, F8): a tap, repeat
// or swipe as a circle with its key, a swipe with a line to where it ends,
// a D-pad as a ring with its four keys. While editing: dragged to move,
// clicked to select, its keys clicked to change, and a D-pad's handle and a
// swipe's end dragged.
Item {
    id: marker

    required property int index
    required property string type
    required property real atX
    required property real atY
    required property real toX
    required property real toY
    required property real radius
    required property var keyNames
    required property int rate
    readonly property ControlsOverlay overlay: parent as ControlsOverlay
    readonly property real screenWidth: overlay ? overlay.width : 0
    readonly property real screenHeight: overlay ? overlay.height : 0
    readonly property bool selected: overlay !== null && overlay.selected === index
    readonly property bool isPad: type === "dpad"
    readonly property real padRadius: radius * screenHeight
    // Where the control was as a drag began, to move from.
    property point dragStart

    // How far a handler's point went since it was pressed, in the scene,
    // which the markers' own moves leave alone.
    function dragged(handler: DragHandler) : point {
        return Qt.point(handler.centroid.scenePosition.x - handler.centroid.scenePressPosition.x, handler.centroid.scenePosition.y - handler.centroid.scenePressPosition.y);
    }

    // The key label of `slot`: its name, "…" while waiting for a key, "?"
    // for none.
    function label(slot: int) : string {
        if (selected && overlay.listening === slot)
            return "…";

        const name = keyNames[slot] ?? "";
        return name !== "" ? name : "?";
    }

    objectName: "control-" + index
    width: isPad ? 2 * padRadius : 48
    height: width
    x: atX * screenWidth - width / 2
    y: atY * screenHeight - height / 2

    // A swipe's path, from the middle to where it ends.
    Rectangle {
        readonly property real dx: (marker.toX - marker.atX) * marker.screenWidth
        readonly property real dy: (marker.toY - marker.atY) * marker.screenHeight

        visible: marker.type === "swipe"
        x: marker.width / 2
        y: marker.height / 2 - height / 2
        width: Math.sqrt(dx * dx + dy * dy)
        height: 3
        transformOrigin: Item.Left
        rotation: Math.atan2(dy, dx) * 180 / Math.PI
        color: marker.palette.highlight
    }

    // The body: a circle, or the D-pad's ring.
    Rectangle {
        id: body

        anchors.fill: parent
        radius: width / 2
        color: Qt.rgba(0, 0, 0, marker.isPad ? 0.25 : 0.45)
        border.width: 2
        border.color: marker.selected ? marker.palette.highlight : Qt.rgba(1, 1, 1, 0.85)

        DragHandler {
            id: moveDrag

            target: null
            onActiveChanged: {
                if (active) {
                    marker.overlay.listen(marker.index, -1);
                    marker.dragStart = Qt.point(marker.atX, marker.atY);
                }
            }
            onCentroidChanged: {
                if (!active)
                    return ;

                const by = marker.dragged(moveDrag);
                marker.overlay.model.moveTo(marker.index, marker.dragStart.x + by.x / marker.screenWidth, marker.dragStart.y + by.y / marker.screenHeight);
            }
        }

        TapHandler {
            onTapped: marker.overlay.listen(marker.index, marker.isPad ? -1 : 0)
        }

    }

    // The key, in a tap's, repeat's or swipe's circle.
    Label {
        visible: !marker.isPad
        anchors.centerIn: parent
        width: parent.width - 6
        horizontalAlignment: Text.AlignHCenter
        text: marker.label(0)
        color: "white"
        font.bold: true
        elide: Text.ElideRight
    }

    // A repeat's mark.
    Label {
        visible: marker.type === "repeat"
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.bottom
        anchors.topMargin: 2
        text: qsTr("%1/s").arg(marker.rate)
        color: "white"
        font.pointSize: Application.font.pointSize * 0.8
        style: Text.Outline
        styleColor: Qt.rgba(0, 0, 0, 0.6)
    }

    // A D-pad's keys, up, left, down and right, each clicked to change it.
    Repeater {
        model: marker.isPad ? 4 : 0

        Rectangle {
            id: chip

            required property int index
            readonly property ControlMarker pad: parent as ControlMarker
            // Up, left, down, right: around the center.
            readonly property real angle: [-90, 180, 90, 0][index] * Math.PI / 180
            readonly property real reach: pad ? pad.padRadius * 0.6 : 0
            readonly property bool waiting: pad !== null && pad.selected && pad.overlay.listening === index

            objectName: "key-" + index
            x: (pad ? pad.width / 2 : 0) + Math.cos(angle) * reach - width / 2
            y: (pad ? pad.height / 2 : 0) + Math.sin(angle) * reach - height / 2
            width: Math.max(28, keyText.implicitWidth + 10)
            height: 28
            radius: 6
            color: waiting ? palette.highlight : Qt.rgba(0, 0, 0, 0.55)
            border.width: 1
            border.color: Qt.rgba(1, 1, 1, 0.6)

            Label {
                id: keyText

                anchors.centerIn: parent
                text: chip.pad ? chip.pad.label(chip.index) : ""
                color: "white"
                font.bold: true
            }

            // Its own tap, not the pad's beneath.
            TapHandler {
                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: chip.pad.overlay.listen(chip.pad.index, chip.index)
            }

        }

    }

    // A D-pad's handle, on its ring, dragged to change how far it reaches.
    Rectangle {
        objectName: "radiusHandle"
        visible: marker.isPad && marker.selected
        x: marker.width - width / 2
        y: marker.height / 2 - height / 2
        width: 16
        height: 16
        radius: 8
        color: marker.palette.highlight

        DragHandler {
            id: reachDrag

            property real startRadius

            target: null
            onActiveChanged: {
                if (active)
                    startRadius = marker.radius;

            }
            onCentroidChanged: {
                if (active)
                    marker.overlay.model.setRadius(marker.index, startRadius + marker.dragged(reachDrag).x / marker.screenHeight);

            }
        }

    }

    // A swipe's end, dragged to change where it goes.
    Rectangle {
        objectName: "swipeEnd"
        visible: marker.type === "swipe"
        x: marker.width / 2 + (marker.toX - marker.atX) * marker.screenWidth - width / 2
        y: marker.height / 2 + (marker.toY - marker.atY) * marker.screenHeight - height / 2
        width: 20
        height: 20
        radius: 10
        color: marker.palette.highlight
        border.width: 2
        border.color: Qt.rgba(1, 1, 1, 0.85)

        DragHandler {
            id: endDrag

            property point start

            target: null
            onActiveChanged: {
                if (active) {
                    start = Qt.point(marker.toX, marker.toY);
                    marker.overlay.listen(marker.index, -1);
                }
            }
            onCentroidChanged: {
                if (!active)
                    return ;

                const by = marker.dragged(endDrag);
                marker.overlay.model.moveEndTo(marker.index, start.x + by.x / marker.screenWidth, start.y + by.y / marker.screenHeight);
            }
        }

    }

}
