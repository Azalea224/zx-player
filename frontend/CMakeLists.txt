cmake_minimum_required(VERSION 3.21)

project(zx-player VERSION 0.4.3 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

include(GNUInstallDirs)

# Qt 6.8, the LTS, is the minimum (docs/frontend.md). REQUIRES also turns on
# its behavior for QML files in subdirectories (qml/), policy QTP0004.
find_package(Qt6 6.8 REQUIRED COMPONENTS Core DBus Gui Qml Quick QuickControls2 Widgets
                                         WaylandCompositor)
set(QT_NO_PRIVATE_MODULE_WARNING ON)
# Qt's private API, for the viewporter (src/viewporter.h): the binary is
# tied to the Qt it was built with, and is rebuilt with each Qt update.
find_package(Qt6 6.8 REQUIRED COMPONENTS WaylandCompositorPrivate WaylandClientPrivate)
qt_standard_project_setup(REQUIRES 6.8)
# One root for the QML modules, at their URI paths, for qmllint and friends.
set(QT_QML_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}/qml)

# Everything that talks to the daemon or holds state (docs/frontend.md), as
# the QML module ZxPlayer.Core.
qt_add_library(zxplayer_core STATIC)
qt_add_qml_module(zxplayer_core
    URI ZxPlayer.Core
    VERSION 1.0
    # AndroidDisplay's seat is QtWayland.Compositor's WaylandSeat.
    DEPENDENCIES QtWayland.Compositor
    SOURCES
        src/api.h
        src/androiddisplay.h src/androiddisplay.cpp
        src/androidwindows.h src/androidwindows.cpp
        src/applistmodel.h src/applistmodel.cpp
        src/backgroundmode.h src/backgroundmode.cpp
        src/changequeue.h src/changequeue.cpp
        src/compatlist.h src/compatlist.cpp
        src/clipboard.h src/clipboard.cpp
        src/controlpresets.h src/controlpresets.cpp
        src/controls.h src/controls.cpp
        src/daemonclient.h src/daemonclient.cpp
        src/dbusvalue.h src/dbusvalue.cpp
        src/framecounter.h src/framecounter.cpp
        src/gamemode.h src/gamemode.cpp
        src/imagesmodel.h src/imagesmodel.cpp
        src/installhints.h src/installhints.cpp
        src/networkmodel.h src/networkmodel.cpp
        src/qtglobals.h src/qtglobals.cpp
        src/settings.h src/settings.cpp
        src/storesmodel.h src/storesmodel.cpp
        src/touchmapper.h src/touchmapper.cpp
        src/updatemodel.h src/updatemodel.cpp
        src/translationmodel.h src/translationmodel.cpp
        src/tuningmodel.h src/tuningmodel.cpp
        src/viewporter.h src/viewporter.cpp
        src/windowinstance.h src/windowinstance.cpp
        src/windowplacement.h src/windowplacement.cpp
)
target_include_directories(zxplayer_core PUBLIC src)
target_link_libraries(zxplayer_core PUBLIC Qt6::Core Qt6::DBus Qt6::Gui Qt6::Qml
                                           Qt6::WaylandCompositor)
target_link_libraries(zxplayer_core PRIVATE Qt6::WaylandCompositorPrivate Qt6::WaylandClientPrivate)
target_compile_options(zxplayer_core PRIVATE -Wall -Wextra -Wpedantic)
# The compatibility list, inside the binary as :/compat (src/compatlist.h).
qt_add_resources(zxplayer_core compat PREFIX / BASE data FILES data/compat/compat.json)
# The controls' presets, inside the binary as :/presets (src/controlpresets.h).
qt_add_resources(zxplayer_core presets PREFIX /
    FILES
        presets/among-us.json
        presets/brawl-stars.json
        presets/call-of-duty-mobile.json
        presets/clash-of-clans.json
        presets/clash-royale.json
        presets/free-fire.json
        presets/genshin-impact.json
        presets/minecraft.json
        presets/mobile-legends.json
        presets/pan-wasd.json
        presets/postknight-2.json
        presets/pubg-mobile.json
        presets/roblox.json
        presets/stick-buttons.json
        presets/subway-surfers.json
        presets/swipe-arrows.json
        presets/tap-grid.json
        presets/twin-stick.json
)

# qmlcachegen compiles the QML ahead of time, and finds its errors at build
# time. Its code calls more of Qt's private API than the viewporter does, so
# the package builds without it (packaging/build.sh), and Qt compiles the
# QML when the window first starts, caching it on disk.
option(ZX_QML_CACHEGEN "Compile the QML ahead of time, for this Qt only" ON)
set(zx_cachegen)
if(NOT ZX_QML_CACHEGEN)
    set(zx_cachegen NO_CACHEGEN)
endif()
add_subdirectory(style)

