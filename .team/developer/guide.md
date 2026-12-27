# Developer Guide

> For the developer. Agents never edit this file.

You direct the team, settle disputes, and are the only one who pushes and merges.

## Setup (once per project)

1. Review [PROJECT.md](../PROJECT.md) and fill in every `TODO`. Run `team-kit doctor` to see what is left.
   Decide whether the Reviewer may write and run unit tests: `reviewer.unitTests` in [config.json](../config.json), `disabled` by default.
2. Check that the paths in PROJECT.md exist: the Project Contract, the roadmap and every skill location.
3. Commit the team files on a setup branch and merge it into the main branch, so the first task starts clean.
4. Run a trial task through the full cycle, including at least one `CHANGES_REQUESTED`, and see whether each agent stops and hands off.
5. Add a rule only when an agent really gets something wrong, so the contracts stay short enough to be followed.

## For Each Task

- Start a separate session for each role and name the role in your first message.
- Read the task board before the Programmer starts. Fixing scope is cheapest here.
- Follow each agent's `Next:` line.
- Answer escalations clearly. If the answer is a lasting rule, add it to the right contract.
- After the commit, look over the diff and try the result, then push and merge.
- Tell the Orchestrator the merge is done, then merge before the next task starts so branches don't stack up.

## Don't

- Don't ask one session to play two roles. Never let the author review their own work.
- Don't say "just fix it" to the Reviewer or Orchestrator. Send code changes to the Programmer.
- Don't edit code after approval without asking for a new review.
- Don't set `APPROVED` yourself unless you mean to skip the Reviewer.
- Don't run two agents at once in the same working folder.
- Don't change contracts in the middle of a task. If you must, tell each role to reread them.
- Don't override a rule casually. Your direct instructions outrank every contract.

## Prompts

| When | Say |
| --- | --- |
| Start a task | "You are the Orchestrator. Read .team/TEAM.md and your role files. Start the next task." |
| Implement | "You are the Programmer. Read .team/TEAM.md and your role files. Do the active task." |
| Review | "You are the Reviewer. Read .team/TEAM.md and your role files. Review the active task." |
| Fix or commit | "Check the checklist and continue." (Programmer) |
| Merge done | "The branch is merged. Finish the task and start the next one." (Orchestrator) |
| Problem found before merge | "I found a problem: <what>. Record it as a fix on the active task." (Orchestrator) |
| Problem found after merge | "I found a problem: <what>. Record it as a new task." (Orchestrator) |
| Lost track | "Report the current state and who acts next." (Orchestrator) |
| Audit | "Audit the project." (Reviewer) |

## Where to Consult

| Problem | Ask |
| --- | --- |
| Unclear roadmap, scope or priority; blocked task | Orchestrator |
| Why a finding was raised, or what would pass | Reviewer |
| How something is implemented, or whether it is feasible | Programmer |

Not sure? Start with the Orchestrator. A decision made in chat is invisible to other roles, so have the Orchestrator record it:

> "You are the Orchestrator. The task is blocked: <problem>. Give me options, then record my decision."
