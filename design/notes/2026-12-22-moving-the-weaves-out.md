# Moving the weaves out of the app

Date: 2026-12-22

Follows decision 0037, and the conformance audit of the same date (pull request #138). The audit
found this app standing behind five decisions, and this note takes the first of them: a weave
lives in its own repository, and this app holds no weave of its own.

## What stands in the way

- `crates/server/src/design_loop.rs` compiles the design loop into the app: 33 `include_str!`
  calls over its document and every leaf.
- 14 files under `crates/` name `weaves/`.
- `weaves/design-loop`, `weaves/walk-through`, and `targets/first-page` sit in this tree.
- `specs/11-weaves.md` describes a weave's body, its settings, and its token, which is stol's
  document format living inside this app.
- The app's tests need a weave in the tree before they run at all.

## The items

Each item names what changes, its size, and what holds it afterwards. An item is one pull request.

**W1, the app reads a weave's words at run time.** The document and its leaves come from a folder
the app reads, or from a running weave's own surface, rather than from `include_str!`. The
builtin weave becomes a weave whose place the app knows, not a weave the app compiled in. Size M.
Held by R1.

**W2, the design loop leaves for its own repository.** The weave moves to its own repository at a
pinned version, and the app points at it. Size S, after W1.

**W3, the app's tests stop needing a weave in the tree.** Two ways, and both are open: a test
drives the hub as a person's client would, or it builds a fixture weave in a temporary folder with
`stol new` and points the app at it. `stol new` writes a weave that passes `stol check` and
`stol test` from its first commit, so a fixture costs one command and no repository. Size S.

**W4, the walk-through weave leaves.** It moves beside the design loop, or it becomes the fixture
W3 builds. Size XS.

**W5, the first target leaves.** `targets/first-page` moves to a repository of its own, which
holds a page and the checks that judge it. The app never learns what a target is. Size XS.

**W6, the specs stop describing stol's format.** Every line of `specs/11-weaves.md` that states a
weave's body, its settings, or its token becomes a question: does the app need this to hand work
over, or can the weave say it? Size M. Held by R2.

**W7, a character receives the weave's document.** The app finds a weave, hands its words to the
character, and parses nothing, so a weave written to a newer format stays readable and a format
the app cannot read stays visible. This is the decision of pull request #135. Size S.

## The rules

A boundary holds only when something holds it. Today exactly one boundary in this app has a
check, `no_source_outside_the_part_names_a_system` in `crates/system/tests/one_part.rs`, and it
caught a shortcut across that boundary on the day it mattered. One boundary has the crate graph
and no check, `the domain has no IO`. Five boundaries have nothing, which is how five decisions
drifted in two days.

Each rule below is a test that reads the tree, in the style of `one_part.rs`. It lands with the
item that needs it, so a rule arrives before the drift it prevents.

- **R1.** Nothing under `crates/` or `app/` names `weaves/`, and no source compiles a weave in
  with `include_str!`. Lands with W1.
- **R2.** `specs/` does not state a weave's document format: no `WEAVE-runs`, `WEAVE-env`, or
  `WEAVE-token` in this app's own words. Lands with W6.
- **R3.** The purge list in `design/glossary.md` holds, so none of its words appears as a concept
  in the app's code or its specs. Lands with the purge work.
- **R4.** The domain has no IO, held by a check rather than by the crate graph alone. Size XS,
  and it can land at any time.
- **R5.** A decision's header carries its fields without colons, since a colon after a field name
  fails the org's prose check both ways: `Google.Colons` demands a lowercase word after it and
  `Voices.ColonReveal` refuses one. This one belongs in `AGENTS.md`, where the rules about
  decisions already live, rather than in a test.

## Order

1. **W1**, the enabling change, with **R1**.
2. **W3**, the proof that the app can run a weave it holds no copy of.
3. **W2**, the move itself, now that the app can point elsewhere.
4. **W4** and **W5**, both XS.
5. **W6**, so the words follow the code, with **R2**.
6. **W7** whenever the app must run a weave it did not write, which is the same moment the
   design loop stops being the only weave it knows.

**R4** and **R5** wait for nothing and can land first.
