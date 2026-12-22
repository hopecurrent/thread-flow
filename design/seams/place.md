# The place seam

**Question.** How does a card's run get a real place to work in?

**Answer.** The place seam is the ability the app provides to work on a versioned place. It turns a
card's work into a git worktree under a configured root, and answers the eight git calls that move
work from that place into the repository. The place is a real location rather than a cache or a
virtual path. The port is `thread_flow_ports::place`; the git adapter is in
`thread_flow_server::folder`; the fake is in `thread_flow_testkit::folder`.

The requirements are `FOLD-kind`, `FOLD-body`, `FOLD-patience`, `FOLD-validate`, `FOLD-scripts`, `FOLD-place`,
`FOLD-calls`, `FOLD-one-card`, `FOLD-write`, `FOLD-remove`, and `FOLD-gone` in
[`specs/06-resources.md`](../../specs/06-resources.md).

## The two sides

| side | what it knows |
|---|---|
| `service` | the place seam is the ability the app provides; the body it reads names a location, a branch, a gate, a place root, a merge policy, a patience, and a source; it depends on `ports`, never on git |
| `ports` | the eight calls and their answers: `Place`, `Head`, `Committed`, `Merge`, `OutsideEvent`, `Cursor`, and `Location` |
| `server` | the git adapter: `worktree add`, staging and commit, push without force, a merge that answers `Already`, `forget`, and `observe` |
| `testkit` | the fake, with one trouble class for each refusal |

## The place

A place path is a function of the place root and the card number only. A git place is `git worktree
add` at the revision, under that root. A seam that names no place root gets `places/<name>` in the
server's data. A document set, or a seam that holds that data, answers `Unsupported`; it never copies
itself so that a change looks possible.

The seam reads the repository's own checkout to make the worktree. Only a merge on an explicit
accept writes it, and only while it stands on the branch the merge names. The seam makes the commit
in git's own store first, so a conflict touches no file; then the branch moves on to it. A card's commit and push happen in the place.

## The run that uses a place

A run whose character may change a file opens its card's place through `open(folder, rev, card)`, and
that place is the run's working folder (`RUN-forge-flow`). The card's `local` scripts run there,
and so do its folder's (`FOLD-scripts`); the
folder's `build` script is the gate and is not a tool the character may run. When the run ends, it
commits once with a message built from the card's number and brief, pushes the commit to one branch
named from the card, and enters the assignment's one wait on the gate. It never reports the card
done (`RUN-branch`, `ASG-wait-done`). A retry opens the same place and branch, so it makes no second
branch; a failed or stopped run leaves both for the next try.

## The eight calls

| call | answers |
|---|---|
| `open(folder, rev, card)` | `Place { root, head, branch }`; idempotent per `(folder, card)` |
| `head(folder, card)` | the place's sha and branch |
| `commit(folder, card, message)` | `Nothing`, or `Sha(sha)`; staging included |
| `push(folder, card, branch, sha)` | refuses the default branch and force |
| `merge(folder, branch, sha)` | `Done`, `Already`, or `Conflict(paths)` |
| `diff(folder, card)` | what the place has committed since it left the default branch, as git's text |
| `forget(folder, card)` | removes the place, keeps the branch |
| `observe(folder, after)` | `(Vec<OutsideEvent>, Cursor)` for what happened outside since `after` |

`Already` is the idempotency key: one `(folder, branch, sha)` lands once. The seam offers no `fetch`
and no `changed` call. `open` resolves the revision and fetches when it must; the place is a
real directory; `commit` answering `Nothing` is the answer to whether anything changed.

The server's adapter follows the registry Settings writes: it reads the folder a call names there
on every call, so a folder added while the server runs has a place at once, and a removed one is
unknown at once (`FOLD-calls`).

The gate is not in this seam. It runs through the service's existing `Runner`, because a gate here
would be the adapter's opinion about the bar. The gate's result is an entry the service keeps
outside the folder, with the sha it ran on and the end of its output. The person's accept reads
that entry and calls `merge(folder, branch, sha)`; the merge key lands once, and a conflict leaves
the folder and the place as they were (`GATE-run`, `GATE-fresh`, `MERGE-once`, `MERGE-conflict`,
`MERGE-after` in [`specs/03-service.md`](../../specs/03-service.md)).

## The outside's facts

The cursor is the commit each branch stood on at the last look, as `git for-each-ref` lists them. The
git adapter compares it with the branches now: a branch that moved is a push, and a branch whose head
is among the commits the default branch gained (`git rev-list new ^old`) is a merge of that branch.
The adapter counts nothing, so a deleted or rewritten branch hides nothing, and a folder first seen
now starts now.

An adapter that knows a gate's result, a review, or a close reports that too. Each report is one
`OutsideEvent` with its folder, its kind, an external id at the source, and the branch or the sha
the fact is about. The core finds the card from that name and never picks one for a fact that names
none (`OUT-card`). The core applies the fact once by `(folder, kind, external id, sha)` and keeps
the applied keys and each folder's cursor in the store. The wake table belongs to the card's
routine, not to this seam: the adapter says what happened, and the core says what that means for the
card (`OUT-*` in [`specs/03-service.md`](../../specs/03-service.md)).

## One card, one place

A card names at most one place. A change spanning places is a set of cards joined by `part of` and
ordered by `waits on`. That keeps the place path a function of `(folder, card)` and nothing else.

## No store migration

A place is a new value in the resource table's `kind` column rather than a new table or column. The
store already keeps `kind` as text, so this seam adds data, not schema.
