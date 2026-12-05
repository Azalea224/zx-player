#!/bin/sh
# The release workflow's AppImage jobs by hand, in podman containers
# (docs/packaging.md): the build on Ubuntu 24.04, then the automated start
# and the daemon's tests on Ubuntu 24.04, Debian 13, Fedora 44 and Arch.
#
#   packaging/appimage/podman.sh OUTDIR [build | start | all]
#
# It builds the last commit (`git archive HEAD`), not the working tree,
# which is mounted nowhere. OUTDIR gets what build.sh makes and a log per
# step. Downloads, Rust and the build directories are kept between runs in
# podman volumes named zx-player-appimage-*: `podman volume rm` them for a
# build from nothing.
set -eu

usage="usage: packaging/appimage/podman.sh OUTDIR [build | start | all]"
top=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "${1:?$usage}"
out=$(cd "$1" && pwd)
what=${2:-all}
for tool in podman git tar; do
    command -v "$tool" >/dev/null 2>&1 || {
        echo "packaging/appimage/podman.sh: $tool not found on PATH" >&2
        exit 1
    }
done
version=$(sh "$top/packaging/version.sh" | sed 's/^version=//')
volume=zx-player-appimage
rust='export CARGO_HOME=/cache/cargo RUSTUP_HOME=/cache/rustup PATH=/cache/cargo/bin:$PATH'

# The source as a release has it, in a volume of its own.
podman volume create --ignore "$volume-src" >/dev/null
git -C "$top" archive HEAD | podman run --rm -i -v "$volume-src:/src" \
    docker.io/library/ubuntu:24.04 sh -c 'rm -rf /src/* /src/.[!.]* && tar -x -C /src'

case $what in
build | all)
    echo "building on ubuntu:24.04 (log: $out/build.log)"
    podman run --rm -v "$volume-src:/src:ro" -v "$volume-build:/cache" -v "$out:/out" \
        docker.io/library/ubuntu:24.04 sh -c "set -e; $rust
            sh /src/packaging/appimage/hosts.sh build
            sh /src/packaging/appimage/fetch.sh /cache/deps
            ZX_BUILD_DIR=/cache/build sh /src/packaging/appimage/build.sh $version /cache/deps /out" \
        >"$out/build.log" 2>&1 || {
        tail -n 30 "$out/build.log"
        echo "packaging/appimage/podman.sh: the build failed" >&2
        exit 1
    }
    ;;
start) ;;
*)
    echo "$usage" >&2
    exit 2
    ;;
esac
[ "$what" = build ] && exit 0

image=$out/zx-player-$version-x86_64.AppImage
[ -f "$image" ] && [ -f "$out/zx-fake-daemon" ] || {
    echo "packaging/appimage/podman.sh: no AppImage in $out (build first)" >&2
    exit 1
}
failed=
for base in ubuntu:24.04 debian:13 fedora:44 archlinux:latest; do
    name=${base%%:*}
    echo "starting on $base (log: $out/start-$name.log)"
    if podman run --rm -v "$volume-src:/src:ro" -v "$volume-$name:/cache" -v "$out:/out:ro" \
        "docker.io/library/$base" sh -c "set -e; $rust
            sh /src/packaging/appimage/hosts.sh start
            sh /src/packaging/appimage/test.sh /out/zx-player-$version-x86_64.AppImage /out/zx-fake-daemon
            CARGO_TARGET_DIR=/cache/target cargo test --locked --manifest-path /src/daemon/Cargo.toml" \
        >"$out/start-$name.log" 2>&1; then
        echo "  $base: the AppImage starts, the daemon's tests pass"
    else
        tail -n 30 "$out/start-$name.log"
        echo "  $base: FAILED"
        failed="$failed $base"
    fi
done
[ -z "$failed" ] || {
    echo "packaging/appimage/podman.sh: failed on$failed" >&2
    exit 1
}
