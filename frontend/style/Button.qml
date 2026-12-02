import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T

// A tonal button; `highlighted` or `checked` fills it with the accent, `flat`
// leaves it bare until hovered.
T.Button {
    id: control

    // Filled with the accent: the main action, or the one picked of a group.
    readonly property bool filled: highlighted || checked
    readonly property color ink: !enabled ? Theme.faint : filled ? Theme.accentText : Theme.text

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding)
    padding: 6
    horizontalPadding: 14
    spacing: 6
    icon.width: 16
    icon.height: 16
    icon.color: ink

    contentItem: IconLabel {
        spacing: control.spacing
        mirrored: control.mirrored
        display: control.display
        icon: control.icon
        text: control.text
        font: control.font
        color: control.ink
    }

    background: Rectangle {
        implicitWidth: 64
        implicitHeight: Theme.controlHeight
        radius: Theme.radiusControl
        color: {
            if (control.filled)
                return !control.enabled ? Theme.control : control.down ? Theme.accent : control.hovered ? Theme.accentHover : Theme.accent;

            if (control.flat)
                return control.down ? Theme.controlHover : control.hovered ? Theme.control : "transparent";

            return control.down ? Theme.controlDown : control.hovered && control.enabled ? Theme.controlHover : Theme.control;
        }
        opacity: control.enabled || control.flat ? 1 : 0.5
        border.width: control.visualFocus ? 2 : 0
        border.color: Theme.accent
    }

}
