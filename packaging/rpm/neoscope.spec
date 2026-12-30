Name:           neoscope
Version:        1.2.4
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
cargo build --manifest-path rs/Cargo.toml --release --workspace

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
for manifest in %{buildroot}%{_datadir}/neoscope/extras/*/plugin.json; do
  [ -f "${manifest}" ] || continue
  id="$(basename "$(dirname "${manifest}")")"
  exec_name="$(sed -n 's/.*"exec"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "${manifest}" | head -n 1)"
  if [ -n "${exec_name}" ] && [ -f "rs/target/release/${exec_name}" ]; then
    install -Dpm 0755 "rs/target/release/${exec_name}" "%{buildroot}%{_libdir}/neoscope/${id}/${exec_name}"
    ln -sfn "%{_libdir}/neoscope/${id}/${exec_name}" "%{buildroot}%{_datadir}/neoscope/extras/${id}/${exec_name}"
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
