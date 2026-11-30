cmake_minimum_required(VERSION 3.21)

project(zx-player VERSION 0.1 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

find_package(Qt6 6.5 REQUIRED COMPONENTS Core DBus Qml)
qt_standard_project_setup(REQUIRES 6.5)
# One root for the QML modules, at their URI paths, for qmllint and friends.
set(QT_QML_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}/qml)

# Everything that talks to the daemon or holds state (docs/frontend.md), as
# the QML module ZxPlayer.Core.
qt_add_library(zxplayer_core STATIC)
qt_add_qml_module(zxplayer_core
    URI ZxPlayer.Core
    VERSION 1.0
    SOURCES
        src/api.h
        src/daemonclient.h src/daemonclient.cpp
)
target_include_directories(zxplayer_core PUBLIC src)
target_link_libraries(zxplayer_core PUBLIC Qt6::Core Qt6::DBus Qt6::Qml)
target_compile_options(zxplayer_core PRIVATE -Wall -Wextra -Wpedantic)

option(BUILD_TESTING "Build the tests" ON)
if(BUILD_TESTING)
    enable_testing()
    add_subdirectory(tests)
endif()
