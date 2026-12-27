# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p2-t2/colorschemes-palette`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows PROJECT.md Rules for the Programmer, Roadmap P2-T02 scope on the task board, and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). Behaviour mirrors `src/backend/themes.py`/`palette.py`/`paths.py` (code wins), except BUG-10: kdeglobals RGB components are range-checked 0..=255 instead of Python's unchecked formatting.

### Changes

- Added `neoscope-core::palette`: `Palette` (7 screen fields + preserved extras), built-in `default_palette`, `load_builtin_themes` (JSON files keyed by lowercase stem, broken/non-object skipped with warning, mirroring `themes.py`), and `read_kde_palette` (kdeglobals `Colors:Window/View/Selection` mapping + scheme name, mirroring `palette.py`, with BUG-10 range check 0..=255 per component and per-field fallbacks). `paths` gained `schemes_dir` and `kdeglobals_path` (with `NEO_SCOPE_KDEGLOBALS_PATH` override for manual checks). Binary now also prints `colorschemes=[...]` and the effective palette. `rs/Cargo.lock` unchanged (no new deps). No changes to `src/`.

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` passes; `cargo clippy --workspace -- -D warnings` passes. Manual runs: real dirs -> `colorschemes=[catppuccin,solarized-glass,tokyonight]`, palette `name=TintedNobara bg=#121212 surface=#1e1e1e fg=#dfdfdf muted=#696969 accent=#6c54aa border=#6c54aa`; temp scheme dir (good + broken + array JSON) -> only `good` listed, two skip warnings; temp kdeglobals valid+out-of-range -> `name=BreezeDark bg=#fafbfc surface=#fafbfc` with fg/accent/border falling back to defaults (300/999 rejected, BUG-10 fixed); missing kdeglobals -> default palette. Owner to eyeball the same runs at try-out.
- Deviations: minimal hand INI parser (later duplicates win, unlike configparser strict mode) — not exercised by the checks; `NEO_SCOPE_KDEGLOBALS_PATH` override is new vs Python (testability only, production default is the real file).
