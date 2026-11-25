#!/usr/bin/env fish
# Install or uninstall the zx-player daemon for the current user.
#
#   ./install.fish              build + install binaries, unit and D-Bus file
#   ./install.fish --uninstall  remove all of the above
#
# The Waydroid session unit (zx-waydroid-session.service) is never touched:
# it is transient and independent of the daemon by design.

set -l repo (path resolve (status dirname))
set -l cargo_root $HOME/.cargo # must match ExecStart=%h/.cargo/bin/... in the unit
set -l unit_name zx-playerd.service
set -l bus_name io.github.Azalea224.ZxPlayer

set -q XDG_CONFIG_HOME; and set -l config_home $XDG_CONFIG_HOME; or set -l config_home $HOME/.config
set -q XDG_DATA_HOME; and set -l data_home $XDG_DATA_HOME; or set -l data_home $HOME/.local/share

set -l unit_src $repo/daemon/data/$unit_name
set -l unit_dst $config_home/systemd/user/$unit_name
set -l dbus_src $repo/daemon/data/$bus_name.service
set -l dbus_dst $data_home/dbus-1/services/$bus_name.service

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

echo
echo "Installed. The daemon starts on first use (D-Bus activation), e.g.:"
echo "    zxctl status"
echo "To also start it with the graphical session:"
echo "    systemctl --user enable $unit_name"
