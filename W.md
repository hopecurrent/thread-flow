# B1: the walk tests build their own weave fixture

## What changed

`crates/walk/tests/common/mod.rs` no longer reads `weaves/walk-through` from
the tree. `weave_folder()` builds the weave once, in a temporary folder of the
test's own, and every walk test reads that. The fixture builder runs
`stol new`, then writes the walk-through's own files over the scaffold.

`crates/walk/tests/weave.rs` line 204 no longer names `weaves/walk-through` in
its expected message. The leaf's message now says `run the weave's run.sh`, and
the test expects that.

## The fixture

`build_weave()` in `common/mod.rs`:

1. makes a `Scratch` folder, removed when the process ends;
2. runs `stol new walk-through` in it. The stol is the one `STOL` names, else
   `stol` on the path. When no stol with `new` is here (CI keeps none), the
   same scaffold comes from an embedded copy, so the tests run everywhere;
3. writes the walk-through's own files over the scaffold: the weave, the
   threading, the two jobs, the leaf, `run.sh`, and the six cases;
4. removes the scaffold's own case (`a-record-is-taken-in.json`), so
   `stol test cases` finds the walk-through's six and no other.

The builder overwrites or removes the scaffold's weave and case. What matters
from the scaffold is the folder a weave grows into. The walk tests need much
more than the skeleton `stol new` writes, and `common/mod.rs` embeds each file
because the weave leaves the tree (C2):

- `walk-through.stol.json`: the six states (`reading`, `deciding`, `asking`,
  `gathered`, `stopped`, `broken`), `reading`'s `take: walk`, and the rests.
  `walk_weave_the_kept_weave_has_six_states_and_the_one_command` asserts them.
- `walk-through.json`: the threading (`port 4517`).
- `jobs/add-a-folder.json`, `jobs/add-a-weave.json`: the two jobs, asserted by
  `walk_jobs_the_kept_jobs_add_a_folder_and_add_a_weave`.
- `leaves/walk`: the leaf, run by two tests.
- `cases/*.json`: the six cases, run by
  `walk_weave_the_real_stol_passes_every_case_and_every_way_out_is_taken`.

The leaf's message changed from `run weaves/walk-through/run.sh` to
`run the weave's run.sh`. The tree path is going, and a temporary folder's path
is not the same string on every system (the leaf prints a POSIX path, the test
holds a Windows one), so the message names no tree folder.

## Acceptance

### `cargo test -p thread-flow-walk`, before

```
test result: ok. 0 passed; 0 failed; ... (lib, main)
test result: ok. 49 passed; 0 failed; ... (asking)
test result: ok. 19 passed; 0 failed; ... (command)
test result: FAILED. 29 passed; 1 failed; ... (finding)
error: test failed, to rerun pass `-p thread-flow-walk --test finding`
```

`finding` stops the run before `weave`. Its one failure,
`walk_candidates_a_link_is_not_followed`, is a pre-existing environmental
fault: this account may not make a symbolic link. `--test weave` alone, before:

```
test result: ok. 6 passed; 0 failed; 5 ignored; 0 measured; 0 filtered out
```

### `cargo test -p thread-flow-walk`, after

Same as before: `finding` stops the run at the same pre-existing fault.
`--test weave` alone, after:

```
test result: ok. 6 passed; 0 failed; 5 ignored; 0 measured; 0 filtered out
```

`--test weave -- --ignored`, with the pinned stol in `THREAD_FLOW_STOL_DATA`:

```
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out
```

Every walk test that passed before still passes, and the five that need the
pinned stol pass against the fixture too.

Note: this desk's shell sets `MSYS_NO_PATHCONV=1`, which stops the leaf's POSIX
jobs path from reaching the native command. With it unset, the ordinary case,
all six pass. The pre-existing `finding` fault is a symlink privilege, not this
change.

### The fixture's creation: the `stol new` call and its output

```
$ stol new walk-through
walk-through
walk-through\walk-through.stol.json
walk-through\cases\a-record-is-taken-in.json
walk-through\README.md
walk-through\leaves
walk-through\lib
walk-through\guidelines
walk-through\prompts
exit=0
```

`stol new` writes a weave `stol check` accepts with no fault and `stol test`
passes (1 passed, 0 failed) from its first commit. The fixture builder runs the
same call in its scratch folder, then writes the walk-through's files over it.
