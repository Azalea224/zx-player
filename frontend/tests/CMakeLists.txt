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

# A stand-in daemon for looking at the frontend without Waydroid, on a private
# bus (docs/frontend.md). Not installed.
qt_add_executable(zx-fake-daemon fakedaemon.cpp mockdaemon.h mockdaemon.cpp)
target_link_libraries(zx-fake-daemon PRIVATE zxplayer_core)

find_program(DESKTOP_FILE_VALIDATE desktop-file-validate)
if(DESKTOP_FILE_VALIDATE)
    add_test(NAME desktop_file
        COMMAND ${DESKTOP_FILE_VALIDATE} ${PROJECT_SOURCE_DIR}/data/io.github.Azalea224.ZxPlayer.desktop)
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
qt_add_executable(tst_e2e tst_e2e.cpp)
target_link_libraries(tst_e2e PRIVATE zxplayer_coreplugin Qt6::QuickTest Qt6::Quick
                                      Qt6::QuickControls2)
target_compile_definitions(tst_e2e PRIVATE QUICK_TEST_SOURCE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/e2e")

# The views, with plain inputs instead of the daemon (qml/tst_*.qml).
find_package(Qt6 REQUIRED COMPONENTS QuickTest)
qt_add_executable(tst_qml tst_qml.cpp)
target_link_libraries(tst_qml PRIVATE Qt6::QuickTest Qt6::Qml Qt6::Quick)
target_compile_definitions(tst_qml PRIVATE QUICK_TEST_SOURCE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/qml")
add_test(NAME tst_qml COMMAND tst_qml)
set_tests_properties(tst_qml PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
