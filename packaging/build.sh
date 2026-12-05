#!/bin/sh
# Builds zx-player for a package and installs it into a staging directory
# (docs/packaging.md).
#
#   packaging/build.sh build [PREFIX]            the daemon (cargo) and the
#                                                window (CMake), release
#   packaging/build.sh install DESTDIR [PREFIX]  both, under DESTDIR/PREFIX
#
# PREFIX is /usr unless given. The window's desktop entry names its binary by
# the full path under PREFIX, so build and install with the same PREFIX. The
# build goes into $ZX_BUILD_DIR (build/package in the tree by default), and
# $CMAKE_BUILD_TYPE (Release by default) lets a distribution use only its
# own compiler flags. $ZX_CMAKE_ARGS, split at spaces, are more options for
# the window's CMake, after these: the AppImage's (packaging/appimage).
# The window's QML isn't compiled ahead of time: Qt compiles it when the
# window first starts (frontend/CMakeLists.txt).
set -eu

top=$(cd "$(dirname "$0")/.." && pwd)
out=${ZX_BUILD_DIR:-$top/build/package}
usage="usage: packaging/build.sh build [PREFIX] | install DESTDIR [PREFIX]"

case ${1-} in
build)
    prefix=${2:-/usr}
    CARGO_TARGET_DIR=$out/cargo cargo build --release --locked \
        --manifest-path "$top/daemon/Cargo.toml"
    generator=
    if command -v ninja >/dev/null 2>&1; then
        generator=Ninja
    fi
    cmake -S "$top/frontend" -B "$out/frontend" ${generator:+-G "$generator"} \
        -DCMAKE_BUILD_TYPE="${CMAKE_BUILD_TYPE:-Release}" \
        -DBUILD_TESTING=OFF -DZX_QML_CACHEGEN=OFF -DCMAKE_INSTALL_PREFIX="$prefix" \
        ${ZX_CMAKE_ARGS-}
    cmake --build "$out/frontend"
    ;;
install)
    dest=${2:?$usage}
    case $dest in
    /*) ;;
    *) dest=$PWD/$dest ;;
    esac
    prefix=${3:-/usr}
    DESTDIR=$dest cmake --install "$out/frontend"
    install -Dm755 "$out/cargo/release/zx-playerd" "$dest$prefix/bin/zx-playerd"
    install -Dm755 "$out/cargo/release/zxctl" "$dest$prefix/bin/zxctl"
    # The daemon's user unit, which D-Bus activation starts, runs it from
    # PREFIX instead of ~/.cargo/bin (install.fish's).
    unit=$dest$prefix/lib/systemd/user/zx-playerd.service
    mkdir -p "$(dirname "$unit")"
    sed "s|^ExecStart=%h/.cargo/bin/|ExecStart=$prefix/bin/|" \
        "$top/daemon/data/zx-playerd.service" >"$unit"
    chmod 644 "$unit"
    if ! grep -q "^ExecStart=$prefix/bin/zx-playerd\$" "$unit"; then
        echo "packaging/build.sh: $unit doesn't start $prefix/bin/zx-playerd" >&2
        exit 1
    fi
    install -Dm644 "$top/daemon/data/io.github.Azalea224.ZxPlayer.service" \
        "$dest$prefix/share/dbus-1/services/io.github.Azalea224.ZxPlayer.service"
    install -Dm644 "$top/LICENSE" "$dest$prefix/share/licenses/zx-player/LICENSE"
    install -Dm644 "$top/README.md" "$dest$prefix/share/doc/zx-player/README.md"
    ;;
*)
    echo "$usage" >&2
    exit 2
    ;;
esac
