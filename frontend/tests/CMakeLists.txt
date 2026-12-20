find_package(Qt6 REQUIRED COMPONENTS Test)
find_program(DBUS_RUN_SESSION dbus-run-session REQUIRED)

# Every test gets a private session bus without service directories, so
# nothing on it can start the real daemon (session.conf).
function(zx_add_test name)
    qt_add_executable(${name} ${ARGN})
    target_link_libraries(${name} PRIVATE zxplayer_core Qt6::Test)
    add_test(NAME ${name}
        COMMAND ${DBUS_RUN_SESSION} --config-file=${CMAKE_CURRENT_SOURCE_DIR}/session.conf
                -- $<TARGET_FILE:${name}>)
endfunction()

zx_add_test(tst_daemonclient tst_daemonclient.cpp mockdaemon.h mockdaemon.cpp)
zx_add_test(tst_applistmodel tst_applistmodel.cpp mockdaemon.h mockdaemon.cpp)
zx_add_test(tst_changequeue tst_changequeue.cpp mockdaemon.h mockdaemon.cpp)
zx_add_test(tst_imagesmodel tst_imagesmodel.cpp mockdaemon.h mockdaemon.cpp)
zx_add_test(tst_networkmodel tst_networkmodel.cpp mockdaemon.h mockdaemon.cpp)
zx_add_test(tst_updatemodel tst_updatemodel.cpp mockdaemon.h mockdaemon.cpp)
zx_add_test(tst_tuningmodel tst_tuningmodel.cpp mockdaemon.h mockdaemon.cpp)
zx_add_test(tst_translationmodel tst_translationmodel.cpp mockdaemon.h mockdaemon.cpp)
zx_add_test(tst_storesmodel tst_storesmodel.cpp mockdaemon.h mockdaemon.cpp)
zx_add_test(tst_androidwindows tst_androidwindows.cpp)
zx_add_test(tst_androiddisplay tst_androiddisplay.cpp)
zx_add_test(tst_framecounter tst_framecounter.cpp)
# Android's side of the clipboard is a Wayland client inside the test.
zx_add_test(tst_clipboard tst_clipboard.cpp)
find_package(Wayland REQUIRED)
target_link_libraries(tst_clipboard PRIVATE Qt6::Gui Qt6::WaylandCompositor Wayland::Client)
set_tests_properties(tst_clipboard PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
set_tests_properties(tst_framecounter PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
zx_add_test(tst_compatlist tst_compatlist.cpp)
zx_add_test(tst_installhints tst_installhints.cpp)
zx_add_test(tst_gamemode tst_gamemode.cpp)
zx_add_test(tst_backgroundmode tst_backgroundmode.cpp mockdaemon.h mockdaemon.cpp)
zx_add_test(tst_themestore tst_themestore.cpp)
target_link_libraries(tst_themestore PRIVATE zxplayer_style Qt6::Gui)
set_tests_properties(tst_themestore PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
zx_add_test(tst_controls tst_controls.cpp)
zx_add_test(tst_controlpresets tst_controlpresets.cpp)
zx_add_test(tst_touchmapper tst_touchmapper.cpp)
zx_add_test(tst_settings tst_settings.cpp)
zx_add_test(tst_windowinstance tst_windowinstance.cpp)
zx_add_test(tst_windowplacement tst_windowplacement.cpp)
target_link_libraries(tst_windowplacement PRIVATE Qt6::Gui)
zx_add_test(tst_desktopstyle tst_desktopstyle.cpp ${PROJECT_SOURCE_DIR}/src/desktopstyle.h
                             ${PROJECT_SOURCE_DIR}/src/desktopstyle.cpp)

# The window's own icon theme, as the binary carries it.
zx_add_test(tst_icontheme tst_icontheme.cpp ${PROJECT_SOURCE_DIR}/src/desktopstyle.h
                          ${PROJECT_SOURCE_DIR}/src/desktopstyle.cpp)
list(TRANSFORM ZX_ICON_THEME_FILES PREPEND ${PROJECT_SOURCE_DIR}/ OUTPUT_VARIABLE zx_icon_theme_files)
qt_add_resources(tst_icontheme icontheme PREFIX /icons BASE ${PROJECT_SOURCE_DIR}/data/icons
                 FILES ${zx_icon_theme_files})
target_include_directories(tst_icontheme PRIVATE ${PROJECT_SOURCE_DIR}/src)
target_compile_definitions(tst_icontheme PRIVATE ZX_SOURCE_DIR="${PROJECT_SOURCE_DIR}")
set_tests_properties(tst_icontheme PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")

# A stand-in daemon for looking at the frontend without Waydroid, on a private
# bus (docs/frontend.md). Not installed.
qt_add_executable(zx-fake-daemon fakedaemon.cpp mockdaemon.h mockdaemon.cpp)
target_link_libraries(zx-fake-daemon PRIVATE zxplayer_core)

find_program(DESKTOP_FILE_VALIDATE desktop-file-validate)
if(DESKTOP_FILE_VALIDATE)
    add_test(NAME desktop_file
        COMMAND ${DESKTOP_FILE_VALIDATE} ${PROJECT_BINARY_DIR}/io.github.Azalea224.ZxPlayer.desktop)
endif()
find_program(XMLLINT xmllint)
if(XMLLINT)
    add_test(NAME icon_file
        COMMAND ${XMLLINT} --noout ${PROJECT_SOURCE_DIR}/data/io.github.Azalea224.ZxPlayer.svg)
endif()

# The window end to end against the real daemon and Android (e2e/). It boots
# Android and changes its apps, so it runs by hand only, with ZX_E2E=1
# (docs/frontend.md). Not part of ctest.
find_package(Qt6 REQUIRED COMPONENTS QuickTest)
qt_add_executable(tst_e2e tst_e2e.cpp ${PROJECT_SOURCE_DIR}/src/desktopstyle.h
                           ${PROJECT_SOURCE_DIR}/src/desktopstyle.cpp)
target_include_directories(tst_e2e PRIVATE ${PROJECT_SOURCE_DIR}/src)
target_link_libraries(tst_e2e PRIVATE zxplayer_coreplugin zxplayer_styleplugin Qt6::QuickTest Qt6::Quick
                                      Qt6::QuickControls2 Qt6::Widgets)
target_compile_definitions(tst_e2e PRIVATE QUICK_TEST_SOURCE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/e2e")

# The views, with plain inputs instead of the daemon (qml/tst_*.qml), and
# the core's types where a view needs them (ControlsModel).
find_package(Qt6 REQUIRED COMPONENTS QuickTest)
qt_add_executable(tst_qml tst_qml.cpp)
target_link_libraries(tst_qml PRIVATE zxplayer_coreplugin zxplayer_styleplugin Qt6::QuickTest Qt6::Qml Qt6::Quick
                                      Qt6::Widgets)
target_compile_definitions(tst_qml PRIVATE QUICK_TEST_SOURCE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/qml")
add_test(NAME tst_qml COMMAND tst_qml)
set_tests_properties(tst_qml PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
# The views again with KDE's org.kde.desktop style, the window's own where it
# is installed (src/desktopstyle.h).
if(EXISTS "${QT6_INSTALL_PREFIX}/${QT6_INSTALL_QML}/org/kde/desktop/qmldir")
    add_test(NAME tst_qml_desktop_style COMMAND tst_qml)
    set_tests_properties(tst_qml_desktop_style PROPERTIES ENVIRONMENT
        "QT_QPA_PLATFORM=offscreen;QT_QUICK_CONTROLS_STYLE=org.kde.desktop")
endif()

# The view tests run the QML as written, the app what Qt's QML compiler made
# of it, which (6.12) turns a property set on an object literal afterwards
# into a write to a copy: DisplaySettings' "Apply" had nothing to send in the
# built app while its test passed. This looks for that write in the
# compiler's output.
add_test(NAME qml_compiled_object_writes
    COMMAND sh -c "! grep -l 'static_cast<const QVariantMap \\*>(.*)\\[QStringLiteral(.*)\\] = ' \"$1\"/*.cpp"
            sh ${PROJECT_BINARY_DIR}/.rcc/qmlcache)
