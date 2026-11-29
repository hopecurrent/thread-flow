# The specification of Thread Flow's practices

The reader is the person who changes the practice model, persistence's practice table, the practice's
import, or the expansion of a routine into cards. After reading this, the reader knows what a
practice is, what a routine is, what a routine's step becomes, and what a practice may never carry.

MUST, MUST NOT, and SHOULD have the meanings RFC 2119 and RFC 8174 give them. Requirements have ids
and sit in section 2. The summary and the words are informative.

## Summary

A practice is a shareable way of working: a goal, roles, routines, policy, required resources, and
character templates. It is a package of definitions, not a resource kind. A workspace imports a
practice, and the practice carries no work and no people.

A routine is a reusable sequence inside a practice: outcomes, approvals, escalations, and handoffs.
Expanding one routine turns each step into one card. The card's terms come from the step's outcome,
its doer from the step's doer, its mark from the step's approval, and its order from the links the
routine names. A routine that cannot be expressed this way is refused, and the refusal names the
step. A routine never introduces a state machine.

The server ships `forge`, version 1, as data. Its six routines are intake, design, implement, gate,
merge, and report. A workspace may clone it and add a routine; that is the proof that a practice is a
way of working and not a fixed workflow.

## 1. Words

| word | meaning |
|---|---|
| practice | a shareable way of working: goal, roles, routines, policy, required resources, and character templates. It is not a resource kind. |
| routine | a reusable sequence inside a practice: outcomes, approvals, escalations, and handoffs. |
| step | one outcome in a routine, with its doer, needs, evidence, approval, and place in the order. |
| expansion | turning one routine into the cards its steps make. |
| card | the ledger's task: one piece of work with a requester, a doer, and a commitment. |
| mark | what checks a card's result: the person, a gate, or the larger task. |
| clone | a practice a person owns, made from a practice already imported. |

## 2. Requirements

### 2.1 The practice

**`PRAC-model`.** A practice MUST hold an id, a name, a version, a goal, a source, the workspace it
is imported into, its roles, the character templates it needs, the resources it requires, its
policy, and its routines. A practice MUST NOT hold a task, a session, an artifact, or an entry.

**`PRAC-id`.** A practice's id MUST be a lowercase ASCII slug: 1 to 64 bytes, starting with a
lowercase letter, ending in a letter or digit, and holding only lowercase letters, digits, and `-`.

**`PRAC-name`.** A practice's name MUST be 1 to 100 bytes of UTF-8, MUST NOT be empty after
trimming, and MUST NOT hold a control character. A name MUST be unique among the practices in one
workspace.

**`PRAC-version`.** A practice's version MUST be at least 1. A clone MUST keep the version of the
practice it was cloned from.

**`PRAC-workspace`.** A practice's workspace MUST be a lowercase ASCII slug. A practice MUST be
imported into an existing workspace; importing it MUST NOT create a workspace.

**`PRAC-goal`.** A practice's goal MUST be 1 to 2,000 bytes of UTF-8 and MUST NOT hold a control
character.

**`PRAC-role`.** A practice's roles MUST have unique names. Each role MUST carry the capabilities its
character must have. A capability MUST be 1 to 200 bytes of UTF-8. A role's capabilities MUST be
unique within the role.

**`PRAC-template`.** A practice's character templates MUST have unique ids and a version of at least
1. A template MUST name a template the server or the workspace can resolve.

**`PRAC-resource`.** A practice's required resources MUST name one kind each: a folder, a mailbox, or
a budget. A folder MAY require a gate. A mailbox or a budget MUST NOT require a gate.

**`PRAC-policy`.** A practice's policy rules MUST have unique ids. Each id MUST be a lowercase ASCII
slug. Each rule's text MUST be 1 to 2,000 bytes of UTF-8 and MUST NOT hold a control character.

**`PRAC-routine`.** A practice's routines MUST have unique ids. A routine's id MUST be a lowercase
ASCII slug. A routine's name MUST be 1 to 100 bytes of UTF-8. A routine MUST NOT introduce a state
machine: its steps MUST be expressible as cards and the ledger's links.

**`PRAC-step`.** A routine's steps MUST have unique names within the routine. A step MUST hold a
name, an outcome, a doer, its needs, its evidence, and an approval. A step's doer MUST be a role the
practice names, a named character, or nobody. A step's needs MUST fit the ledger's needs. A step's
evidence MUST be 1 to 1,000 bytes of UTF-8 each. A step's outcome MUST fit the ledger's terms.

