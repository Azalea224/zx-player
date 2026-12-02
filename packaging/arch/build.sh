#!/bin/sh
# Builds the Arch package from the release's source tarball, as the release
# workflow does (docs/packaging.md): makepkg, as a user of its own when run
# as root, with the build's needs installed beforehand. The PKGBUILD goes
# beside the package with the tarball's checksum filled in.
#
#   packaging/arch/build.sh TARBALL OUTDIR
set -eu

here=$(cd "$(dirname "$0")" && pwd)
tarball=$(realpath "${1:?usage: packaging/arch/build.sh TARBALL OUTDIR}")
mkdir -p "${2:?usage: packaging/arch/build.sh TARBALL OUTDIR}"
out=$(cd "$2" && pwd)

work=$(mktemp -d)
cp "$here/PKGBUILD" "$tarball" "$work/"
sum=$(sha256sum "$tarball" | cut -d ' ' -f 1)
sed -i "s/^sha256sums=.*/sha256sums=('$sum')/" "$work/PKGBUILD"

# --nodeps: Waydroid comes from the AUR, which makepkg can't install. The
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
rm -rf "$work"
