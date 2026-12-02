#!/bin/sh
# The release's version: daemon/Cargo.toml's, which every other place that
# names it must repeat (docs/packaging.md). With a tag, also checks that the
# tag names it, with or without a leading "v".
#
#   packaging/version.sh [TAG]    prints version=X.Y.Z, or says what differs
set -eu

top=$(cd "$(dirname "$0")/.." && pwd)
fail() {
    echo "packaging/version.sh: $*" >&2
    exit 1
}

v=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' "$top/daemon/Cargo.toml" | head -n 1)
[ -n "$v" ] || fail "no version in daemon/Cargo.toml"
grep -q "^project(zx-player VERSION $v " "$top/frontend/CMakeLists.txt" ||
    fail "frontend/CMakeLists.txt's project() isn't at $v"
awk -v v="$v" '$0 == "name = \"zx-player-daemon\"" { getline; ok = ($0 == "version = \"" v "\"") }
    END { exit !ok }' "$top/daemon/Cargo.lock" ||
    fail "daemon/Cargo.lock isn't at $v (cargo update -p zx-player-daemon)"
grep -q "^pkgver=$v\$" "$top/packaging/arch/PKGBUILD" ||
    fail "packaging/arch/PKGBUILD's pkgver isn't $v"
grep -q "^pkgver=$v\$" "$top/packaging/arch/zx-player-bin/PKGBUILD" ||
    fail "packaging/arch/zx-player-bin/PKGBUILD's pkgver isn't $v"
grep -Eq "^## $v( |\$)" "$top/CHANGELOG.md" ||
    fail "CHANGELOG.md has no section for $v"
if [ $# -gt 0 ] && [ "${1#v}" != "$v" ]; then
    fail "tag $1 doesn't name version $v"
fi
echo "version=$v"
