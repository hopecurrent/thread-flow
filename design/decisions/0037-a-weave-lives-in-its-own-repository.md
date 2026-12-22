# 0037. A weave lives in its own repository

- Status: Accepted
- Date: 2026-12-22
- Affects: where a weave may live, this app's tree, this app's tests, `stol`
- Specs: `specs/11-weaves.md`

## The decision

A weave lives in its own repository. The scaffold a weave starts from ships with `stol`, the
program that runs weaves. This app holds no weave of its own.

The app knows how to load a weave, run one, and talk to one, wherever it sits, local or
remote, and that is all it knows about them. Its tree is not a home for a weave, and a weave's
tree is not a home for the app.

## Why

A weave is a process a person owns and uses again, in whatever app calls for it. An app is one
of the places a weave runs, so a weave kept inside one app ties a reusable thing to a single
user of it.

This happened once already. The design loop began in its own repository, and it moved into
this one to make a single task easier. That move put a process which has nothing to do with
the app into the app's tree, and it made every later change to the weave a change to this
app's history.

The tests that came with it now compile the weave's own words into the app's binary:

    crates/server/src/design_loop.rs:52   include_str!("../../../weaves/design-loop/design-loop.stol.json")
    crates/server/src/design_loop.rs:56   include_str!("../../../weaves/design-loop/leaves/check-scope")
    crates/server/src/design_loop.rs:60   include_str!("../../../weaves/design-loop/leaves/ci")
    crates/server/src/design_loop.rs:64   include_str!("../../../weaves/design-loop/leaves/draft-issue")
    crates/server/src/design_loop.rs:68   include_str!("../../../weaves/design-loop/leaves/mechanical")

Every leaf follows the same way. The app can run that weave from nowhere but its own source
tree, and a person cannot point it at their copy of the weave at all. The app also cannot ship
a weave's newer version without shipping a new app.

The same holds for a target. The page and the checks that judge it are the thing worked on, not
the app, so they belong in the repository of what they are.

## Consequences

- `weaves/design-loop` and `weaves/walk-through` leave this repository for their own. The app
  loads a weave from wherever it sits, at run time, and stops compiling a weave's words in.
- The first target, `targets/first-page`, leaves for its own repository. The app never learns
  what a target is.
- The app's tests hold at most what a test needs to load and run a weave: a fixture, and no
  more than a fixture. A weave kept in the tree for a test is still a weave kept in the tree.
- `stol` ships the scaffold a weave starts from: its states and its ways out, its leaves, its
  libraries, its guidelines, and its cases, so that a hand-written weave passes its own cases
  from its first commit. A generator that lives in one app repeats the same mistake in the
  other direction.

## Open

- What the scaffold holds, and whether `stol new` writes a walking skeleton, one state with one
  way out and one case, or a fuller shape.
- Whether a weave's versions travel with the weave or stay with the host that runs it.
- What an app's tests may keep once no weave may live in its tree.
