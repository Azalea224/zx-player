#!/bin/sh
# Builds the Arch package from the release's source tarball, as the release
# workflow does (docs/packaging.md): makepkg, as a user of its own when run
# as root, with the build's needs installed beforehand. Beside the package
# go the PKGBUILD with the tarball's checksum filled in, zx-player-bin's
# PKGBUILD for this very build (zx-player-bin.PKGBUILD), and QT_VERSION, the
# Qt it was built with.
#
#   packaging/arch/build.sh TARBALL OUTDIR [PKGREL]
#
# PKGREL (the PKGBUILD's unless given) is raised for a rebuild of the same
# version, after Arch's Qt changed.
set -eu

usage="usage: packaging/arch/build.sh TARBALL OUTDIR [PKGREL]"
here=$(cd "$(dirname "$0")" && pwd)
tarball=$(realpath "${1:?$usage}")
mkdir -p "${2:?$usage}"
out=$(cd "$2" && pwd)
rel=${3:-$(sed -n 's/^pkgrel=//p' "$here/PKGBUILD")}
case $rel in
'' | *[!0-9]*)
    echo "packaging/arch/build.sh: PKGREL must be a number, not '$rel'" >&2
    exit 2
    ;;
esac

work=$(mktemp -d)
cp "$here/PKGBUILD" "$tarball" "$work/"
sum=$(sha256sum "$tarball" | cut -d ' ' -f 1)
sed -i -e "s/^sha256sums=.*/sha256sums=('$sum')/" -e "s/^pkgrel=.*/pkgrel=$rel/" "$work/PKGBUILD"

# --nodeps: the build's needs are installed beforehand, and the run-time
# ones, Waydroid among them, aren't needed to build (the flag dates from
# when Waydroid was only in the AUR). The
# package is a .pkg.tar.gz, which pacman installs like its default .zst.
build="cd '$work' && PKGEXT=.pkg.tar.gz makepkg --nodeps --noconfirm"
if [ "$(id -u)" = 0 ]; then
    id builder >/dev/null 2>&1 || useradd --create-home builder
    chown -R builder "$work"
    su builder -c "$build"
else
    sh -c "$build"
fi
cp "$work"/*.pkg.tar.gz "$work/PKGBUILD" "$out/"

# The Qt it was built with, which zx-player-bin's PKGBUILD records and the
# rebuild workflow compares with Arch's.
qt=$(pacman -Q qt6-wayland | sed 's/^[^ ]* //; s/^[0-9]*://; s/-[^-]*$//')
[ -n "$qt" ]
echo "$qt" >"$out/QT_VERSION"
ver=$(sed -n 's/^pkgver=//p' "$here/PKGBUILD")
pkg=$out/zx-player-$ver-$rel-x86_64.pkg.tar.gz
[ -f "$pkg" ]
binsum=$(sha256sum "$pkg" | cut -d ' ' -f 1)
sed -e "s/^pkgver=.*/pkgver=$ver/" -e "s/^pkgrel=.*/pkgrel=$rel/" \
    -e "s/^_qtver=.*/_qtver=$qt/" -e "s/^sha256sums=.*/sha256sums=('$binsum')/" \
    "$here/zx-player-bin/PKGBUILD" >"$out/zx-player-bin.PKGBUILD"
rm -rf "$work"
