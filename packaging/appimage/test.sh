#!/bin/sh
# The AppImage's automated start (docs/packaging.md), as the release
# workflow runs it in a container of each base: no screen
# (QT_QPA_PLATFORM=offscreen), no Waydroid, a session bus of its own.
#
#   packaging/appimage/test.sh APPIMAGE FAKE_DAEMON
#
# FAKE_DAEMON is build.sh's zx-fake-daemon, the tests' stand-in daemon. It
# checks that
#   1. every library the files inside need is inside or on this system;
#   2. beside a daemon on the bus (the stand-in), the window starts, takes
#      its bus name, loads its QML and its own fonts, stays up, and AppRun
#      starts no second daemon;
#   3. on a bus without one, AppRun starts the daemon inside, `zxctl` inside
#      reaches it, and ending the AppImage ends both.
# "It starts" is all this says: nothing here draws, and no Android runs.
# Made for a container without Waydroid. Where Waydroid is installed, the
# daemon of part 3 would find its command and ask it for its state.
#
# The AppImage unpacks itself to run (APPIMAGE_EXTRACT_AND_RUN): containers
# have no FUSE. Needs dbus-run-session, dbus-send, setsid and ldd.
set -eu

usage="usage: packaging/appimage/test.sh APPIMAGE FAKE_DAEMON"
top=$(cd "$(dirname "$0")/../.." && pwd)
window=io.github.Azalea224.ZxPlayer.Window
daemon=io.github.Azalea224.ZxPlayer

fail() {
    echo "packaging/appimage/test.sh: FAILED: $*" >&2
    # Nothing of a failed start is left running.
    [ -z "${session-}" ] || kill -s TERM -- "-$session" 2>/dev/null || true
    [ -z "${fake_pid-}" ] || kill "$fake_pid" 2>/dev/null || true
    for log in "$work"/*.log; do
        [ -s "$log" ] || continue
        echo "--- $log" >&2
        cat "$log" >&2
    done
    exit 1
}
# Whether NAME has an owner on the session bus.
owned() {
    dbus-send --session --print-reply --dest=org.freedesktop.DBus /org/freedesktop/DBus \
        org.freedesktop.DBus.NameHasOwner "string:$1" 2>/dev/null | grep -q 'boolean true'
}
unowned() {
    ! owned "$1"
}
# await SECONDS COMMAND...: until the command succeeds.
await() {
    n=$(($1 * 5))
    shift
    while ! "$@"; do
        n=$((n - 1))
        [ "$n" -gt 0 ] || return 1
        sleep 0.2
    done
}
gone() {
    ! kill -0 "$1" 2>/dev/null
}
# The AppImage as a session of its own, so that all of it can be ended.
start() {
    APPIMAGE_EXTRACT_AND_RUN=1 QT_QPA_PLATFORM=offscreen \
        QT_LOGGING_RULES='zxplayer.fonts.debug=true' setsid "$appimage" >"$1" 2>&1 &
    session=$!
}
stop() {
    kill -s TERM -- "-$session" 2>/dev/null || true
    await 10 gone "$session" || fail "the AppImage didn't end when told to"
}
# What a start must not have said: a QML module, a plugin, a library or
# the keyboard layouts missing.
quiet() {
    said='is not installed|Type .* unavailable|QQmlApplicationEngine failed'
    said="$said|Cannot load library|could not find or load|error while loading|No such file"
    said="$said|Failed to create a XKB context"
    if grep -E "$said" "$1"; then
        fail "the window complained"
    fi
}

if [ "${1-}" = --beside-a-daemon ]; then
    work=$2 appimage=$3 fake=$4
    LD_LIBRARY_PATH=$work/squashfs-root/usr/lib "$fake" >"$work/fake-daemon.log" 2>&1 &
    fake_pid=$!
    await 10 owned "$daemon" || fail "the stand-in daemon didn't come up"
    start "$work/beside.log"
    await 60 owned "$window" || fail "the window didn't take its bus name"
    sleep 5
    owned "$window" || fail "the window didn't stay up"
    quiet "$work/beside.log"
    for font in Rubik PromptFont; do
        grep 'fonts inside the binary' "$work/beside.log" | grep -q "\"$font\"" ||
            fail "$font isn't inside the window's binary"
    done
    # The daemon says so when it serves, and when it is refused the name.
    if grep -q 'serving\|claiming' "$work/beside.log"; then
        fail "AppRun started a second daemon"
    fi
    stop
    kill "$fake_pid" 2>/dev/null || true
    exit 0
fi
if [ "${1-}" = --alone ]; then
    work=$2 appimage=$3
    start "$work/alone.log"
    await 60 owned "$daemon" || fail "AppRun didn't start the daemon inside"
    await 60 owned "$window" || fail "the window didn't take its bus name"
    APPIMAGE_EXTRACT_AND_RUN=1 "$appimage" zxctl status >"$work/zxctl.log" 2>&1 ||
        fail "zxctl inside didn't reach the daemon"
    grep -q '^state' "$work/zxctl.log" || fail "zxctl status said no state"
    quiet "$work/alone.log"
    stop
    await 10 unowned "$daemon" || fail "the daemon inside outlived the AppImage"
    exit 0
fi

appimage=$(realpath "${1:?$usage}")
fake=$(realpath "${2:?$usage}")
for tool in dbus-run-session dbus-send setsid ldd; do
    command -v "$tool" >/dev/null 2>&1 || {
        echo "packaging/appimage/test.sh: $tool not found on PATH" >&2
        exit 1
    }
done
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# Nothing of the user's: settings, caches and the unpacked AppImage all
# go under the scratch directory.
export HOME="$work/home" XDG_CONFIG_HOME="$work/home/config" XDG_CACHE_HOME="$work/home/cache"
export XDG_DATA_HOME="$work/home/data" XDG_RUNTIME_DIR="$work/run" TMPDIR="$work/tmp"
mkdir -p "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME" "$XDG_DATA_HOME" "$XDG_RUNTIME_DIR" "$TMPDIR"
chmod 700 "$XDG_RUNTIME_DIR"
unset WAYLAND_DISPLAY DISPLAY APPIMAGE APPDIR

# 1. Unpacked once, for a look inside and for the stand-in daemon's Qt.
(cd "$work" && "$appimage" --appimage-extract >/dev/null) || fail "the AppImage didn't unpack"
find "$work/squashfs-root/usr" -type f \( -name '*.so*' -o -path '*/usr/bin/zx*' \) |
    while read -r file; do
        ldd "$file" 2>/dev/null | sed -n "s|^\t\(.*\) => not found|$file needs \1|p"
    done >"$work/missing.log"
[ ! -s "$work/missing.log" ] || fail "libraries that are neither inside nor on this system"

# 2 and 3, each on a session bus of its own.
bus="dbus-run-session --config-file=$top/frontend/tests/session.conf --"
$bus sh "$0" --beside-a-daemon "$work" "$appimage" "$fake"
# The daemon asks the system bus for Waydroid's service: a container has
# no such bus, so an empty one of the same kind stands in for it.
$bus sh -c 'DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS exec "$@"' sh \
    $bus sh "$0" --alone "$work" "$appimage"
echo "packaging/appimage/test.sh: the AppImage starts here ($(ldd --version 2>&1 | head -n 1))"
