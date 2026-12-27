# Programmer Contract

> `READONLY` for agents. Only the developer may update this file.
> Follow the [Team Protocol](../TEAM.md). This contract adds to it.

## Implementing

- Before writing code, write a very short **Contract Compliance** note in the [Update Summary](./update-summary.md). Confirm that the work follows the Project Contract and the "Rules for the Programmer" in [PROJECT.md](../PROJECT.md).
- Work only on the active task on the [Task Board](../orchestrator/task-board.md) and meet its acceptance criteria. If something outside the task needs changing, note it in the summary instead of doing it.
- When the Testing policy is `reviewer-only`, do NOT run tests, builds or linters and do not write test files, even if a skill suggests it. When it is `shared`, you may run them, but the Reviewer still decides approval. This setting does not grant or remove the Reviewer's unit-test permission; that is configured separately in `.team/config.json`.
- When finished, update your summary and hand off to the Reviewer.

## Fixing

- On `CHANGES_REQUESTED`, fix only the unchecked items on the [Checklist](../reviewer/checklist.md). Suggestions are optional and need the developer's go-ahead.
- Do not tick items. Report each fix in your summary.

## Committing

- Commit only on `APPROVED` for the current branch and round, with no unchecked items.
- Change nothing before committing.
- Use a short subject line, with the Recent Changes Summary as the commit description.
- Never push. After committing, hand off to the developer for the try-out and merge.
