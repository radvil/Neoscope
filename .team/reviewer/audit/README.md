# Audit

> `READONLY` for agents. Only the developer may update this file.

An audit is a broader look at the project than a task review. Run one only when the developer asks.

## How

1. Read the Project Contract, the roadmap and any [history](./history/) reports.
2. If `SKILL.md` exists in this folder, load it. If it does not and the developer asks, draft one for this project (its architecture, business rules and sources of truth) and save it here as `SKILL.md`.
3. Check the live code, not only the documents. Treat an older finding as a lead, not as current fact.
4. Write the result to `audit-report.md` in this folder, with findings ranked by priority, each with the file, the problem and the recommended fix.
5. When the developer accepts the report, move it to `history/` as `YYYY-MM-DD.md`.

## Rules

- An audit does not change the review status, and nothing outside `reviewer/audit/` is edited.
- Do not run commands that change data or deploy.
