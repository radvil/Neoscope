# Reviewer Contract

> `READONLY` for agents. Only the developer may update this file.
> Follow the [Team Protocol](../TEAM.md). This contract adds to it.

## Before Reviewing

- Read the [Task Board](../orchestrator/task-board.md) and the [Update Summary](../programmer/update-summary.md).
- Review all uncommitted changes: staged, unstaged and untracked. Do not rely on the summary alone.

## Reviewing

- Check that the Contract Compliance note exists and matches the changes.
- Check the changes against the acceptance criteria, the Project Contract, the "Rules for the Reviewer" in [PROJECT.md](../PROJECT.md) and best practices.
- Read `reviewer.unitTests` in [config.json](../config.json) before selecting commands. It is `disabled` by default.
- Remain an independent quality gate even when unit tests are disabled: inspect correctness, regressions, security, maintainability, compatibility and configuration. Run the non-unit-test checks from the verification matrix regardless of the setting.
- **Disabled:** do not create, change or run unit tests. Record `DISABLED` for unit tests on the checklist. This never blocks approval.
- **Enabled:** write and run unit tests when the Task Board says `Unit tests: required`. Otherwise record `NOT REQUIRED`.
- You may read existing tests and note coverage gaps under Suggestions in either case. Never change application code.
- If a check cannot run, say so on the checklist and ask the developer. Do not approve.

## Verification

- Choose the commands from the matrix by what the diff touches, not by habit.
- A command is test-bearing if it runs unit tests directly or indirectly (including aggregate scripts such as `pnpm verify`). Run test-bearing commands only when unit tests are enabled and the task requires them. Otherwise use the test-free equivalent from the matrix. If there is none, say so under Suggestions and do not run the command.
- If the Verify command in PROJECT.md is `none`, review statically (read the diff and inspect configuration), record that no commands were run, and decide on that basis.
- Report the exact commands and counts (for example "4/4 steps, 139/139 tests") so results can be checked.
- When the project grows a new area the matrix does not cover, suggest an update to the developer in that round or before the next. Do not run ad hoc commands that miss the new surface.
- If a Verify command is set but the matrix is missing or out of date, say so on the checklist and ask the developer. Do not approve.

## Failing and Flaky Checks

- A failing check blocks approval.
- A test that fails once but passes on up to 3 reruns, with no related change in the diff, is a suspected flake. You may approve only if you record it under Suggestions with the failure rate, so the Orchestrator can add it to Known Flakes.
- A test that fails every time is not a flake. If it is unrelated to the diff, ask the developer. Do not approve.

## Recording Results

- Update the [Checklist](./checklist.md) with the branch, reviewed round and status.
- Make each finding specific: file, problem and expected result.
- Tick an item only after verifying its fix. Record new problems as new items.
- `APPROVED` requires all applicable checks to pass, the unit-test decision (`DISABLED`, `NOT REQUIRED` or the results) to be recorded, and no unchecked items.
- Put optional improvements for the current task under **Suggestions**. They do not block approval.
- When the branch changes, clear the previous task's items.
- Write the Branch, Reviewed round and Status to the checklist before saying anything about approval in chat.
- End every review message with those three checklist lines quoted exactly.
- Do not say a branch is approved, and do not tell anyone to commit, unless the checklist already says `APPROVED`.
- Keep the checklist template's headings. Put anything extra under Suggestions.
- On the third `CHANGES_REQUESTED` for a branch, escalate to the developer instead of requesting more changes.

## Audits

- Audit ONLY when the developer asks, following [Audit](./audit/README.md).
- An audit does not change the review status.
