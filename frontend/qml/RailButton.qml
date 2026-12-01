import QtQuick
import QtQuick.Controls

// A button of the control rail beside Android's screen: an icon, its text
// in a tooltip. It never takes the keyboard from Android.
ToolButton {
    implicitWidth: 36
    implicitHeight: 36
    icon.width: 20
    icon.height: 20
    display: AbstractButton.IconOnly
    focusPolicy: Qt.NoFocus
    ToolTip.text: text
    ToolTip.visible: hovered
    ToolTip.delay: 500
}
