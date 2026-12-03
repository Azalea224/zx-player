# The window's own Qt Quick Controls style (docs/frontend.md, "Look"): the
# controls drawn in the theme's colors and shapes, with Qt's Basic style for
# any control without a file here. Theme is its singleton.
qt_add_library(zxplayer_style STATIC)
set_source_files_properties(Theme.qml PROPERTIES QT_QML_SINGLETON_TYPE TRUE)
qt_add_qml_module(zxplayer_style
    URI ZxPlayer.Style
    VERSION 1.0
    ${zx_cachegen}
    IMPORTS QtQuick.Controls.Basic
    SOURCES
        themestore.h themestore.cpp
    QML_FILES
        Theme.qml
        ApplicationWindow.qml
        Button.qml
        ComboBox.qml
        Dialog.qml
        DialogButtonBox.qml
        Frame.qml
        ItemDelegate.qml
        Label.qml
        Menu.qml
        MenuItem.qml
        Pane.qml
        Popup.qml
        ProgressBar.qml
        RadioButton.qml
        ScrollBar.qml
        Switch.qml
        TabBar.qml
        TabButton.qml
        TextField.qml
        ToolBar.qml
        ToolButton.qml
        ToolSeparator.qml
        ToolTip.qml
)
# The built-in themes, inside the binary as :/themes (themestore.h).
qt_add_resources(zxplayer_style themes PREFIX /themes BASE themes
    FILES
        themes/catppuccin-frappe.json
        themes/catppuccin-latte.json
        themes/catppuccin-macchiato.json
        themes/catppuccin-mocha.json
        themes/dracula.json
        themes/everforest-dark.json
        themes/everforest-light.json
        themes/gruvbox-dark.json
        themes/gruvbox-light.json
        themes/kanagawa.json
        themes/nord.json
        themes/rose-pine-dawn.json
        themes/rose-pine-moon.json
        themes/rose-pine.json
        themes/tokyo-night.json
)
target_include_directories(zxplayer_style PUBLIC ${CMAKE_CURRENT_SOURCE_DIR})
target_link_libraries(zxplayer_style PUBLIC Qt6::Gui Qt6::Qml)
target_link_libraries(zxplayer_style PRIVATE Qt6::Quick Qt6::QuickControls2)
target_compile_options(zxplayer_style PRIVATE -Wall -Wextra -Wpedantic)
