import QtQuick
pragma Singleton

// The window's colors, shapes and sizes (docs/frontend.md, "Look"). The
// colors and corners are the theme's (ThemeStore, docs/themes.md),
// Catppuccin Mocha's unless another is chosen, used as tonal layers the
// way Material You stacks surfaces: the window at the back, the page on
// it, cards on the page, controls on the cards. One accent marks what is
// selected or the main action, filled, with the theme's text for it.
QtObject {
    // Surfaces, from the back to the front.
    readonly property color window: ThemeStore.window
    readonly property color page: ThemeStore.page
    readonly property color card: ThemeStore.card
    readonly property color control: ThemeStore.control
    readonly property color controlHover: ThemeStore.controlHover
    readonly property color controlDown: ThemeStore.controlDown
    // Lines around cards and fields.
    readonly property color outline: ThemeStore.outline
    readonly property color outlineStrong: ThemeStore.outlineStrong
    // Text: the main one, the quieter one for notes, and disabled.
    readonly property color text: ThemeStore.text
    readonly property color subtext: ThemeStore.subtext
    readonly property color faint: ThemeStore.faint
    // The accent and the text on it.
    readonly property color accent: ThemeStore.accent
    readonly property color accentHover: ThemeStore.accentHover
    readonly property color accentText: ThemeStore.accentText
    // States.
    readonly property color danger: ThemeStore.danger
    readonly property color warning: ThemeStore.warning
    readonly property color info: ThemeStore.info
    // Corners: controls, cards, and the page under them.
    readonly property int radiusControl: ThemeStore.radiusControl
    readonly property int radiusCard: ThemeStore.radiusCard
    readonly property int radiusPage: ThemeStore.radiusPage
    // Type sizes in pixels beside the font's own: small notes and marks,
    // and a dialog's title.
    readonly property int textSmall: 12
    readonly property int textTitle: 17
    // How long things take to change, in ms: a hover or a press, a thing
    // sliding, and one turn of something that waits.
    readonly property int durationShort: 120
    readonly property int durationMedium: 180
    readonly property int durationCycle: 1300
    // A control's height, and the gaps.
    readonly property int controlHeight: 34
    readonly property int gap: 8
    readonly property int pad: 14

    // `color` at `alpha`.
    // `share` of `other` in `color`, opaque: a tint that reads over anything.
    function mix(color: color, other: color, share: real) : color {
        return Qt.rgba(color.r + (other.r - color.r) * share, color.g + (other.g - color.g) * share, color.b + (other.b - color.b) * share, 1);
    }

    function tint(color: color, alpha: real) : color {
        return Qt.rgba(color.r, color.g, color.b, alpha);
    }

}
