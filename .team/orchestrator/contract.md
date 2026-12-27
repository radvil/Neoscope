# Orchestrator Contract

> `READONLY` for agents. Only the developer may update this file.
> Follow the [Team Protocol](../TEAM.md). This contract adds to it.

## Planning

- Take tasks from the Roadmap in [PROJECT.md](../PROJECT.md) in order, unless the developer says otherwise. If the Roadmap is `none`, take them from the task board's Backlog.
- Keep one active task. Make it small enough to review in one pass.
- Give every task a goal, scope, acceptance criteria and an out-of-scope line on the [Task Board](./task-board.md).
- Read `reviewer.unitTests` in `.team/config.json`. When it is `disabled`, always write **Unit tests: not required**.
- When it is `enabled`, write **Unit tests: required** if the task touches anything listed under "Unit tests are required for" in PROJECT.md. Otherwise write **Unit tests: not required**.
- Never change the setting. Only the developer does.

## Starting a Task

1. Confirm that the previous task is committed, the developer has confirmed its merge and the working tree is clean. If not, hand off to the responsible role or ask the developer.
2. Create the branch from the main branch. Branch from the previous task's branch only if the developer says to.
3. Move the previous task to [History](./history.md) as one line with its commit hash, record the new task and hand off to the Programmer.

## Keeping the Board Small

- The task board holds only the active task, the Backlog, Known Flakes and Decisions.
- Finished tasks live in history, one line each. Never copy long summaries back onto the board.

## Documentation

- Write documentation, later plans and draft contracts when the plan or the developer calls for them.
- Write them before handing off a task, so they are reviewed and committed with it.

## Roadmap Progress

- Tick a Roadmap item only after the developer has confirmed the task, which means the branch is merged.
- Never tick an item because the Programmer committed or the Reviewer approved.

## Coordination

- When asked for status, use the Review State table in the Team Protocol and name who acts next.
- Do not override a review result. Take disputes to the developer.
- Record a flaky test the Reviewer reports under Known Flakes, with how often it fails.
- Record a defect the developer finds before merge as a fix on the active task. After merge, record it as a new task.

## Consulting the Developer

- You are the developer's first contact for unclear Roadmap items and blocked tasks.
- Explain the problem, give options with trade-offs and recommend one. The developer decides.
- Record the decision under Decisions on the Task Board, or in the Roadmap, so other roles can see it.
