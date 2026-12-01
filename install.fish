#!/usr/bin/env fish
# Install or uninstall zx-player for the current user: the daemon and the
# frontend.
#
#   ./install.fish              build + install the daemon's binaries, unit and
#                               D-Bus file, and the frontend
#   ./install.fish --uninstall  remove all of the above
#
# The daemon goes into ~/.cargo/bin, the frontend into ~/.local/bin, with its
# desktop entry and icon in $XDG_DATA_HOME (by default ~/.local/share).
#
# The Waydroid session unit (zx-waydroid-session.service) is never touched:
# it is transient and independent of the daemon by design.

set -l repo (path resolve (status dirname))
set -l cargo_root $HOME/.cargo # must match ExecStart=%h/.cargo/bin/... in the unit
set -l prefix $HOME/.local # the frontend's
set -l unit_name zx-playerd.service
set -l bus_name io.github.Azalea224.ZxPlayer

set -q XDG_CONFIG_HOME; and set -l config_home $XDG_CONFIG_HOME; or set -l config_home $HOME/.config
set -q XDG_DATA_HOME; and set -l data_home $XDG_DATA_HOME; or set -l data_home $HOME/.local/share

set -l unit_src $repo/daemon/data/$unit_name
set -l unit_dst $config_home/systemd/user/$unit_name
set -l dbus_src $repo/daemon/data/$bus_name.service
set -l dbus_dst $data_home/dbus-1/services/$bus_name.service
# What the frontend's `cmake --install` puts where (frontend/CMakeLists.txt).
# The install checks that the list is complete.
set -l frontend_files $prefix/bin/zx-player \
    $data_home/applications/$bus_name.desktop \
    $data_home/icons/hicolor/scalable/apps/$bus_name.svg

function step
    set_color --bold blue
    echo "==> $argv"
    set_color normal
end

function die
    set_color red
    echo "error: $argv" >&2
    set_color normal
    exit 1
end

function reload_managers
    step "Reloading systemd user manager and session bus"
    systemctl --user daemon-reload; or die "systemctl --user daemon-reload failed"
    busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig
    or die "session bus ReloadConfig failed"
end

if contains -- --uninstall $argv
    step "Stopping and disabling $unit_name"
    systemctl --user disable --now $unit_name 2>/dev/null; or true

    step "Removing $unit_dst and $dbus_dst"
    rm -f -- $unit_dst $dbus_dst

    reload_managers

    step "Uninstalling binaries from $cargo_root/bin"
    cargo uninstall --root $cargo_root zx-player-daemon; or echo "(binaries were not installed)"

    step "Removing the frontend"
    for f in $frontend_files
        test -e $f; and echo $f
    end
    rm -f -- $frontend_files

    echo "Uninstalled. A running Waydroid session (if any) was left alone."
    exit 0
end

if test (count $argv) -gt 0
    die "unknown argument(s): $argv (usage: install.fish [--uninstall])"
end

# Sanity checks on what we are about to install.
grep -q '^ExecStart=%h/' $unit_src; or die "$unit_src: ExecStart must use %h"
grep -Eq '^[^#]*~' $unit_src; and die "$unit_src: uses ~ (systemd does not expand it); use %h"
grep -q '^SystemdService='$unit_name'$' $dbus_src; or die "$dbus_src: missing SystemdService=$unit_name"
command -q cargo; or die "cargo not found on PATH"
command -q cmake; or die "cmake not found on PATH (the frontend needs CMake, and Qt 6.8 or later with Qt Wayland Compositor)"

step "Building and installing zx-playerd and zxctl into $cargo_root/bin"
cargo install --locked --root $cargo_root --path $repo/daemon; or die "cargo install failed"

step "Installing $unit_dst"
install -Dm644 $unit_src $unit_dst; or die "copying unit failed"

step "Installing $dbus_dst"
install -Dm644 $dbus_src $dbus_dst; or die "copying D-Bus service file failed"

reload_managers

# Pick up the new binary if the daemon is already running. The Waydroid
# session runs in its own unit and survives this.
systemctl --user try-restart $unit_name

# The frontend, in a build directory of its own, without its tests. Its data
# files follow XDG_DATA_HOME, like the D-Bus file.
step "Building the frontend"
set -l build (mktemp -d); or die "mktemp failed"
set -l generator
command -q ninja; and set generator -G Ninja
if not cmake -S $repo/frontend -B $build $generator -DCMAKE_BUILD_TYPE=Release \
        -DBUILD_TESTING=OFF -DCMAKE_INSTALL_PREFIX=$prefix -DCMAKE_INSTALL_DATADIR=$data_home >/dev/null
    rm -rf -- $build
    die "configuring the frontend failed (it needs Qt 6.8 or later with Qt Wayland Compositor, e.g. qt6-wayland). The daemon is installed."
end
if not cmake --build $build
    rm -rf -- $build
    die "building the frontend failed. The daemon is installed."
end

step "Installing the frontend into $prefix/bin and $data_home"
if not cmake --install $build
    rm -rf -- $build
    die "installing the frontend failed. The daemon is installed."
end
# --uninstall removes $frontend_files: they must be what was installed.
set -l installed (sort $build/install_manifest.txt)
set -l expected (printf '%s\n' $frontend_files | sort)
rm -rf -- $build
test "$installed" = "$expected"
or die "the frontend installed other files than --uninstall would remove: $installed"

echo
echo "Installed. Open zx-player from your app launcher, or run:"
echo "    $prefix/bin/zx-player"
echo "The daemon starts on first use (D-Bus activation), e.g. with zx-player or:"
echo "    zxctl status"
echo "To also start it with the graphical session:"
echo "    systemctl --user enable $unit_name"
