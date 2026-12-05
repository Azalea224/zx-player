#!/bin/sh
# Downloads what the AppImage's build needs and the repository doesn't
# carry (docs/packaging.md), each from its own project and at a pinned
# version:
#
#   DIR/qt/<version>/gcc_64   Qt, from Qt's own builds, through aqtinstall
#                             (PyPI), with Qt Wayland Compositor and the
#                             private headers the viewporter needs
#   DIR/appimagetool          the AppImage project's packer
#   DIR/runtime               its static type-2 runtime: no libfuse2 needed
#   DIR/fonts/*.ttf           Rubik and PromptFont, for inside the binary
#   DIR/licenses/*            their licences (SIL Open Font License 1.1)
#
#   packaging/appimage/fetch.sh DIR
#
# Every file is checked against the sha256 written here; Qt's archives are
# checked by aqtinstall against the checksums on Qt's server. What is
# already in DIR and passes is kept, so DIR can be a cache. Needs curl,
# sha256sum, unzip and pipx.
set -eu

usage="usage: packaging/appimage/fetch.sh DIR"
mkdir -p "${1:?$usage}"
dir=$(cd "$1" && pwd)

# 6.12 or later: Qt Wayland Compositor's linux-dmabuf-v1 integration takes
# Android's GPU buffers (docs/frontend.md, "GPU buffers").
QT_VERSION=6.12.1
AQT_VERSION=3.3.0

APPIMAGETOOL_URL=https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage
APPIMAGETOOL_SHA256=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
RUNTIME_URL=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

# Rubik, the variable font, from its project's repository at a fixed commit.
RUBIK=https://raw.githubusercontent.com/googlefonts/rubik/e337a5f69a9bea30e58d05bd40184d79cc099628
RUBIK_SHA256=1b3a7437ba2af80e465e773ed60c5036d1ba6ace492d89046dbcf18fb31e4e88
RUBIK_LICENSE_SHA256=472cbe7c25441df63e9c7864b43eb3c0f4b3df950c66a76224e6cfe1eae843fb
# PromptFont 1.10, its project's release: the archive, and the two files
# taken out of it.
PROMPTFONT_URL=https://github.com/Shinmera/promptfont/releases/download/v1.10/promptfont.zip
PROMPTFONT_ZIP_SHA256=8fbfd3fbdeecccbd8c73042679ec5d0573c591c0516e2a61170fd4fb9975ae7d
PROMPTFONT_SHA256=742889883800bac0b4540113b42e65df72057dcddda204a6400d86f3b7745ed2
PROMPTFONT_LICENSE_SHA256=6c18ad8456572e565054d86e8bc5f444e760f77624aed710b7ba828c03af51ae

for tool in curl sha256sum unzip pipx; do
    command -v "$tool" >/dev/null 2>&1 || {
        echo "packaging/appimage/fetch.sh: $tool not found on PATH" >&2
        exit 1
    }
done

# Whether FILE is there with the checksum SHA256.
has() {
    [ -f "$1" ] && echo "$2  $1" | sha256sum -c --status -
}

# get URL FILE SHA256: downloads unless FILE is there and right, and fails
# on anything else than the pinned bytes.
get() {
    has "$2" "$3" && return 0
    mkdir -p "$(dirname "$2")"
    curl -fsSL --retry 3 -o "$2.part" "$1"
    if ! has "$2.part" "$3"; then
        echo "packaging/appimage/fetch.sh: $1 isn't the file pinned here (sha256)" >&2
        rm -f "$2.part"
        exit 1
    fi
    mv "$2.part" "$2"
}

get "$APPIMAGETOOL_URL" "$dir/appimagetool" "$APPIMAGETOOL_SHA256"
chmod +x "$dir/appimagetool"
get "$RUNTIME_URL" "$dir/runtime" "$RUNTIME_SHA256"

get "$RUBIK/fonts/variable/Rubik%5Bwght%5D.ttf" "$dir/fonts/Rubik.ttf" "$RUBIK_SHA256"
get "$RUBIK/OFL.txt" "$dir/licenses/Rubik-OFL.txt" "$RUBIK_LICENSE_SHA256"
if ! has "$dir/fonts/promptfont.ttf" "$PROMPTFONT_SHA256" ||
    ! has "$dir/licenses/PromptFont-LICENSE.txt" "$PROMPTFONT_LICENSE_SHA256"; then
    get "$PROMPTFONT_URL" "$dir/promptfont.zip" "$PROMPTFONT_ZIP_SHA256"
    # Only the font and its licence: the archive has programs in it too.
    unzip -o -q -j "$dir/promptfont.zip" promptfont.ttf LICENSE.txt -d "$dir/promptfont"
    mv "$dir/promptfont/promptfont.ttf" "$dir/fonts/promptfont.ttf"
    mv "$dir/promptfont/LICENSE.txt" "$dir/licenses/PromptFont-LICENSE.txt"
    rmdir "$dir/promptfont"
    rm -f "$dir/promptfont.zip"
    has "$dir/fonts/promptfont.ttf" "$PROMPTFONT_SHA256"
    has "$dir/licenses/PromptFont-LICENSE.txt" "$PROMPTFONT_LICENSE_SHA256"
fi

qt=$dir/qt/$QT_VERSION/gcc_64
if [ ! -x "$qt/bin/qmake" ] || [ ! -e "$qt/lib/libQt6WaylandCompositor.so.$QT_VERSION" ]; then
    PIPX_HOME=$dir/pipx PIPX_BIN_DIR=$dir/pipx/bin pipx install --force "aqtinstall==$AQT_VERSION"
    # Base, Declarative, SVG, Wayland and Qt's own ICU, without the tools,
    # translations and documentation, and the compositor as a module.
    "$dir/pipx/bin/aqt" install-qt linux desktop "$QT_VERSION" linux_gcc_64 \
        --archives qtbase qtdeclarative qtsvg qtwayland icu -m qtwaylandcompositor --outputdir "$dir/qt"
fi
# The private headers the viewporter is built against (frontend/src/viewporter.cpp).
private=$qt/include/QtWaylandCompositor/$QT_VERSION/QtWaylandCompositor/private
if [ ! -f "$private/qwaylandsurface_p.h" ]; then
    echo "packaging/appimage/fetch.sh: Qt $QT_VERSION came without Qt Wayland Compositor's private headers" >&2
    exit 1
fi
echo "$qt"
