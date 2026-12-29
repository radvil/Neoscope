Name:           neoscope
Version:        1.2.3
Release:        1%{?dist}
Summary:        Keyboard-driven launcher/command palette for Linux

License:        MIT
URL:            https://github.com/radvil/Neoscope
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  rust
BuildRequires:  cargo
BuildRequires:  gcc-c++
BuildRequires:  qt6-qtbase-devel
BuildRequires:  qt6-qtdeclarative-devel
BuildRequires:  systemd-rpm-macros

Requires:       qt6-qtbase
Requires:       qt6-qtdeclarative
Requires:       systemd

# Prevent debugsource/debugsubpackages issues for mixed Rust/C++/asset tree.
%global debug_package %{nil}

%description
Neoscope is a fast keyboard-driven launcher/command palette for Linux (KDE
Plasma focused), written in Rust with a Qt/QML GUI. It includes a daemon + CLI,
a GUI overlay, and a JSONL plugin system with bundled extra plugins.

%prep
%autosetup -n %{name}-%{version}

%build
cargo build --manifest-path rs/Cargo.toml --release \
  -p neoscope -p neoscope-gui \
  -p neoscope-plugin-calculator -p neoscope-plugin-google -p neoscope-plugin-youtube \
  -p neoscope-plugin-emoji -p neoscope-plugin-converter -p neoscope-plugin-window \
  -p neoscope-plugin-audio -p neoscope-plugin-theme -p neoscope-plugin-commandline \
  -p neoscope-plugin-qmlslot-demo -p neoscope-plugin-color -p neoscope-plugin-tmux \
  -p neoscope-plugin-clipboard

%install
rm -rf %{buildroot}

# Binaries (separated: CLI/daemon + GUI)
install -Dpm 0755 rs/target/release/neoscope %{buildroot}%{_bindir}/neoscope
install -Dpm 0755 rs/target/release/neoscope-gui %{buildroot}%{_bindir}/neoscope-gui

# Shared data (UI, colorschemes, default config, plugin manifests/assets)
install -d %{buildroot}%{_datadir}/neoscope/ui
install -d %{buildroot}%{_datadir}/neoscope/colorschemes
install -d %{buildroot}%{_datadir}/neoscope/extras
cp -R assets/ui/. %{buildroot}%{_datadir}/neoscope/ui/
cp -R assets/colorschemes/. %{buildroot}%{_datadir}/neoscope/colorschemes/
install -Dpm 0644 assets/config.json %{buildroot}%{_datadir}/neoscope/config.json
cp -R extras/. %{buildroot}%{_datadir}/neoscope/extras/

# Plugin programs (CPU-dependent) under libdir; symlink into share extras dirs
# so core discovers manifest+exec in the same plugin dir without wrappers.
for bin in calculator google youtube emoji converter window audio theme commandline qmlslot-demo color tmux clipboard; do
  if [ -f "rs/target/release/${bin}" ]; then
    install -Dpm 0755 "rs/target/release/${bin}" "%{buildroot}%{_libdir}/neoscope/${bin}/${bin}"
    if [ -d "%{buildroot}%{_datadir}/neoscope/extras/${bin}" ]; then
      ln -sfn "%{_libdir}/neoscope/${bin}/${bin}" "%{buildroot}%{_datadir}/neoscope/extras/${bin}/${bin}"
    fi
  fi
done

# systemd user service (packaged path)
install -d %{buildroot}%{_userunitdir}
cat > %{buildroot}%{_userunitdir}/neoscope.service << 'UNIT'
[Unit]
Description=Neoscope daemon
Documentation=https://github.com/radvil/Neoscope

[Service]
Type=simple
ExecStart=/usr/bin/neoscope daemon
Restart=on-failure
RestartSec=1

[Install]
WantedBy=default.target
UNIT
chmod 0644 %{buildroot}%{_userunitdir}/neoscope.service

%post
%systemd_user_post neoscope.service

%preun
%systemd_user_preun neoscope.service

%postun
%systemd_user_postun_with_restart neoscope.service

%files
%doc README.md
%{_bindir}/neoscope
%{_bindir}/neoscope-gui
%{_datadir}/neoscope/
%{_libdir}/neoscope/
%{_userunitdir}/neoscope.service

%changelog
* Sat Dec 28 2026 Neoscope Contributors <noreply@example.com> - 1.0.0-1
- Initial RPM packaging (separated binaries, systemd user service)
