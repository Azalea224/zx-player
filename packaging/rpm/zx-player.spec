# zx-player for Fedora (docs/packaging.md). The release workflow builds it
# from the release's source tarball with packaging/rpm/build.sh.

# cargo's binaries carry no build IDs for a debuginfo package.
%global debug_package %{nil}

Name:           zx-player
Version:        0.1.0
Release:        1%{?dist}
Summary:        Android app manager for Linux, built on Waydroid
License:        GPL-3.0-or-later
URL:            https://github.com/Azalea224/zx-player
Source0:        %{url}/releases/download/%{version}/%{name}-%{version}.tar.gz

BuildRequires:  cargo
BuildRequires:  cmake
BuildRequires:  gcc-c++
BuildRequires:  ninja-build
BuildRequires:  systemd-rpm-macros
BuildRequires:  cmake(Qt6Core)
BuildRequires:  cmake(Qt6DBus)
BuildRequires:  cmake(Qt6Gui)
BuildRequires:  cmake(Qt6Qml)
BuildRequires:  cmake(Qt6Quick)
BuildRequires:  cmake(Qt6QuickControls2)
BuildRequires:  cmake(Qt6Widgets)
BuildRequires:  cmake(Qt6WaylandCompositor)
# The window's QML modules, which no library links.
Requires:       qt6-qtdeclarative
Requires:       qt6-qtwayland
Requires:       waydroid
Requires:       curl
Requires:       polkit
Requires:       systemd
Recommends:     nftables

%description
zx-player runs, installs and removes Android apps through Waydroid, with
Android in a window of its own: apps in tabs, taps, drags and keys, button
mapping, and Android's images and graphics drivers from its settings.

%prep
%autosetup

%build
sh packaging/build.sh build %{_prefix}

%install
sh packaging/build.sh install %{buildroot} %{_prefix}
# %%license and %%doc put these where Fedora keeps them.
rm -r %{buildroot}%{_datadir}/licenses %{buildroot}%{_docdir}/%{name}

%files
%license LICENSE
%doc README.md
%{_bindir}/zx-player
%{_bindir}/zx-playerd
%{_bindir}/zxctl
%{_userunitdir}/zx-playerd.service
%{_datadir}/dbus-1/services/io.github.Azalea224.ZxPlayer.service
%{_datadir}/applications/io.github.Azalea224.ZxPlayer.desktop
%{_datadir}/icons/hicolor/scalable/apps/io.github.Azalea224.ZxPlayer.svg

%changelog
* Wed Dec 02 2026 Azalea224 <44225564+Azalea224@users.noreply.github.com> - 0.1.0-1
- The first release
