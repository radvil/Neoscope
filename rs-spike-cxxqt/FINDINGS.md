# P1-T01 Round 2 findings — CXX-Qt spike (2026-12-28)

CXX-Qt follow-up added after the Reviewer's `CHANGES_REQUESTED` on the Qt
Bridge spike (`../rs-spike/FINDINGS.md`): Qt Bridge proved 5/6 capabilities
but has no image-provider API. This spike proves capability 4 — and all six —
with CXX-Qt.

## Library and versions

- **Library:** CXX-Qt **0.10.0** (`cxx-qt`, `cxx-qt-lib` with `qt_full`, `cxx-qt-build` with `link_qt_object_files`; direct `cxx = "1.0"` dependency is required for the bridge macros to expand). Resolved versions in `Cargo.lock`.
- **Qt:** 6.11.2 (system, Nobara 44; requires >= 6). QML module `com.example.neoscope_spike`, files embedded via `QmlModule` and loaded from `qrc:/qt/qml/com/example/neoscope_spike/qml/Main.qml`.
- **Rust:** 1.99.0 (crate uses edition 2024).

## Capability results

| # | Capability | Result | Evidence |
| --- | --- | --- | --- |
| 1 | QML window shows | PASS | Screenshot: "Neoscope bridge spike (CXX-Qt)" window renders. |
| 2 | QML calls Rust | PASS | `backend.greet()` (on load + button) runs the Rust invokable; stderr `SPIKE greet slot called (cxx-qt)`; count increments. |
| 3 | Rust sends signal to QML | PASS | `pinged` signal emitted from Rust; QML `onPinged` handler updates the "signal pinged: Hello from Rust (greet #1)" label; `message`/`count` property bindings update via generated notify signals. |
| 4 | `image://theme/...` icons | **PASS** | Teal magnifier icon visible next to the `image://theme/actions/search` label in the screenshot. Implemented as a C++ `QQuickImageProvider` subclass (`src/theme_provider.{h,cpp}`) registered on the engine under `theme` before QML load. |
| 5 | Load a plugin `.qml` file | PASS | `Loader` loads `PluginPanel.qml` from the same QML module; panel shows "PluginPanel.qml loaded; backend.count = 1". |
| 6 | Object exposed as `backend` | PASS | `Backend` is a CXX-Qt `#[qobject]`/`#[qml_element]` type; root QML holds it as `property Backend backend: Backend {}` and uses `backend.*` throughout, including inside the plugin panel. |

## QML changes needed for production (D-04 record)

- Root QML must instantiate/hold the Backend QObject (here: `property Backend backend: Backend {}`) instead of relying on a Python-style context property named `backend`. Member names seen by QML (`message`, `count`, `greet`, `sayHello`, `pinged`) match the screen's expectations.
- `image://theme/...` requires a registered image provider on the engine before QML load. In CXX-Qt this is a small hand-written C++ `QQuickImageProvider` subclass (compiled via `cc_builder` in `build.rs`) whose `requestPixmap` serves icons by id — no Rust-side provider trait is involved.
- QML module types must be declared with `QmlModule` in `build.rs` and imported by URI in QML.

## Recommendation

**Adopt CXX-Qt for D-04.** It is the only one of the two bridges that passes all six capabilities, including `image://theme/` icons (Qt Bridge 0.4.1: 5/6, no provider API). Costs to plan for: a small C++ provider class (and any future native helpers) compiled through `cxx-qt-build`/`cc`, and the direct `cxx` dependency. The owner still needs to confirm the screen check personally — this spike does not mark it passed.

## Verification commands (Programmer, shared policy; no unit tests)

- `cargo build` — passes.
- `cargo fmt --check --all` — passes.
- `cargo clippy --workspace -- -D warnings` — passes.
- Smoke run: window opens, `greet` auto-fires on load, labels/signal/plugin panel update, theme icon renders (screenshot captured as agent evidence; owner screen confirmation still required).