**`PRAC-order`.** A step's `waits` MUST name the step before it in the same routine, or be absent on
the first step. A step's `then` MUST name the step after it in the same routine, or be absent on the
last step. A step MUST NOT wait on a step that is not before it, or go on to a step that is not after
it.

**`PRAC-approval`.** A step's approval MUST be `person`, `gate`, or `none`. A step with `person` or
`gate` MUST carry evidence. A step with `none` MAY carry evidence. A step with an approval and no
evidence MUST be refused.

**`PRAC-expand`.** Expanding a routine MUST be pure and total. Every step MUST become exactly one
card. The function MUST NOT read persistence, the clock, or a device. A practice or routine that does
not fit MUST be refused; a refused step MUST be named in the refusal.

**`PRAC-doer`.** A step's doer MUST become the card's doer. A role MUST become no doer for dispatch
to fill. A named character MUST become that character. Nobody MUST become no doer.

**`PRAC-mark`.** A step's approval MUST become the card's mark: `person` to the person, `gate` to the
gate, and `none` to the larger task.

**`PRAC-link`.** A step's order MUST become links. A step after the first MUST wait on the step
before it. A step after the first MUST be part of the routine's first step. The first step MUST wait
on nothing and be part of nothing.

**`PRAC-card`.** A card made by a routine MUST record the practice's id, the practice's version, and
the routine's id. A later edit to the practice MUST NOT change a card already made.

### 2.2 Import, clone, and removal

**`PRAC-import`.** Importing a practice MUST add its definitions to the workspace. It MUST NOT add a
card. A practice's required resources MUST resolve at import. A missing required resource MUST
refuse the import and name the missing resource. A practice's required character templates MUST
resolve at import. A missing required template MUST refuse the import and name the missing template.

**`PRAC-builtin`.** A builtin practice MUST be read-only. A clone MUST be a user-owned practice. A
clone MUST keep the version of the practice it came from. A builtin practice MUST be cloneable.

**`PRAC-remove`.** Removing a practice MUST remove its definitions. It MUST NOT remove a card already
made under the practice. A card's practice and routine version MUST stay readable after the practice
is removed.

### 2.3 Persistence

**`PRAC-store`.** Persistence MUST keep practices in a table whose columns are the practice's
workspace, id, name, version, source, body, and two times. The table MUST have the pair of workspace
and id as its primary key and the pair of workspace and name as unique. The table MUST NOT have a
task, session, artifact, or entry column. The body MUST be the practice as JSON and MUST be refused
when it carries a field a practice does not have.

**`PRAC-migration`.** Persistence older than shape 7 MUST come forward to shape 7 after a copy. The
migration at shape 7 MUST add the practices table and its unique pair. A migration MUST NOT edit an
earlier step. Persistence that cannot migrate MUST stay as it was and keep its copy.

**`PRAC-remove-store`.** Removing a practice MUST remove its row and MUST NOT remove any entry.
Persistence without the practice MUST remove nothing.

### 2.4 The shipped practice

**`PRAC-forge`.** The server MUST ship `forge`, version 1, as data, with source `builtin`, and it
MUST be read-only and cloneable. Its routines MUST be `intake`, `design`, `implement`, `gate`,
`merge`, and `report`. It MUST require one folder with a gate, one `auditor` character template, and
one `coder` character template. It MUST import the policy rule that a merge is the person's unless
the folder says otherwise. It MUST NOT include a code-review routine: the design routine reviews the
plan, and the gate carries the code. A workspace that wants a person on the diff MUST clone the
practice and add a review routine.

## 3. What is not protected

The words of a practice's goal, policy, roles, and steps are the practice's. The exact cards a
routine makes beyond the one-card-per-step rule and the named links are not protected. The order of
practices in a list and the order of routines within a practice are not protected. The text a card's
brief carries from a step's evidence is not protected.

## 4. Tests

The practice suite MUST run against the in-memory and SQLite persistence implementations. The suite MUST import a
practice, read it back equal, list it, and remove it while its cards stay. The suite MUST refuse a
practice that carries a data field. The suite MUST refuse a step that needs a state the ledger does
not have, and the refusal MUST name the step. The suite MUST refuse a step with an approval and no
evidence. The suite MUST refuse an import whose required resource is missing, and the refusal MUST
name the missing resource. The suite MUST refuse a write to a builtin practice and accept a clone
with the same version. The property test MUST expand a generated routine, derive the graph, and find
every step's card once with the links the routine named. The shipped `forge` MUST import into a
workspace with a folder and its templates, and its intake routine MUST expand into cards and links
whose marks follow their approvals.
