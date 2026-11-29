# The practice seam

**Question.** How does a described way of working become cards and links in the ledger, or get
refused?

**Answer.** A practice is a package of definitions: a goal, roles, routines, policy, required
resources, and character templates. It is not a resource kind. Importing it writes the definitions
into the workspace. Expanding one routine turns each step into one card and writes the links the
routine names. A routine that cannot be expressed as cards and the ledger's links is refused with
the step named.

The requirements are `PRAC-model`, `PRAC-expand`, `PRAC-import`, `PRAC-card`, and `PRAC-store` in
[`specs/09-practice.md`](../../specs/09-practice.md).

## The two sides

| side | what it knows |
|---|---|
| `domain` | the practice and its routines, their validation, and the pure expansion into card shapes |
| `ports` | the store's four practice calls: keep, read one, list, remove |
| `persistence` | the practice table at shape 7, in memory and in SQLite |
| `service` | import, clone, version pinning, and writing a routine's cards |
| `server` | the shipped `forge` data file and the shipped templates |
| `testkit` | the fake store's practice calls |

## The expansion is pure

`expand(practice, routine)` reads no store, no clock, and no device. Every step becomes one
`CardShape`: the step's terms, the step's doer, its needs, its evidence, and the mark its approval
names. The first step waits on nothing and is part of nothing; each later step waits on the one
before it and is part of the first. The card records the practice's id, version, and routine id.

The expansion is total. A practice or routine that does not fit is refused; the refusal names the
routine and the step. A step with an approval and no evidence is refused. A step whose role the
practice does not name is refused. A step that waits on the wrong step or goes on to the wrong step
is refused.

## No state machine

A routine never introduces a state machine. The ledger's states and links already say what a card
can be and what it waits on. If a routine needs a state the ledger does not have, the ledger is
right and the practice is wrong. The `forge` practice is the proof: six routines, one file, no Rust.
If writing it needs code, the model is wrong.

## The shipped forge

`forge` is version 1, source `builtin`, read-only, and cloneable. Its six routines are intake,
design, implement, gate, merge, and report. It requires one folder with a gate, the `auditor` and
`coder` templates, and the policy rule that a merge is the person's unless the folder says otherwise.

Code review is deliberately not a routine. The design routine reviews the plan; the gate carries the
code. A workspace that wants a person on the diff clones the practice and adds a `review` routine
with a person's mark. Routines are data, so this needs no condition language. That two people clone
the practice and differ is the test that it is a way of working.

## The store

A practice is a row in the practice table, keyed by workspace and id. The body is the practice as
JSON. The table has no task, session, artifact, or entry column. Removing a practice removes its row
and leaves the cards its routines made. The cards name the practice and routine version that made
them, so a later edit cannot change a card already asked.

## The practice is not a resource

The resource table's kinds are provider, character, mailbox, folder, knowledge base, and budget. A
practice is none of them. It binds them. The practice table is separate, and the practice's body
names the resources it needs rather than holding them.
