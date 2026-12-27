# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p4-t1/plugin-protocol-doc`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows Roadmap P4-T01 (protocol doc first, owner approval before P4 code) and the no-unit-tests decision. No code changed; no unit tests. `src/` untouched.

### Changes

- Added `docs/rewrite/plugin-protocol.md` (draft, owner-approved): concrete v4 JSONL stdin/stdout protocol derived from Roadmap section 5. Covers discovery/precedence (`./extras/` bundled, `~/.config/neoscope/plugins/` user override; config `plugins.<id>.enabled` wins), folder layout, manifest fields (`api:4`, required/common + `exec/uiSlots/commands/layoutHints/themes`), JSONL envelope, methods (`init/search/activate/action/command/clear_cache/shutdown`) with params/results, result shape, timeouts/restart/error isolation rules, `NEOSCOPE_SOCKET` + allowed IPC commands, trust model, and open implementation notes.

### Notes for the Reviewer

- Doc-only task; no fmt/clippy/build needed. Owner approved the protocol doc (gate satisfied for P4 code to begin).
- Owner-confirmed adjustment recorded: root `plugins/` is legacy (untouched until P9); Rust shipped optional plugins use `./extras/`; user override dir stays `~/.config/neoscope/plugins/`; `./extras` may be linked/copied into `~/.config/neoscope/plugins/` for dev testing. Open items intentionally left for P4-T03: exact `uiSlots/layoutHints` schema detail, command arg encoding, restart/backoff numbers, `init` config scope.
