# Prebuilt tarball verification (clean Nobara/Fedora)

Use this checklist when validating a prebuilt release tarball (manual fallback when RPM is unavailable).

Target: clean Nobara/Fedora system with Qt6 runtime available (or installed by `install.sh`).

## Automated checks

```bash
# from repo checkout (or copy scripts/verify-tarball.sh)
scripts/verify-tarball.sh /path/to/neoscope-v1.0.0-linux-x86_64.tar.gz
```

The script verifies:
- optional `.sha256` sidecar
- tarball layout (`bin/`, `lib/neoscope/`, `share/neoscope/ui|colorschemes|builtin|config.json`, systemd user unit)
- CLI entrypoints execute
- no missing shared libraries (`ldd`, best effort)

## Manual smoke checklist (clean Nobara)

- [ ] Install from local tarball:
  ```bash
  NEOSCOPE_TARBALL=/path/to/neoscope-v1.0.0-linux-x86_64.tar.gz bash ./install.sh
  ```
- [ ] Daemon starts: `neoscope daemon start` (manual) or `systemctl --user enable --now neoscope.service`
- [ ] `neoscope daemon status` returns ok
- [ ] `neoscope-gui` opens, search shows app results, Esc hides
- [ ] Plugin smoke (as available): `/emoji a`, `/yt test`, `/clip` (with cliphist), `/tmux`, `/audio`
- [ ] Config lives in `~/.config/neoscope/config.json` (not data dir)
- [ ] Uninstall leaves `~/.config/neoscope/` when user chooses to keep config

## Expected install layout (user-local)

- `~/.local/bin/neoscope`, `~/.local/bin/neoscope-gui` (wrappers)
- `~/.local/lib/neoscope/` (real binaries)
- `~/.local/share/neoscope/` (`ui/`, `colorschemes/`, `builtin/`, `config.json`, `systemd/user/`)
- `~/.config/systemd/user/neoscope.service`
