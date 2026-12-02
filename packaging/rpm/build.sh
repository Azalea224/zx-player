#!/bin/sh
# Builds the RPM from the release's source tarball on Fedora, with the spec's
# BuildRequires installed beforehand (dnf builddep), as the release workflow
# does (docs/packaging.md).
#
#   packaging/rpm/build.sh TARBALL OUTDIR
set -eu

usage="usage: packaging/rpm/build.sh TARBALL OUTDIR"
here=$(cd "$(dirname "$0")" && pwd)
tarball=$(realpath "${1:?$usage}")
mkdir -p "${2:?$usage}"
out=$(cd "$2" && pwd)

top=$(mktemp -d)
rpmbuild -bb --define "_topdir $top" --define "_sourcedir $(dirname "$tarball")" \
    "$here/zx-player.spec"
find "$top/RPMS" -name '*.rpm' -exec cp {} "$out/" \;
for rpm in "$out"/*.rpm; do
    rpm -qp --requires "$rpm" | sed "s|^|$(basename "$rpm") requires |"
done
rm -rf "$top"
