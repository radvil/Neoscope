# Review Checklist

> Written by the Reviewer.

**Branch:** `p2-t2/colorschemes-palette`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --workspace -- -D warnings` pass (1/1). Manual acceptance runs (shared policy; no tests) via `cargo run -q --manifest-path rs/Cargo.toml -p neoscope` with temp `NEO_SCOPE_DIR` / `NEO_SCOPE_KDEGLOBALS_PATH`: real dirs -> `colorschemes=[catppuccin,solarized-glass,tokyonight]`, palette `name=TintedNobara bg=#121212 surface=#1e1e1e fg=#dfdfdf muted=#696969 accent=#6c54aa border=#6c54aa`; missing scheme dir + missing kdeglobals -> `colorschemes=[]`, default palette; broken + non-object scheme JSON -> skipped with warnings, only `good` listed; valid kdeglobals with out-of-range/non-numeric components -> `name=BreezeDark bg=#fafbfc surface=#010203 fg=#cdd6f4 muted=#7f849c accent=#64c8ff border=#64c8ff` (out-of-range 300/999 fall back per-field, BUG-10 fixed). 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P2-T02 scope, no-unit-tests, shared testing policy, mirrors `themes.py`/`palette.py`/`paths.py`, BUG-10 noted). Changes listed match diff (`palette` module, `paths` additions, binary output, no new deps, `src/` untouched).
- [x] Acceptance criteria met — builtin schemes load (lowercase stem key, sorted), broken/non-object skipped with warning, missing dir empty; kdeglobals mapping (Window/View/Selection + scheme name) correct; out-of-range RGB falls back per-field (0..=255 enforced, BUG-10); missing kdeglobals yields default palette; `src/` untouched.
- [x] Project Contract and project rules followed — `Project Contract: none`; P2-T02 scope only (no apply/cycle/safe save, no plugin-registered themes, no once-a-second polling).
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Round 1 matches `themes.py`/`palette.py` on the checked cases; BUG-10 range check (0..=255) verified.

## Suggestions

- Minimal INI parser is case-sensitive for section/option names and does not handle multiline continuations; Python's `configparser` lowercases option keys and supports continuations. Real `kdeglobals` uses canonical casing and no continuations, so no issue now, but note if odd files appear.
- `palette.rs` clones fallback strings on each `rgb_to_hex` call (`&pal.bg.clone()` etc.); trivial, can be simplified later.
- Manual owner try-out still recommended (acceptance requires owner confirmation on their machine / real kdeglobals).
