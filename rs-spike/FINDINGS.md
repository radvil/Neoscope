# P1-T01 findings — Qt Bridge for Rust spike (2026-12-28)

Throwaway spike in `rs-spike/` proving the QML screen connection (Roadmap D-04).

## Library and versions

- **Library:** Qt Bridge for Rust, crate `qtbridge` — declared `"0.4"`, resolved **0.4.1** (crates.io, `Cargo.lock` committed). Internally built on CXX + CXX-Qt 0.10.
- **Required Qt:** >= 6.10, with `qmake` in PATH. System: **Qt 6.11.2** (Nobara 44); packages installed by owner: `qt6-qtbase-devel`, `qt6-qtdeclarative-devel`, `qt6-qtbase-private-devel`.
- **Rust:** 1.99.0 (docs require >= 1.88). Platform: Linux x86_64 (supported).

## Capability results

| # | Capability | Result | Evidence |
| --- | --- | --- | --- |
| 1 | QML window shows | PASS | Screenshot: "Neoscope bridge spike (Qt Bridge for Rust)" window renders. |
| 2 | QML calls Rust | PASS | `backend.greet()` (on load + button) runs the Rust slot; stderr `SPIKE greet slot called`; count increments. |
| 3 | Rust sends signal to QML | PASS | `pinged` signal emitted from Rust; QML `onPinged` handler updates the "signal pinged: Hello from Rust (greet #1)" label. Property notify signals (`message_changed`/`count_changed`) also update bound labels. |
| 4 | `image://theme/...` icons | **FAIL** | Icon renders blank in the screenshot. qtbridge 0.4.1 exposes no image-provider registration: `QApp` has no provider method, and `provider`/`image_provider`/`ImageProvider` do not appear anywhere in the `qtbridge` or `qtbridge-runtime` crate sources. |
| 5 | Load a plugin `.qml` file | PASS | `Loader` loads sibling `PluginPanel.qml`; panel shows "PluginPanel.qml loaded; backend.count = 1". |
| 6 | Object exposed as `backend` | PASS | `QApp::set_initial_object("backend", …)`; root QML declares `required property var backend` and uses it throughout, including inside the plugin panel. |

## QML changes needed for production (D-04 record)

- With `set_initial_object`, the root QML object must declare `required property var backend` (the Python app's context-property style needs this one addition). Object name and member names (`backend.message`, `backend.count`, slot/signal names in camelCase) otherwise match what the screen expects.
- No other QML changes were needed for slots, signals, properties, or plugin `.qml` loading.

## Recommendation

Qt Bridge proves 5 of 6 capabilities, but **cannot provide `image://theme/...` icons, which the screen needs everywhere** — so Qt Bridge alone fails D-04's checklist. Recommended follow-up: a CXX-Qt spike task (P1-T02) to verify the same six items, especially the image provider, before the D-04 bridge decision is finalised. The owner/developer decides; this spike does not mark its own screen check as passed.

## Verification commands (Programmer, shared policy; no unit tests)

- `cargo build` — passes.
- `cargo fmt --check --all` — passes.
- `cargo clippy --workspace -- -D warnings` — passes.
- Smoke run: window opens, `greet` auto-fires on load, labels update as above; screenshot captured by the agent as evidence (owner screen confirmation still required).
