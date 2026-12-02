#!/bin/sh
# Builds the AppImage, as the release workflow does (docs/packaging.md): the
# window and the daemon with Qt's own binaries ($QT_ROOT_DIR, Qt 6.8 or
# later with Qt Wayland Compositor), bundled by linuxdeploy and its Qt
# plugin, which must be on PATH as linuxdeploy and linuxdeploy-plugin-qt.
#
#   packaging/appimage/build.sh VERSION OUTDIR
set -eu

usage="usage: packaging/appimage/build.sh VERSION OUTDIR"
top=$(cd "$(dirname "$0")/../.." && pwd)
version=${1:?$usage}
mkdir -p "${2:?$usage}"
out=$(cd "$2" && pwd)
: "${QT_ROOT_DIR:?set QT_ROOT_DIR to the Qt to bundle}"
appdir=$(mktemp -d)/AppDir
app=io.github.Azalea224.ZxPlayer

CMAKE_PREFIX_PATH=$QT_ROOT_DIR sh "$top/packaging/build.sh" build /usr
sh "$top/packaging/build.sh" install "$appdir" /usr
# Inside an AppImage, the desktop entry names the binary, not a path.
sed -i 's|^Exec=.*|Exec=zx-player|' "$appdir/usr/share/applications/$app.desktop"
# The compositor's dmabuf integrations, which take Android's GPU buffers
# (docs/frontend.md, GPU buffers): linuxdeploy-plugin-qt deploys only the
# client side of Qt Wayland. It deploys their libraries with the rest.
plugins=$QT_ROOT_DIR/plugins/wayland-graphics-integration-server
mkdir -p "$appdir/usr/plugins/wayland-graphics-integration-server"
for p in linux-dmabuf-v1 linux-dmabuf-unstable-v1; do
    cp "$plugins/libqt-wayland-compositor-$p.so" "$appdir/usr/plugins/wayland-graphics-integration-server/"
done

export QMAKE=$QT_ROOT_DIR/bin/qmake
# The installed binaries have no path to Qt's own libraries, which aren't
# the system's.
export LD_LIBRARY_PATH="$QT_ROOT_DIR/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
# The window's QML is compiled into it, so name where it comes from.
export QML_SOURCES_PATHS=$top/frontend/qml
# The window is a Wayland compositor for Android, and a client of the
# desktop's, on Wayland or X11. The desktop's icon themes are SVG.
export EXTRA_QT_MODULES="waylandcompositor;svg"
# One Wayland platform plugin since Qt 6.12, two before.
if [ -e "$QT_ROOT_DIR/plugins/platforms/libqwayland.so" ]; then
    export EXTRA_PLATFORM_PLUGINS="libqwayland.so"
else
    export EXTRA_PLATFORM_PLUGINS="libqwayland-egl.so;libqwayland-generic.so"
fi
export LDAI_OUTPUT=$out/zx-player-$version-x86_64.AppImage
# No FUSE on CI machines: linuxdeploy's AppImages extract themselves.
export APPIMAGE_EXTRACT_AND_RUN=1
linuxdeploy --appdir "$appdir" \
    --executable "$appdir/usr/bin/zx-player" \
    --executable "$appdir/usr/bin/zx-playerd" \
    --executable "$appdir/usr/bin/zxctl" \
    --desktop-file "$appdir/usr/share/applications/$app.desktop" \
    --icon-file "$appdir/usr/share/icons/hicolor/scalable/apps/$app.svg" \
    --custom-apprun "$top/packaging/appimage/AppRun" \
    --plugin qt --output appimage
test -s "$LDAI_OUTPUT"
rm -rf "$(dirname "$appdir")"
