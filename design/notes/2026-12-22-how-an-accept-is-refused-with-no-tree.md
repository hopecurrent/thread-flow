# How the app refuses an accept with no tree

Date: 2026-12-22

This note designs task A1 of `2026-12-22-the-tree-leaves-the-app.md`: the accept's refusal, once
the app holds no tree. It changes no code and no decision. It reads `crates/service/src/core.rs`
and `crates/domain/src/entry.rs` as they stand today, and another agent is editing that code now,
so the line numbers below are loose. It resolves with decision 0034 point 7, decision 0038, and
`specs/03-service.md` (`GATE-fresh`, `MERGE-once`).

## What the refusal must guarantee

An accept of a code card means one merge, of exactly the sha whose gate had just gone green. The
app refuses an accept whose evidence is absent, red, or for another sha, and the refusal names the
sha the evidence read. A refused accept changes nothing in the tree. One merge key merges once: the
app refuses a second accept for that key, and the merge is the person's accept alone. This is
`MERGE-once` with `GATE-fresh`, and decision 0034 point 7 keeps it wherever the process lives.

## What the app can still check, and what the process must tell it

Today the app holds the tree, so it does the whole check itself. `land_through_merge` (`core.rs`,
near `:1214`) picks the folder through `folder_for` (`:3734`), reads the place's head from the run
or from `forge.head` (`:1222`), finds the last `Change::Gate` for that card and folder (`:1233`),
refuses when the gate is absent, red, or for another sha, and merges through the port (`:1292`).

With no tree in its hands the app keeps its own records, and it still reads them. It can:

- read the last `Change::Gate` for the card, and every `Change::Merge` for the merge key;
- read the card's state and its wait;
- refuse, and name the sha it read.

It can no longer pick a tree, read the place's head, run the gate, or merge. The process must tell
it three things instead: the sha the gate ran on, the outcome, and the sha that is the place's head,
which is the sha the accept merges. The process also names the branch the merge lands on, and the
tree it worked in, in the process's own words.

## The shape of that telling

The process posts one record when its gate ends. The app reads it, and the record carries these
fields:

| field | what it holds |
|---|---|
| `card` | the card the record is about |
| `folder` | the tree the process worked in, in the process's own word |
| `branch` | the branch the accept merges onto |
| `gate_sha` | the sha the gate ran on |
| `head` | the place's head sha, the sha the accept merges |
| `outcome` | `green` or `red` |
| `log_tail` | the end of the gate's output, bounded |

The app writes its own `Change::Gate { card, sha, outcome, log_tail }` from the record, and the
`folder` field leaves that entry (task B3). On the person's accept the app reads its last
`Change::Gate` for the card, and refuses when the entry is absent, red, or when its sha is not the
record's `head`. A fresh green entry lets the accept go: the app asks the process to merge `head`
onto `branch`, and writes `Change::Merge { card, branch, sha }` when the process answers that it
landed. The app holds no tree. The record holds the tree.

The merge key needs one more word. Today `MERGE-once` keys on `(folder, branch, sha)`, and the app
checks that key against its own `Change::Merge` entries (`core.rs`, near `:1272`). The entry loses
the folder (task B3), so the key the app can hold is `(branch, sha)`. A sha names one commit, so
the app still refuses a second accept for the same branch and sha. The tree sense of the key moves
to the record, where the process holds it. This narrows the key, and the weakenings below name it,
so a later change that drops the sha too counts as a further one.

## The cases a weave's own cases must state

0038 makes a weave's cases the specification: the process moves into the weave once that weave's
cases state the four decisions the core makes today. For the refusal, the weave's cases must state:

- the gate runs on the place's head, and a green gate is one entry for that sha;
- a red gate refuses the accept and names the sha;
- an absent gate refuses the accept and names the sha;
- the app refuses a green gate for another sha, and names the sha the entry read;
- one merge key merges once, and a second accept for it changes nothing;
- a merge that conflicts refuses the accept, names the files, and returns the card to promised with
  its place kept;
- a merge that lands advances the branch, discards the place, and keeps the merge as an entry.

These are the cases the app's own tests hold today (`crates/service/tests/gate_merge.rs`), and
0038 moves their weight to the weave's cases.

## The tests the app keeps

The app keeps the accept tests in `crates/service/tests/gate_merge.rs`. Each pins one part of the
guarantee:

- `gate_run_a_code_run_starts_the_folders_gate_on_the_head_sha` pins that the gate starts on the
  head sha.
- `gate_run_a_green_gate_is_an_entry_for_the_head_sha` pins that a green gate is one entry for the
  head.
- `gate_fresh_a_red_gate_refuses_the_accept_and_names_the_sha` pins the red refusal and the sha it
  names.
- `gate_fresh_an_absent_gate_refuses_the_accept_and_names_the_sha` pins the absent refusal and the
  sha it names.
- `gate_fresh_a_green_gate_for_another_sha_is_refused` pins the stale refusal, and that the tree
  merges nothing.
- `merge_once_a_green_gate_and_the_accept_merge_one_sha` pins one merge of the head sha, and that
  the process discards the place after.
- `merge_once_a_second_accept_changes_nothing` pins that one key merges once.
- `merge_conflict_returns_the_card_to_promised_and_keeps_the_place` pins the conflict refusal and
  the kept place.
- `merge_once_a_merge_kind_has_no_default_row_and_no_tool_reaches_it` pins that no character's tool
  reaches the merge.

The tests read the app's own entries and the folder fake. Once the app holds no tree, the folder
fake becomes the process's record, and the same names hold the same checks against it.

## What would count as weakening the guarantee

A later change weakens the guarantee when it does any of these:

- refuses an accept without naming the sha the evidence read;
- accepts a red gate, or an absent one, or a gate for a sha that is not the head;
- lets a second accept for one merge key merge again;
- lets anything but the person's accept merge, or lets a character's tool reach the merge;
- merges a sha the app cannot match to a green gate entry;
- drops the sha from the merge key, so a key merges more than the commit it names;
- lets the app merge without the process telling it the head.

A change that does one of these is a change to the guarantee, and needs a decision rather than a
patch.

## What this note does not settle

- The record's exact spelling, and whether the app reads it once at rest or on each accept.
- Whether the app writes the `Change::Gate` entry from the record, or the record stands in its
  place.
- Whether the merge key keeps the tree sense, and where the process holds it.
- The name of the process's record, and the port call that posts it.
