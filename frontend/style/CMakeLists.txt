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
target_link_libraries(zxplayer_style PRIVATE Qt6::Quick Qt6::QuickControls2)
