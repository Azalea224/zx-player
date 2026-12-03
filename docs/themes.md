# Themes

The window's colors come from a theme, picked in Settings, Appearance.
A theme is a JSON file of zx-player's own color roles. It is data only:
no QML, no CSS and no script is ever loaded from a theme.

## What is built in

| Family | Themes |
|---|---|
| Catppuccin | Mocha (the default), Macchiato, Frappé, Latte |
| Rosé Pine | Rosé Pine, Moon, Dawn |
| Gruvbox | Dark, Light |
| Everforest | Dark, Light |
| Others | Nord, Tokyo Night, Dracula, Kanagawa |

Each has several accents to choose from. Two more follow something
outside the window:

- **System** takes Qt's palette, so whatever sets it (qt6ct, qtengine,
  KDE's settings) colors the window, and a change there shows at once.
- **Caelestia** reads `$XDG_STATE_HOME/caelestia/scheme.json` (by default
  `~/.local/state/caelestia/scheme.json`) and follows it as it changes.
  It is listed only while that file exists.

## A theme of your own

Put a `.json` file in `~/.config/zx-player/themes` ("Open the folder" in
Appearance makes it). It is listed as soon as it is saved, and a theme in
use repaints as its file changes. A file that can't be used is named in
Appearance with the reason.

The shortest one changes a built-in theme:

```json
{
    "name": "Mocha, warmer",
    "extends": "catppuccin-mocha",
    "colors": {
        "accent": "#fab387",
        "card": "#201d2b"
    }
}
```

A whole one:

```json
{
    "name": "My theme",
    "dark": true,
    "colors": {
        "window": "#242933",
        "page": "#2e3440",
        "card": "#3b4252",
        "control": "#434c5e",
        "outline": "#434c5e",
        "text": "#eceff4",
        "subtext": "#d8dee9",
        "faint": "#7b88a1",
        "accentText": "#2e3440",
        "danger": "#bf616a",
        "warning": "#ebcb8b",
        "info": "#81a1c1"
    },
    "accents": [
        { "name": "Frost", "color": "#88c0d0" },
        { "name": "Green", "color": "#a3be8c" }
    ],
    "radii": { "control": 10, "card": 14, "page": 18 },
    "font": "Rubik"
}
```

### Keys

| Key | Meaning |
|---|---|
| `name` | Shown in Appearance. Needed, 60 characters at most. |
| `extends` | A built-in theme's id (its file name without `.json`, such as `nord` or `rose-pine-dawn`) to start from. Then only what differs is written. |
| `dark` | `true` or `false`. Left out, it is worked out from `window`. |
| `colors` | The roles below, each as `#rrggbb`. No color names, no alpha. |
| `accents` | 1 to 16 of `{ "name", "color" }`, the choice under "Accent". For a single accent write `"accent"` in `colors` instead; not both. |
| `radii` | Corner sizes in pixels, whole numbers from 0 to 32: `control`, `card`, `page`. |
| `font` | A font family that is installed. Left out, the window's usual font. |

Any other key, or a color role that isn't in the list, makes the file
unusable, so a typo is told rather than ignored.

### Color roles

| Role | Where it is used |
|---|---|
| `window` | The window behind everything. |
| `page` | The rounded page on the window. |
| `card` | Cards on the page, app tiles, dialogs. |
| `control` | Buttons, fields and other controls on a card. |
| `controlHover`, `controlDown` | A control under the pointer, and pressed. Optional: worked out from `control` and `text`. |
| `outline` | The 1 px line around cards and controls. |
| `outlineStrong` | The same, where it must show more. Optional: worked out from `outline` and `text`. |
| `text` | Text. |
| `subtext` | Notes under a title. |
| `faint` | Hints and disabled text. |
| `accentText` | Text on the accent. Where it would be hard to read on the chosen accent, the window picks a readable one instead. |
| `danger`, `warning`, `info` | Failures, warnings and notes. |

Without `extends`, every role that isn't marked optional is needed.

## Credits

The built-in themes use the colors of these palettes, with thanks. Only
color values are taken; the mapping to zx-player's roles is ours.

| Palette | By | License |
|---|---|---|
| Catppuccin | the Catppuccin organization, github.com/catppuccin/catppuccin | MIT |
| Rosé Pine | the Rosé Pine team, github.com/rose-pine/rose-pine-theme | MIT |
| Gruvbox | Pavel Pertsev, github.com/morhetz/gruvbox | MIT/X11 |
| Everforest | Sainnhe Park, github.com/sainnhe/everforest | MIT |
| Nord | Sven Greb and Arctic Ice Studio, github.com/nordtheme/nord | MIT |
| Tokyo Night | enkia, github.com/tokyo-night/tokyo-night-vscode-theme | MIT |
| Dracula | Zeno Rocha and the Dracula team, github.com/dracula/dracula-theme | MIT |
| Kanagawa | Tommaso Laurenzi, github.com/rebelot/kanagawa.nvim | MIT |

The Caelestia theme reads the file Caelestia writes; nothing of
Caelestia's is part of zx-player.
