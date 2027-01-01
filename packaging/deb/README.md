# Debian/Ubuntu packaging (.deb)

This directory contains Debian packaging for Neoscope (separated binaries).

## Layout (installed)

- Binaries: `/usr/bin/neoscope`, `/usr/bin/neoscope-gui`
- Shared data: `/usr/share/neoscope/` (`ui/`, `colorschemes/`, `config.json`, `builtin/` plugin manifests/assets)
- Plugin programs (CPU-dependent): `/usr/lib/neoscope/<plugin>/<plugin>` (symlinked into `/usr/share/neoscope/builtin/<plugin>/` for discovery)
- systemd user unit: `/usr/lib/systemd/user/neoscope.service`

User config/plugins remain in `~/.config/neoscope/`.

## Qt version caveat

Neoscope is built against Qt 6 (QML/Quick) via cxx-qt 0.8. Use a distro with a recent Qt 6 stack.

- Recommended: Ubuntu 24.04+ / Debian 13+ (or distros with Qt 6.4+ and matching QML modules).
- Ubuntu 22.04 / older Debian Qt 6.2 stacks may be missing required QML modules or be incompatible; verify before packaging (`qt6-declarative-dev` + QML modules available, GUI launches).

Check Qt version on the target/build machine:

```bash
qmake6 -query QT_VERSION || qtpaths6 --qt-version
```

## Build locally (dpkg-buildpackage)

```bash
# deps (Debian/Ubuntu)
sudo apt-get update
sudo apt-get install -y build-essential debhelper cargo rustc pkg-config \
  qt6-base-dev qt6-declarative-dev qt6-declarative-private-dev libgl1-mesa-dev \
  qml6-module-qtquick qml6-module-qtquick-controls qml6-module-qtquick-layouts \
  qml6-module-qtquick-window qml6-module-qtquick-templates

# from repo root: dpkg-buildpackage expects debian/ at source root
cp -r packaging/deb/debian ./debian
dpkg-buildpackage -us -uc -b
# resulting .deb is created in parent directory: ../neoscope_1.0.0-1_*.deb
```

Clean up copied `debian/` dir after build if desired.

## Install / run

```bash
sudo apt install ../neoscope_1.0.0-1_amd64.deb
systemctl --user daemon-reload
systemctl --user enable --now neoscope.service
neoscope-gui
```

When upgrading an existing installation where `neoscope.service` is already enabled:

```bash
systemctl --user daemon-reload
systemctl --user reenable neoscope.service
```

## Notes

- Packaging is source-first/minimal (no vendored crate tarball). Build machine needs network access for Cargo dependencies unless crates are vendored/configured.
- For P3-4/P3 release validation, test on a clean target machine.
