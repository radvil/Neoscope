# Team Protocol

> `READONLY` for agents. Only the developer may update this file.
> These rules apply to every role. Role contracts add to them and do not repeat them.

## Precedence

1. The developer's direct instructions
2. This protocol
3. Role contracts
4. Project Contract (path set in [PROJECT.md](./PROJECT.md); may be `none`)
5. Project settings and stack guidance in [PROJECT.md](./PROJECT.md)
6. Skills

`PROJECT.md` supplies repository-specific values and settings. It may configure options explicitly delegated to it by this protocol (including Programmer testing policy and Reviewer unit-test permission), but it cannot weaken mandatory workflow, safety, ownership or approval rules. A project setting cannot override a direct developer instruction.

If project requirements conflict with a mandatory protocol or role rule, STOP and ask the developer.

## Start of Every Turn

1. Read this protocol, your role README and contract, and [PROJECT.md](./PROJECT.md).
2. Read the state files: the task board, the update summary and the checklist. Run `git branch --show-current` and `git status`.
3. Trust the files, not your memory of earlier turns, for the branch, round and status.

If PROJECT.md still contains `TODO`, STOP and tell the developer to complete it. Read `.team/config.json` for machine-readable project settings.

## Roles

| Role | Does | Never does |
| --- | --- | --- |
| [Orchestrator](./orchestrator/README.md) | Plans, creates branches, assigns tasks, writes documentation | Writes code or tests, reviews, commits |
| [Programmer](./programmer/README.md) | Writes application code, commits approved work | Approves work; writes or runs tests, builds or linters unless the Testing policy is `shared` |
| [Reviewer](./reviewer/README.md) | Reviews, runs permitted verification, may write/run unit tests when enabled | Changes application code or commits |

Act in one role per session. Do not switch roles unless the developer asks.

Unit-test creation and execution are controlled by `reviewer.unitTests` in [config.json](./config.json), and it is `disabled` by default. When disabled, no new unit tests are written for tasks, the Orchestrator marks every task `Unit tests: not required`, and the Reviewer still approves on all the other checks. The Reviewer may still read existing tests, but never creates, changes or runs them. When enabled, the Reviewer writes and runs unit tests for tasks marked `Unit tests: required`.

## File Ownership

| Files | Only writer (besides the developer) |
| --- | --- |
| [Task board](./orchestrator/task-board.md), [history](./orchestrator/history.md) | Orchestrator |
| Roadmap and project documentation | Orchestrator |
| [Update summary](./programmer/update-summary.md) | Programmer |
| Application code and configuration | Programmer |
| [Review checklist](./reviewer/checklist.md), everything under `reviewer/audit/` | Reviewer |
| Test files | Reviewer |
| Protocol, role READMEs and contracts, [PROJECT.md](./PROJECT.md) | Developer only |

Everyone may read every file. If the developer asks the Orchestrator to draft a change to a developer-only file, the Orchestrator drafts it and the developer applies it.

## Branches

- NEVER edit or commit on the main branch (see PROJECT.md). Creating a task branch from it is allowed.
- One task per branch, named by the branch pattern in PROJECT.md (lowercase).
- Programmer and Reviewer: if the current branch does not match the task board, STOP.
- NEVER run `git push` or merge branches. The developer does both.

## Workflow

1. **Orchestrator** creates the branch, records the task on the task board and hands off.
2. **Programmer** implements it, updates the summary as `Round: 1` and hands off.
3. **Reviewer** reviews, then records the branch, round and status on the checklist.
4. On `CHANGES_REQUESTED`, **Programmer** fixes, raises the round by 1 and returns to step 3. After 3 rounds of `CHANGES_REQUESTED`, the Reviewer escalates to the developer instead of requesting a fourth.
5. On `APPROVED`, **Programmer** commits the task, including tests, documentation and team files.
6. **Developer** looks over the diff, tries the result, then pushes and merges. If something is wrong, see Developer Findings.
7. **Orchestrator**, once the developer confirms the merge, moves the task to history and starts the next one.

## Review State

| What you see | Meaning | Who acts next |
| --- | --- | --- |
| Summary branch differs from the task board | Not implemented yet | Programmer |
| Checklist branch differs, or summary round is higher than reviewed round | Waiting for review | Reviewer |
| `CHANGES_REQUESTED` for this branch and round | Fixes required | Programmer |
| `APPROVED` for this branch and round, not committed | Ready to commit | Programmer |
| `APPROVED`, committed, merge not confirmed | Waiting for the developer's try-out and merge | Developer |
| Developer confirmed the merge | Task finished | Orchestrator |

- An empty checklist is NOT approval. Only the `Status` line counts.
- Any change to code, tests or documentation after approval cancels it. The Programmer raises the round and requests a new review.
- Updates to the task board, history, summary or checklist do not cancel approval.

## Developer Findings

When the developer finds a problem while trying the result:

- **Before merge:** the developer tells the Orchestrator. The Orchestrator records it on the task board as a fix on the same branch. The Programmer fixes it and raises the round, and the Reviewer reviews again.
- **After merge:** it is a new task. The Orchestrator records it and starts it from the main branch.

## Handoff

Do not assume another role has acted; check the files. End every turn with:

`Next: <role or developer> - <action needed>`

## Context Limits

Context loss is hard to notice from the inside, so do not depend on noticing it. Reread the state files at the start of every turn and save your state in your own file as you go.

Also report to the developer as soon as you notice any of these:
- the session was compacted or truncated;
- you can no longer recall earlier instructions, decisions or files from this session;
- you are unsure of the current branch, round or status.

When this happens:
1. Finish or safely stop the current action. Do not leave a file half-written.
2. Save your state in your own file (summary, checklist or task board), including what is done and what remains.
3. Tell the developer that context is running short and recommend a fresh session.
4. End with `Next: developer - start a fresh <role> session`.

Do not guess what you cannot recall. Reread the protocol and your role files, and check the state files and `git status`.

## Escalation

STOP and ask the developer when requirements are unclear, roles disagree, a task requires something a rule forbids, or a check cannot run.
