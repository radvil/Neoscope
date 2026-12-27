# Project Binding

> Developer-owned. Agents read it and never edit it.
> It holds values for this repository. It cannot override the [Team Protocol](./TEAM.md).
> Confirm these project-specific values before the first task.

## Project

- **Name:** Neoscope
- **Summary:** Search app to replace Krunner

## Repository

- **Main branch:** main
- **Branch pattern:** `p<phase-number>-t<task-number>/short-name`
- **Project Contract:** `none` (path from the repository root, or `none`)
- **Roadmap:** `docs/rewrite/` (path, or `none`; without one the Orchestrator plans from the task board's Backlog)
- **Documentation folder:** `docs/`

## Testing

- **Testing policy:** `shared`
  - `reviewer-only`: only the Reviewer writes or runs tests, builds and linters.
  - `shared`: the Programmer may run them too; the Reviewer still decides approval.
- **Verify command:** `none` (a test-free command, or `none` for static review only; unit tests are controlled by [config.json](./config.json))
- **Unit tests are required for:** business rules, money, permissions and security, data validation, bug fixes (used only when `reviewer.unitTests` is `enabled`)

### Verification matrix

| When the change touches | Non-unit-test verification | Unit tests? |
| --- | --- | --- |
| All applicable changes | The verify command above, or static review when it is `none` | Only when `reviewer.unitTests` is `enabled` and the task requires it |

## Skills

Prefer skills kept inside the repository. If a listed skill is missing, say so and continue without it.

| Role | Skill | Location | Use for |
| --- | --- | --- | --- |
| Orchestrator | `documentation` | `.agents/skills/documentation/` | Roadmap, Audit and project documentation |
| Orchestrator | `migrate-to-rust` | `.agents/skills/migrate-to-rust/` | Planning migration phases and breaking them into tasks |
| Orchestrator | `qt-qml-docs` | `.agents/skills/qt-qml-docs/` | QML component/API documentation |
| Programmer | `qt-qml` | `.agents/skills/qt-qml/` | Writing and fixing QML code |
| Programmer | `rust-best-practices` | `.agents/skills/rust-best-practices/` | Writing idiomatic Rust |
| Programmer | `rust-cli` | `.agents/skills/rust-cli/` | Implementing the CLI contract (clap, exit codes, stdout/stderr) |
| Programmer | `cli-ux-designer` | `.agents/skills/cli-ux-designer/` | CLI command structure, help text, terminal output |
| Programmer | `qt-ui-design` | `.agents/skills/qt-ui-design/` | Designing Qt/QML screens |
| Reviewer | `qt-qml-review` | `.agents/skills/qt-qml-review/` | Reviewing Qt6 QML before commit |
| Reviewer | `qt-qml-profiler` | `.agents/skills/qt-qml-profiler/` | QML performance investigation during review |
| Reviewer | `qt-ui-design` | `.agents/skills/qt-ui-design/` | Auditing Qt/QML UI and UX |
| Reviewer | `rust-best-practices` | `.agents/skills/rust-best-practices/` | Reviewing Rust code for idiomatic patterns |
| Reviewer | `rust-cli` | `.agents/skills/rust-cli/` | Reviewing CLI contract changes |

## Rules for the Programmer

- Follow the project conventions and acceptance criteria. Add stack-specific rules below when applicable.

## Rules for the Reviewer

- none
