import "../../qml"
import QtQuick
import QtTest

TestCase {
    id: testCase

    readonly property var someThemes: [{
        "id": "catppuccin-mocha",
        "name": "Catppuccin Mocha",
        "kind": "builtin",
        "swatch": ["#11111b", "#1e1e2e", "#cdd6f4", "#a6e3a1"]
    }, {
        "id": "system",
        "name": "System",
        "kind": "system",
        "swatch": ["#eeeeee", "#ffffff", "#111111", "#3366cc"]
    }, {
        "id": "custom:mine",
        "name": "Mine",
        "kind": "custom",
        "swatch": ["#101010", "#202020", "#f0f0f0", "#00ff00"]
    }]

    function makeSection(props) {
        const section = createTemporaryObject(sectionComponent, testCase, Object.assign({
            "themes": someThemes,
            "current": "catppuccin-mocha",
            "accents": [{
                "name": "Green",
                "color": "#a6e3a1"
            }, {
                "name": "Mauve",
                "color": "#cba6f7"
            }],
            "currentAccent": "Green",
            "customDirectory": "/home/someone/.config/zx-player/themes"
        }, props ?? {
        }));
        verify(section);
        themeSpy.target = section;
        themeSpy.clear();
        accentSpy.target = section;
        accentSpy.clear();
        folderSpy.target = section;
        folderSpy.clear();
        return section;
    }

    function child(item, name: string) {
        const found = findChild(item, name);
        verify(found, name);
        return found;
    }

    function test_a_tile_per_theme_with_the_one_in_use_marked() {
        const section = makeSection();
        verify(child(section, "theme-catppuccin-mocha").chosen);
        verify(!child(section, "theme-system").chosen);
        compare(child(section, "theme-system").note, "Your desktop's colors");
        compare(child(section, "theme-custom:mine").note, "Yours");
        compare(child(section, "theme-catppuccin-mocha").note, "");
    }

    function test_a_click_asks_for_the_theme_and_shows_what_is() {
        const section = makeSection();
        const tile = child(section, "theme-system");
        mouseClick(tile);
        compare(themeSpy.count, 1);
        compare(themeSpy.signalArguments[0][0], "system");
        // The store hasn't changed yet.
        verify(!tile.checked);
        section.current = "system";
        verify(tile.checked);
        verify(!child(section, "theme-catppuccin-mocha").checked);
    }

    function test_an_accent_is_asked_for_by_name() {
        const section = makeSection();
        verify(child(section, "accent-Green").chosen);
        mouseClick(child(section, "accent-Mauve"));
        compare(accentSpy.count, 1);
        compare(accentSpy.signalArguments[0][0], "Mauve");
        section.currentAccent = "Mauve";
        verify(child(section, "accent-Mauve").checked);
        verify(!child(section, "accent-Green").checked);
    }

    function test_a_theme_with_one_accent_offers_no_choice() {
        const section = makeSection({
            "accents": [{
                "name": "System",
                "color": "#3366cc"
            }]
        });
        verify(!child(section, "accent-System").visible);
    }

    function test_where_the_users_themes_go_and_what_was_left_out() {
        const section = makeSection();
        verify(child(section, "themesNote").text.indexOf("/home/someone/.config/zx-player/themes") >= 0);
        verify(!child(section, "themeProblems").visible);
        mouseClick(child(section, "themesFolder"));
        compare(folderSpy.count, 1);
        section.problems = ["mine.json: the color \"faint\" is missing"];
        verify(child(section, "themeProblems").visible);
        verify(child(section, "themeProblems").text.indexOf("mine.json: the color \"faint\" is missing") >= 0);
    }

    name: "AppearanceSettings"
    when: windowShown
    // TestCase is invisible by default, and clicks only reach visible items.
    visible: true
    width: 700
    height: 600

    Component {
        id: sectionComponent

        AppearanceSettings {
            width: 700
        }

    }

    SignalSpy {
        id: themeSpy

        signalName: "themeRequested"
    }

    SignalSpy {
        id: accentSpy

        signalName: "accentRequested"
    }

    SignalSpy {
        id: folderSpy

        signalName: "folderRequested"
    }

}
