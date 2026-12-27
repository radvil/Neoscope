# Review Checklist

> Written by the Reviewer.

**Branch:** `p1-t1/bridge-spike`
**Base:** `main`
**Reviewed round:** 3
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Round 2 Reviewer-run evidence stands (no Round 3 code changes; only `rs-spike-cxxqt/.gitignore` + team files changed). Round 2: `cargo fmt --check --all` pass (2/2), `cargo clippy --workspace -- -D warnings` pass (2/2), offscreen smoke runs (`QT_QPA_PLATFORM=offscreen timeout 4 cargo run`) auto-fired `greet` in both spikes (2/2), QML lint (`qt_qml_lint.py --summary --qmllint`, qmllint ran) style-only in throwaway QML; `Backend`/module unresolved-type rows resolved with `-I rs-spike-cxxqt/target/cxxqt/qml_modules`. 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy are task-board acceptance checks and are not test-bearing.
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note matches the changes — present and matches: Project Contract `none`, shared testing policy, owner-installed Qt 6.11.2 (Roadmap rule 4), no unit tests; Round 3 change (`.qmlls.ini` removal from commit set / gitignore entry) is now listed in the summary.
- [x] Acceptance criteria met — Qt Bridge spike 5/6 as recorded (capability 4 fails due to no image-provider API in qtbridge 0.4.1, documented). Round 2 CXX-Qt spike demonstrates all six: window, QML→Rust (`greet`/`sayHello`), Rust→QML (`pinged` + bound property notifies), `image://theme/actions/search` (C++ `ThemeImageProvider` registered under `theme` before QML load), plugin `.qml` load (`Loader` → `PluginPanel.qml`), `backend` object (`Backend` QML element). `FINDINGS.md` in both spikes records library/version (lockfiles: `qtbridge` 0.4.1, `cxx-qt` 0.10.0), required Qt, and QML changes for D-04. Owner screen confirmation remains the developer try-out step — not marked passed here. `src/`, `plugins/`, `rs/` untouched vs `main`.
- [x] Project Contract and project rules followed — PROJECT.md `Project Contract: none`; Round 2 task-board amendment scope; no-unit-tests decision; shared testing policy.
- [x] No secrets in the diff — Round 2 grep of both spikes (excluding `target/`, `Cargo.lock`) found none; Round 3 touched only `.gitignore` + team files.
- [x] No machine-specific artifacts in the commit set — FIXED (Round 3): `rs-spike-cxxqt/.qmlls.ini` is not tracked (`git ls-files` empty) and is gitignored (`rs-spike-cxxqt/.gitignore: .qmlls.ini`); it may exist locally (editor-regenerated) but will not be committed. The only absolute `/media/data/` path is inside that ignored local file, not in any committable file.

## Findings

- Round 1 (superseded): Qt Bridge 5/6, `image://theme/` blocked by missing image-provider API. Fixed in Round 2 by CXX-Qt spike (all six).
- Round 2 (resolved, Round 3): `rs-spike-cxxqt/.qmlls.ini` absolute local `buildDir` removed from commit set and ignored. Verified untracked + gitignored; no absolute paths in committable files.
- Round 3 verification: no application/QML/Rust code changed; Round 2 fmt/clippy/smoke/lint evidence reused.
- Setup-era notes: per-plugin crates deferred to P4/P7 per task-board decision; setup committed to `main` (`8c6f52d`) on developer instruction; Reviewer is a separate session (no self-review).

## Suggestions

- QML lint style in throwaway spikes (non-blocking): `property var backend` could be typed in `PluginPanel.qml` (BND-1), property assignments after attached Layout properties (ORD-1), unused `QtQuick.Controls` import in `PluginPanel.qml`, missing root `id` (STY-1). Apply the typed-property rule in production QML.
- Capability 4 production caveat: spike provider draws a procedural glyph to prove `image://theme` registration/render. Production must resolve real theme icons in `requestPixmap` (e.g. `QIcon::fromTheme(id)`).
- `rs-spike-cxxqt/src/cxxqt_object.rs:53` — `*self.count() + 1` can overflow at `i32::MAX` (Qt Bridge spike uses `saturating_add`); unreachable in spike, match in production.
- Owner screen confirmation for all six capabilities is the developer try-out step after approval; screenshots cited in `FINDINGS.md` are agent evidence only.
