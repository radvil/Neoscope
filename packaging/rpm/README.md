# RPM packaging (Fedora / Nobara)

This directory contains the RPM spec for Neoscope (separated binaries).

## Layout (installed)

- Binaries: `/usr/bin/neoscope`, `/usr/bin/neoscope-gui`
- Shared data: `/usr/share/neoscope/` (`ui/`, `colorschemes/`, `config.json`, `builtin/` plugin manifests/assets)
- Plugin programs (CPU-dependent): `/usr/lib64/neoscope/<plugin>/<plugin>` (symlinked into `/usr/share/neoscope/builtin/<plugin>/` for discovery)
- systemd user unit: `/usr/lib/systemd/user/neoscope.service`

User config/plugins remain in `~/.config/neoscope/`.

## Build locally (rpmbuild)

```bash
# deps (Fedora/Nobara)
sudo dnf install -y rpm-build rpmdevtools rust cargo gcc-c++ \
  qt6-qtbase-devel qt6-qtdeclarative-devel systemd-rpm-macros

rpmdev-setuptree

# from repo root, create source tarball expected by the spec
VERSION=1.0.0
git archive --format=tar.gz --prefix=neoscope-${VERSION}/ \
  -o ~/rpmbuild/SOURCES/neoscope-${VERSION}.tar.gz HEAD

cp packaging/rpm/neoscope.spec ~/rpmbuild/SPECS/
rpmbuild -ba ~/rpmbuild/SPECS/neoscope.spec
```

Resulting RPMs land in `~/rpmbuild/RPMS/` and SRPM in `~/rpmbuild/SRPMS/`.

## Build with mock (clean Fedora/Nobara root)

```bash
# after creating the SRPM as above
mock -r fedora-$(rpm -E %fedora)-x86_64 --rebuild ~/rpmbuild/SRPMS/neoscope-${VERSION}-1.*.src.rpm
```

Adjust the mock config for Nobara/Fedora version as needed.

## Install / run

```bash
sudo dnf install ~/rpmbuild/RPMS/x86_64/neoscope-${VERSION}-1.*.rpm
systemctl --user daemon-reload
systemctl --user enable --now neoscope.service
neoscope-gui
```

When upgrading an existing installation where `neoscope.service` is already enabled:

```bash
systemctl --user daemon-reload
systemctl --user reenable neoscope.service
```
