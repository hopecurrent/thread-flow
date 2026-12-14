---
date: 2026-12-13
state: ready
size: S
blocked-by: [8]
waits-on: []
touches: [sift/leaves/route, sift/leaves/mark, sift/scripts/try-sift, sift/sift.stol.json, sift/prompts/serves.md, sift/test/task]
---

# 10. The task at hand

The owner, 2026-12-13: "i am hoping we can get a general tool here but i think it has to be
focused on tasks, basically what the user wants most, right then."

Brief 8 keeps a purpose for a project, which changes slowly. This brief keeps the task at hand,
which changes often, and lets it decide what moves first. A part that serves the task at hand does
not wait for weight.

## What to build

**The task.** `SIFT_DATA/tasks/<project>.md` holds the one task at hand for a project, in the
owner's words. `scripts/try-sift task <project> "<text>"` sets it; the one before is added to
`tasks/<project>.history`, with the dates it held. Nothing but that command writes it.

**`mark`** adds the task's text to `context.task`, when the project has one.

**`route`** asks one more thing of the decider for a part, when its context has a task: "does
this serve the task at hand?", with the part, the task and the purpose, `prompts/serves.md`. It
adds `serves_task`, true or false. With no task set it asks nothing and adds nothing.

**The weave.** `resting` gains a first way out: `serves_task` is true, go to `shaping`.

**When the task changes.** `scripts/try-sift task` asks the same question again for each part in
`resting` of that project and patches `serves_task`, so a part that waited for another task moves
now, and one that served the old task stays where it is.

**The report** lists first, for each project, the task at hand and the parts that serve it; then
the rest as before.

## Done when

- With a task set, a part that serves it leaves `resting` with a weight of 1.
- With no task set, `route` makes no further call and parts rest as before.
- After the task is changed, a resting part that serves the new one moves, with no idea posted.
- The task before is in the history with its dates.
- `stol check` gives no fault on the weave, and `test/sift` still passes.