# The app: its window and views, the QML module ZxPlayer.
qt_add_executable(zx-player src/main.cpp src/desktopstyle.h src/desktopstyle.cpp)
qt_add_qml_module(zx-player
    URI ZxPlayer
    VERSION 1.0
    ${zx_cachegen}
    QML_FILES
        qml/Main.qml
        qml/AndroidCompositor.qml
        qml/AndroidView.qml
        qml/AppTabs.qml
        qml/TabFrame.qml
        qml/RailButton.qml
        qml/RailSeparator.qml
        qml/SegmentButton.qml
        qml/ControlsOverlay.qml
        qml/ControlMarker.qml
        qml/ControlsToolbar.qml
        qml/PresetsList.qml
        qml/StatusHeader.qml
        qml/Notice.qml
        qml/Banner.qml
        qml/AppGrid.qml
        qml/AppTile.qml
        qml/ChangesPanel.qml
        qml/ImagesSettings.qml
        qml/AppearanceSettings.qml
        qml/DisplaySettings.qml
        qml/NetworkSettings.qml
        qml/PerformanceSettings.qml
        qml/UpdateSettings.qml
        qml/TranslationSettings.qml
        qml/StoresSettings.qml
        qml/StoresOffer.qml
        qml/SettingsPage.qml
)
target_link_libraries(zx-player PRIVATE Qt6::DBus Qt6::Gui Qt6::Quick Qt6::QuickControls2 Qt6::Widgets
                                        Qt6::WaylandCompositor zxplayer_coreplugin
                                        zxplayer_styleplugin)
target_compile_options(zx-player PRIVATE -Wall -Wextra -Wpedantic)
# The version: also the client's own, to tell a daemon of another one
# (DaemonClient::versionState), and the tests' mock daemon's.
target_compile_definitions(zxplayer_core PUBLIC ZX_PLAYER_VERSION="${PROJECT_VERSION}")
target_compile_definitions(zx-player PRIVATE ZX_PLAYER_VERSION="${PROJECT_VERSION}")
# The icon, also inside the binary as the window's icon (src/main.cpp).
qt_add_resources(zx-player icon PREFIX /icons BASE data FILES data/io.github.Azalea224.ZxPlayer.svg)
# The window's own icon theme, for where the desktop's has none of its
# icons (desktopstyle.h, `ownIconTheme`). At :/icons, where Qt looks for
# themes by itself.
set(ZX_ICON_THEME_FILES
    data/icons/zx-player/index.theme
    data/icons/zx-player/symbolic/audio-volume-high-symbolic.svg
    data/icons/zx-player/symbolic/audio-volume-low-symbolic.svg
    data/icons/zx-player/symbolic/camera-photo-symbolic.svg
    data/icons/zx-player/symbolic/edit-delete-symbolic.svg
    data/icons/zx-player/symbolic/go-home-symbolic.svg
    data/icons/zx-player/symbolic/go-previous-symbolic.svg
    data/icons/zx-player/symbolic/input-gaming-symbolic.svg
    data/icons/zx-player/symbolic/list-add-symbolic.svg
    data/icons/zx-player/symbolic/preferences-system-symbolic.svg
    data/icons/zx-player/symbolic/system-shutdown-symbolic.svg
    data/icons/zx-player/symbolic/view-fullscreen-symbolic.svg
    data/icons/zx-player/symbolic/view-grid-symbolic.svg
    data/icons/zx-player/symbolic/view-restore-symbolic.svg
    data/icons/zx-player/symbolic/window-close-symbolic.svg
)
qt_add_resources(zx-player icontheme PREFIX /icons BASE data/icons FILES ${ZX_ICON_THEME_FILES})

# Fonts inside the binary, at :/fonts (desktopstyle.h, `addFonts`): every
# .ttf and .otf of ZX_FONTS_DIR, which the AppImage's build fills with Rubik
# and PromptFont (packaging/appimage). No font file is in the repository,
# so without the option the window finds Rubik on the system or does
# without, as the Arch packages do.
set(ZX_FONTS_DIR "" CACHE PATH "A directory of font files to put inside the binary")
if(ZX_FONTS_DIR)
    file(GLOB zx_fonts CONFIGURE_DEPENDS "${ZX_FONTS_DIR}/*.ttf" "${ZX_FONTS_DIR}/*.otf")
    if(NOT zx_fonts)
        message(FATAL_ERROR "ZX_FONTS_DIR (${ZX_FONTS_DIR}) has no .ttf or .otf file")
    endif()
    qt_add_resources(zx-player fonts PREFIX /fonts BASE "${ZX_FONTS_DIR}" FILES ${zx_fonts})
endif()

# Where any packaging installs it (`cmake --install`). The desktop file is
# named after the Wayland app id (src/main.cpp). Its Exec has the binary's
# full path, because launchers that start apps as systemd units don't have
# ~/.local/bin on their PATH. It is the path for CMAKE_INSTALL_PREFIX as
# configured, so install with that, not with `cmake --install --prefix`.
configure_file(data/io.github.Azalea224.ZxPlayer.desktop.in
               io.github.Azalea224.ZxPlayer.desktop @ONLY)
install(TARGETS zx-player RUNTIME DESTINATION ${CMAKE_INSTALL_BINDIR})
install(FILES ${CMAKE_CURRENT_BINARY_DIR}/io.github.Azalea224.ZxPlayer.desktop
        DESTINATION ${CMAKE_INSTALL_DATADIR}/applications)
install(FILES data/io.github.Azalea224.ZxPlayer.svg
        DESTINATION ${CMAKE_INSTALL_DATADIR}/icons/hicolor/scalable/apps)

option(BUILD_TESTING "Build the tests" ON)
if(BUILD_TESTING)
    enable_testing()
    add_subdirectory(tests)
endif()
