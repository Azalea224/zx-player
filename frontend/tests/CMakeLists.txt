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
