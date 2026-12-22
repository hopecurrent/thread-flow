# W.md, B2, the card-maker test builds its own weave fixture

Task (plan `design/notes/2026-12-22-moving-the-weaves-out.md`, PR #139): the test
`add_weave_is_checked_by_the_kept_stol` at `crates/server/tests/card_maker_tools.rs`
reads `weaves/walk-through`; make it build its own weave in a temporary folder with
`stol new` instead.

## Worktree

The named path `D:/hopecurrent/wt/tf-B2` already held another branch
(`work/b2-known-bad`), and the branch `work/B2` already existed at `origin/main`
(`e34e862`). The worktree is at `D:/hopecurrent/wt/tf-B2x`, on branch
`work/B2`.

## The stol

`stol new` is not in the pinned release `v0.1.0-rc.3` (the desk binary at
`D:/hopecurrent/tools/bin/weave/stol`). It lands in the stol repo's branch
`work/41.1-stol-new` (`a092956 feat: stol new writes a weave`). The newer build
(`D:/hopecurrent/stol/target/debug/stol.exe`) now sits over the desk binary, so
`stol new` is on `PATH` as the task describes. The newer build is compatible:
`check` and `test` give the same results on `weaves/walk-through` and
`weaves/design-loop`.

## The change

`crates/server/tests/card_maker_tools.rs`: the test no longer reads
`weaves/walk-through`. A helper `weave_built_by_stol_new` runs `stol new NAME` in
a fresh folder under the system temp dir and gives back the folder it wrote. The
test then runs `add-weave` in that folder, with the kept `stol` (from
`THREAD_FLOW_STOL_DATA`) checking the fixture, so it still proves the kept stol
checks a card's weave.

## Acceptance

The crate's tests, before and after (the whole `thread-flow-server` crate,
`cargo nextest run -p thread-flow-server --no-fail-fast`):

```
before:  Starting 1244 tests across 55 binaries (12 tests skipped)
         Summary [  31.272s] 1244 tests run: 1220 passed, 24 failed, 12 skipped
after:   Starting 1244 tests across 55 binaries (12 tests skipped)
         Summary [  46.043s] 1244 tests run: 1220 passed, 24 failed, 12 skipped
```

The 24 failures are the same known desk faults before and after (accept 1,
disk 4, files_contract 7, runner 12). The change adds none.

The test itself, run by hand with the ignored test included, passes:

```
$ cargo nextest run -p thread-flow-server --test card_maker_tools \
    --run-ignored all -E 'test(add_weave_is_checked_by_the_kept_stol)'
    Starting 1 test across 1 binary (36 tests skipped)
        PASS [   0.365s] (1/1) thread-flow-server::card_maker_tools add_weave_is_checked_by_the_kept_stol
     Summary [   0.365s] 1 test run: 1 passed, 36 skipped
```

The fixture's creation, `stol new walk-through` in an empty folder:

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
exit 0
$ stol check walk-through/walk-through.stol.json   # exit 0
$ (cd walk-through && stol test cases)             # 1 passed, 0 failed
```

## Kept

The test still proves the kept `stol` checks a card's weave: it runs `add-weave`
with `KeptStol::of(THREAD_FLOW_STOL_DATA)` and asserts the permit's
`CHECKED_BY` holds the kept release's version. Only the weave's source changed,
from a folder in the tree to one the test builds for itself.
