# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p1-t1/bridge-spike`
**Round:** 3

### Contract Compliance

- Project Contract is `none`; work follows PROJECT.md Rules for the Programmer, Roadmap P1-T01 scope on the task board, and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). Qt dev packages were installed by the owner via dnf (Roadmap rule 4 — no sudo by agent) and verified present (Qt 6.11.2).

### Changes

- Round 1: Created the throwaway spike in `rs-spike/`: `bridge_spike` binary crate on Qt Bridge for Rust (`qtbridge` 0.4.1 resolved), `Backend` object with `message`/`count` properties, `pinged` signal, `greet`/`sayHello` slots, exposed to QML as `backend` via `set_initial_object`; `Main.qml` window (buttons, bound labels, `Connections`, Loader, `image://theme/` attempt) and `PluginPanel.qml`; `FINDINGS.md` with the D-04 record; `Cargo.lock`; `rs-spike/.gitignore` (`/target`). No changes to `src/` or `plugins/`.
- Round 2 (fix for CHANGES_REQUESTED): Added the CXX-Qt spike in `rs-spike-cxxqt/` on the same branch (`bridge_spike_cxxqt`, CXX-Qt 0.10.0): `Backend` QObject as a QML element with the same properties/signal/slots; C++ `ThemeImageProvider` (`QQuickImageProvider` subclass in `src/theme_provider.{h,cpp}`, compiled via `cc_builder`) registered under `theme` before QML load; `Main.qml`/`PluginPanel.qml` in QML module `com.example.neoscope_spike`; `FINDINGS.md` with the D-04 comparison/recommendation; `Cargo.lock`; `.gitignore` (`/target`). Proves all six capabilities including `image://theme/`.
- Round 3 (fix for CHANGES_REQUESTED, unchecked items only): deleted machine-local `rs-spike-cxxqt/.qmlls.ini` (absolute `buildDir` path) and added `.qmlls.ini` to `rs-spike-cxxqt/.gitignore` so it stays out of the commit set; this file is now listed here, completing the Contract Compliance/Changes record. Verified no absolute `/media/data/...` paths remain in either spike (excluding `target/`). No checklist items ticked by me.

### Notes for the Reviewer

- Round 1 result was 5/6 (Qt Bridge has no image-provider API — see `rs-spike/FINDINGS.md`). Round 2 CXX-Qt spike (`rs-spike-cxxqt/FINDINGS.md`) proves **6/6**: the `image://theme/actions/search` icon renders (teal magnifier in screenshot), plus window, QML->Rust calls, Rust->QML signals, plugin `.qml` load, and `backend` object. Recommendation recorded: adopt CXX-Qt for D-04.
- Verification (shared policy, no unit tests run): both spikes pass `cargo build`, `cargo fmt --check --all`, and `cargo clippy --workspace -- -D warnings`; smoke runs open the windows and auto-fire `greet` on load (screenshots captured as agent evidence — owner screen confirmation still required, not marked passed by me).
- Round 2 fixes were only the checklist's substantive finding (image-provider gap via CXX-Qt). Round 3 fixes only the two unchecked items (`.qmlls.ini` removal/ignore + summary listing above). No checklist items were ticked by me; Round 2 suggestions (QML lint style, production icon lookup, `saturating_add`) were not actioned — they need the developer's go-ahead.
- Environment: Nobara 44, Qt 6.11.2 (owner-installed devel packages verified via rpm/qmake6), Rust 1.99.0, gcc-c++, cmake/ninja, Wayland display.
