import QtQuick
pragma Singleton

// The window's colors, shapes and sizes (docs/frontend.md, "Look"). The
// colors are Catppuccin Mocha's, used as tonal layers the way Material You
// stacks surfaces: the window darkest, the page on it, cards on the page,
// controls on the cards. One accent marks what is selected or the main
// action, filled, with dark text on it.
QtObject {
    // Surfaces, from the back to the front.
    readonly property color window: "#11111b"
    readonly property color page: "#181825"
    readonly property color card: "#1e1e2e"
    readonly property color control: "#313244"
    readonly property color controlHover: "#45475a"
    readonly property color controlDown: "#585b70"
    // Lines around cards and fields.
    readonly property color outline: "#313244"
    readonly property color outlineStrong: "#45475a"
    // Text: the main one, the quieter one for notes, and disabled.
    readonly property color text: "#cdd6f4"
    readonly property color subtext: "#a6adc8"
    readonly property color faint: "#6c7086"
    // The accent and the text on it.
    readonly property color accent: "#a6e3a1"
    readonly property color accentHover: "#b9ebb5"
    readonly property color accentText: "#11111b"
    // States.
    readonly property color danger: "#f38ba8"
    readonly property color warning: "#f9e2af"
    readonly property color info: "#89b4fa"
    // Corners: controls, cards, and the page under them.
    readonly property int radiusControl: 10
    readonly property int radiusCard: 14
    readonly property int radiusPage: 18
    // A control's height, and the gaps.
    readonly property int controlHeight: 34
    readonly property int gap: 8
    readonly property int pad: 14

    // `color` at `alpha`.
    function tint(color: color, alpha: real) : color {
        return Qt.rgba(color.r, color.g, color.b, alpha);
    }

}
