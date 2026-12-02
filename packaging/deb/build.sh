#!/bin/sh
# Builds the .deb on Debian 13 (trixie) or newer, with the build's needs
# installed beforehand, as the release workflow does (docs/packaging.md).
#
#   packaging/deb/build.sh VERSION OUTDIR
#
# Its dependencies: the libraries the binaries link (dpkg-shlibdeps), the
# packages holding the QML modules the window imports, found by asking dpkg
# who owns each module that qmlimportscanner resolves, and what zx-player
# runs: Waydroid (from Waydroid's own repository on Debian and Ubuntu),
# curl, pkexec and systemd.
set -eu

usage="usage: packaging/deb/build.sh VERSION OUTDIR"
top=$(cd "$(dirname "$0")/../.." && pwd)
version=${1:?$usage}
mkdir -p "${2:?$usage}"
out=$(cd "$2" && pwd)
arch=$(dpkg --print-architecture)
stage=$(mktemp -d)
scratch=$(mktemp -d)

sh "$top/packaging/build.sh" build /usr
sh "$top/packaging/build.sh" install "$stage" /usr
bins="$stage/usr/bin/zx-player $stage/usr/bin/zx-playerd $stage/usr/bin/zxctl"
# shellcheck disable=SC2086 # three paths without spaces
strip --strip-unneeded $bins
# Debian keeps the license in the package's doc directory.
mv "$stage/usr/share/licenses/zx-player/LICENSE" "$stage/usr/share/doc/zx-player/copyright"
rm -r "$stage/usr/share/licenses"

mkdir "$scratch/debian"
printf 'Source: zx-player\n\nPackage: zx-player\nArchitecture: any\n' >"$scratch/debian/control"
# shellcheck disable=SC2086
libs=$(cd "$scratch" && dpkg-shlibdeps -O $bins | sed -n 's/^shlibs:Depends=//p')
[ -n "$libs" ] || { echo "$0: dpkg-shlibdeps found no libraries" >&2; exit 1; }

qmldir=$(qmake6 -query QT_INSTALL_QML)
scanner=$(qmake6 -query QT_HOST_LIBEXECS)/qmlimportscanner
"$scanner" -rootPath "$top/frontend/qml" -importPath "$qmldir" >"$scratch/imports.json"
python3 - "$scratch/imports.json" "$top/frontend/qml" >"$scratch/modules" <<'EOF'
import glob, json, re, sys
# Every module the window's files import, but its own (ZxPlayer.*), must
# resolve. The modules those import in turn count where they resolve: some
# are other platforms' (QtQuick.Controls' Windows and macOS styles).
direct = set()
for f in glob.glob(sys.argv[2] + "/*.qml"):
    direct |= set(re.findall(r"^import\s+([A-Za-z][\w.]*)", open(f).read(), re.M))
missing, paths = [], set()
for i in json.load(open(sys.argv[1])):
    if i.get("type") != "module" or i["name"].startswith("ZxPlayer"):
        continue
    if "path" in i:
        paths.add(i["path"])
    elif i["name"] in direct:
        missing.append(i["name"])
if missing:
    sys.exit("QML modules not installed for the build: " + ", ".join(sorted(missing)))
print("\n".join(sorted(paths)))
EOF
qml=$(while read -r path; do dpkg -S "$path/qmldir" | cut -d : -f 1; done <"$scratch/modules" |
    sort -u | paste -sd , | sed 's/,/, /g')
[ -n "$qml" ] || { echo "$0: no QML module packages found" >&2; exit 1; }

mkdir "$stage/DEBIAN"
cat >"$stage/DEBIAN/control" <<EOF
Package: zx-player
Version: $version-1
Architecture: $arch
Maintainer: Azalea224 <44225564+Azalea224@users.noreply.github.com>
Installed-Size: $(du -sk "$stage" | cut -f 1)
Depends: $libs, $qml, qt6-wayland, waydroid, curl, pkexec, systemd
Recommends: nftables
Section: utils
Priority: optional
Homepage: https://github.com/Azalea224/zx-player
Description: Android app manager for Linux, built on Waydroid
 zx-player runs, installs and removes Android apps through Waydroid, with
 Android in a window of its own: apps in tabs, taps, drags and keys, button
 mapping, and Android's images and graphics drivers from its settings.
EOF
deb=$out/zx-player_${version}-1_$arch.deb
dpkg-deb --root-owner-group --build "$stage" "$deb"
dpkg-deb --info "$deb" | sed -n '/Depends/p'
rm -rf "$stage" "$scratch"
