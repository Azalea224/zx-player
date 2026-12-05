#!/bin/sh
# Builds the AppImage, as the release workflow does (docs/packaging.md): the
# window and the daemon, with the Qt, the fonts and the packer that
# fetch.sh downloaded into DEPS, on the oldest system it is to run on
# (Ubuntu 24.04, for its glibc 2.39).
#
#   packaging/appimage/build.sh VERSION DEPS OUTDIR
#
# OUTDIR gets zx-player-VERSION-x86_64.AppImage and zx-fake-daemon, the
# tests' stand-in daemon built with the same Qt, which test.sh starts the
# AppImage against. Needs cargo, cmake, a C++
# compiler, readelf, patchelf and the headers Qt's own are built on (OpenGL, EGL,
# Vulkan, Wayland, xkbcommon); hosts.sh has Ubuntu's packages for them.
#
# No linuxdeploy: what goes inside is decided here. Qt's libraries, the
# plugins and QML modules the window uses, and every library those need,
# except the ones that belong to the system the AppImage runs on (`host_owns`).
set -eu

usage="usage: packaging/appimage/build.sh VERSION DEPS OUTDIR"
top=$(cd "$(dirname "$0")/../.." && pwd)
version=${1:?$usage}
deps=$(cd "${2:?$usage}" && pwd)
mkdir -p "${3:?$usage}"
out=$(cd "$3" && pwd)
app=io.github.Azalea224.ZxPlayer
build=${ZX_BUILD_DIR:-$top/build/appimage}

die() {
    echo "packaging/appimage/build.sh: $*" >&2
    exit 1
}
for tool in cargo cmake readelf ldconfig patchelf; do
    command -v "$tool" >/dev/null 2>&1 || die "$tool not found on PATH"
done
qt=$(echo "$deps"/qt/*/gcc_64)
[ -x "$qt/bin/qmake" ] || die "no Qt in $deps/qt (packaging/appimage/fetch.sh puts it there)"
qt_version=$(basename "$(dirname "$qt")")
for f in appimagetool runtime fonts/Rubik.ttf fonts/promptfont.ttf \
    licenses/Rubik-OFL.txt licenses/PromptFont-LICENSE.txt; do
    [ -f "$deps/$f" ] || die "no $deps/$f (packaging/appimage/fetch.sh puts it there)"
done

appdir=$build/AppDir
rm -rf "$appdir"
mkdir -p "$appdir"

# The window and the daemon, as every package gets them. The window finds
# the Qt beside it by its own path, and has the fonts inside.
export ZX_BUILD_DIR="$build"
export CMAKE_PREFIX_PATH="$qt"
# shellcheck disable=SC2016
ZX_CMAKE_ARGS="-DZX_FONTS_DIR=$deps/fonts -DCMAKE_INSTALL_RPATH=\$ORIGIN/../lib" \
    sh "$top/packaging/build.sh" build /usr
sh "$top/packaging/build.sh" install "$appdir" /usr
# The tests' stand-in daemon, with the same Qt: for test.sh, not for inside.
cmake -S "$top/frontend" -B "$build/tests" -G Ninja -DCMAKE_BUILD_TYPE=Release \
    -DBUILD_TESTING=ON -DZX_QML_CACHEGEN=OFF
cmake --build "$build/tests" --target zx-fake-daemon
install -m755 "$build/tests/tests/zx-fake-daemon" "$out/zx-fake-daemon"

# What an AppImage has at its top: where it starts, its launcher entry
# (which names the binary, not a path) and its icon.
install -m755 "$top/packaging/appimage/AppRun" "$appdir/AppRun"
sed 's|^Exec=.*|Exec=zx-player|' "$appdir/usr/share/applications/$app.desktop" >"$appdir/$app.desktop"
cp "$appdir/$app.desktop" "$appdir/usr/share/applications/$app.desktop"
cp "$appdir/usr/share/icons/hicolor/scalable/apps/$app.svg" "$appdir/$app.svg"
ln -s "$app.svg" "$appdir/.DirIcon"
# Activation and the unit are an installed zx-player's: nothing reads
# them inside an AppImage (AppRun starts the daemon).
rm -r "$appdir/usr/share/dbus-1" "$appdir/usr/lib/systemd"

# Qt's plugins: only the ones the window can use. It is a client of the
# desktop (Wayland or X11, and offscreen for the automated start) and a
# Wayland compositor for Android, whose GPU buffers come through the
# linux-dmabuf integrations (docs/frontend.md, "GPU buffers"). The file
# dialog is the desktop's through its portal. Every icon is an SVG.
plugins="
platforms/libqwayland.so
platforms/libqxcb.so
platforms/libqoffscreen.so
xcbglintegrations/libqxcb-egl-integration.so
xcbglintegrations/libqxcb-glx-integration.so
wayland-graphics-integration-client/libqt-plugin-wayland-egl.so
wayland-shell-integration/libxdg-shell.so
wayland-decoration-client/libbradient.so
wayland-graphics-integration-server/libqt-wayland-compositor-linux-dmabuf-v1.so
wayland-graphics-integration-server/libqt-wayland-compositor-linux-dmabuf-unstable-v1.so
wayland-graphics-integration-server/libqt-wayland-compositor-wayland-egl.so
platformthemes/libqxdgdesktopportal.so
platforminputcontexts/libcomposeplatforminputcontextplugin.so
platforminputcontexts/libibusplatforminputcontextplugin.so
imageformats/libqsvg.so
imageformats/libqjpeg.so
imageformats/libqgif.so
imageformats/libqico.so
iconengines/libqsvgicon.so
"
for p in $plugins; do
    [ -f "$qt/plugins/$p" ] || die "Qt $qt_version has no plugin $p"
    mkdir -p "$appdir/usr/plugins/$(dirname "$p")"
    cp "$qt/plugins/$p" "$appdir/usr/plugins/$p"
done

# The QML modules the window imports, and the ones those import, as Qt's
# own scanner finds them from the sources and the build's module files.
# Each module is its directory's files; a module below it is listed itself.
scan=$build/qml-imports.json
"$qt/libexec/qmlimportscanner" -rootPath "$top/frontend/qml" -rootPath "$top/frontend/style" \
    -rootPath "$build/frontend/qml" -importPath "$qt/qml" >"$scan"
modules=$(sed -n 's/^ *"path": "\(.*\)",\{0,1\}$/\1/p' "$scan" | sort -u)
[ -n "$modules" ] || die "qmlimportscanner found no QML module"
for dir in $modules; do
    case $dir in
    "$qt/qml/"*) ;;
    *) continue ;; # the window's own, inside the binary
    esac
    to=$appdir/usr/qml/${dir#"$qt/qml/"}
    mkdir -p "$to"
    find "$dir" -maxdepth 1 -type f -exec cp {} "$to/" \;
done
[ -f "$appdir/usr/qml/QtWayland/Compositor/qmldir" ] || die "Qt Wayland Compositor's QML module wasn't found"
[ -f "$appdir/usr/qml/QtQuick/Controls/Basic/qmldir" ] || die "Qt Quick Controls' Basic style wasn't found"

# Where the Qt inside finds the two, whatever the binary is started as.
printf '[Paths]\nPrefix = ..\nPlugins = plugins\nQmlImports = qml\n' >"$appdir/usr/bin/qt.conf"

# Libraries. The system the AppImage runs on owns the C and C++ run time,
# the graphics drivers' side (OpenGL, EGL, Vulkan, DRM), its display
# server's (Wayland, X11's core), its fonts' (fontconfig, FreeType) and
# D-Bus's: one from here would be older than what theirs are built for.
# Every desktop has them. Everything else a bundled file needs comes
# along, Qt's own from Qt and the rest from the build system.
host_owns() {
    case $1 in
    ld-linux-x86-64.so.* | libc.so.* | libm.so.* | libdl.so.* | libpthread.so.* | librt.so.* | \
        libresolv.so.* | libutil.so.* | libstdc++.so.* | libgcc_s.so.* | \
        libGL.so.* | libEGL.so.* | libOpenGL.so.* | libGLX.so.* | libGLdispatch.so.* | \
        libvulkan.so.* | libdrm.so.* | libgbm.so.* | libwayland-*.so.* | \
        libX11.so.* | libX11-xcb.so.* | libxcb.so.* | \
        libfontconfig.so.* | libfreetype.so.* | libz.so.* | libdbus-1.so.*)
        return 0
        ;;
    esac
    return 1
}
# The file of a library by its name: Qt's, or the build system's.
library() {
    if [ -e "$qt/lib/$1" ]; then
        echo "$qt/lib/$1"
    else
        ldconfig -p | awk -v n="$1" '$1 == n && /x86-64/ { print $NF; exit }'
    fi
}
needed() {
    readelf -d "$1" 2>/dev/null | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p'
}
mkdir -p "$appdir/usr/lib"
: >"$build/host-libraries"
todo=$(find "$appdir/usr/bin/zx-player" "$appdir/usr/plugins" "$appdir/usr/qml" -type f \
    \( -name zx-player -o -name '*.so' \))
while [ -n "$todo" ]; do
    next=
    for file in $todo; do
        for lib in $(needed "$file"); do
            if host_owns "$lib"; then
                echo "$lib" >>"$build/host-libraries"
                continue
            fi
            [ -e "$appdir/usr/lib/$lib" ] && continue
            from=$(library "$lib")
            [ -n "$from" ] || die "$lib, which $file needs, is nowhere on this system"
            cp -L "$from" "$appdir/usr/lib/$lib"
            chmod 644 "$appdir/usr/lib/$lib"
            # Qt's own look beside themselves for what they need; the
            # build system's must be told to.
            case $from in
            "$qt/"*) ;;
            *) patchelf --set-rpath '$ORIGIN' "$appdir/usr/lib/$lib" ;;
            esac
            next="$next $appdir/usr/lib/$lib"
        done
    done
    todo=$next
done
sort -u -o "$build/host-libraries" "$build/host-libraries"
# The daemon and its command line are Rust: the C library alone.
for bin in zx-playerd zxctl; do
    for lib in $(needed "$appdir/usr/bin/$bin"); do
        host_owns "$lib" || die "$bin needs $lib, which isn't the system's to give"
    done
done

# Licences: the fonts' beside zx-player's own, and what else is inside,
# with where it came from.
licenses=$appdir/usr/share/licenses/zx-player
cp "$deps/licenses/Rubik-OFL.txt" "$deps/licenses/PromptFont-LICENSE.txt" "$licenses/"
{
    echo "Inside this AppImage, besides zx-player itself (LICENSE):"
    echo
    echo "Qt $qt_version, the libraries, plugins and QML modules under usr/, unchanged"
    echo "from Qt's own builds (download.qt.io). LGPL-3.0-only, and Qt Wayland"
    echo "Compositor GPL-3.0-only; the source is at"
    echo "https://download.qt.io/official_releases/qt/${qt_version%.*}/$qt_version/"
    echo
    echo "The fonts Rubik and PromptFont, inside the zx-player binary, under the SIL"
    echo "Open Font License 1.1: Rubik-OFL.txt and PromptFont-LICENSE.txt."
    echo
    echo "Libraries of the system it was built on, unchanged, in usr/lib, each"
    echo "under its own licence (copyright/ has the build system's notes for them,"
    echo "where it has any):"
    for lib in "$appdir"/usr/lib/*; do
        [ -e "$qt/lib/$(basename "$lib")" ] || echo "  $(basename "$lib")"
    done
} >"$licenses/BUNDLED.txt"
# Debian's and Ubuntu's copyright files, where the build system is one.
if command -v dpkg-query >/dev/null 2>&1; then
    for lib in "$appdir"/usr/lib/*; do
        name=$(basename "$lib")
        [ -e "$qt/lib/$name" ] && continue
        package=$(dpkg-query -S "*/$name" 2>/dev/null | head -n 1 | cut -d : -f 1)
        if [ -n "$package" ] && [ -f "/usr/share/doc/$package/copyright" ]; then
            mkdir -p "$licenses/copyright"
            cp "/usr/share/doc/$package/copyright" "$licenses/copyright/$package"
        fi
    done
fi

# Packed with the static runtime, which needs no libfuse2 on the system.
# appimagetool is an AppImage itself: unpacked to run, for where the build
# has no FUSE.
image=$out/zx-player-$version-x86_64.AppImage
rm -f "$image"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$deps/appimagetool" --no-appstream \
    --runtime-file "$deps/runtime" "$appdir" "$image"
[ -s "$image" ] || die "appimagetool made no $image"
echo "$image"
