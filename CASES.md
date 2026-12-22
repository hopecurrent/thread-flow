# Cases for the design loop

The design loop (`weaves/design-loop/design-loop.stol.json`) had no cases; the
walk-through had six. These seven use the same format, and `stol test` runs them
in this process, with no model, no key, no network, no command, and no wait.

## The command

Run this from the weave's folder, over a folder of cases. Each case names its
weave as `../design-loop.stol.json`:

```
cd weaves/design-loop
stol test cases
```

`stol test` is the pinned `stol` (`D:/hopecurrent/tools/bin/weave/stol` on this
desk; `cargo xtask stol` fetches it in CI). A case is one JSON file. It holds the
records posted, how each command ends, and each record's trace, `said` and
`rests` (`stol/schema/case.schema.json`). A state names the command it runs by
its `take`, its `run` (a list joined with a space, as `send work-item`), or its
`query` (`ci`); `answers.<command>.<id>` holds one answer for each call, in
order. The walk-through's test runs `stol test cases` in the weave's folder
(`crates/walk/tests/weave.rs:251`; `PROG-script-stol`,
`crates/server/src/runner.rs:11`).

## The seven cases

| case | path it pins | rests |
|---|---|---|
| `statement-changes-code` | a plain statement with no title, angles read and issue drafted, every rung passed | `ready` finished |
| `issue-already-written` | a record with a title goes straight to `mechanical`, past the angles | `ready` finished |
| `statement-changes-no-code` | a question changes no code, so `read-issue` refuses it and the refusal goes back | `sent-back` returned |
| `command-cannot-run` | no model key at `read-angles`, tried again, then `broken` | `broken` failed |
| `ci-passes` | a sourced issue goes clean, waits on CI, `ci` passes, confirmed | `confirmed` finished |
| `ci-escapes` | CI fails a clean issue, so the escape goes out and the loop keeps it | `reported` finished |
| `ci-result-needs-a-named-post` | a CI result posted to the start misses `ci-result` | `sent-back` returned |

Each case pins a trace, the `said` names the weave's own moves imply, the fields
the record must hold, and how it rests, so a wrong weave fails.

## Pass

```
$ stol test cases
ok      cases/ci-escapes: ...  r: arriving > mechanical > reading-issue > reading-guidelines > checking-scope > clean > awaiting-ci > escaped > keeping-escape > reported  said rung-cost, rung-cost, rung-cost  rests finished
ok      cases/ci-passes: ...  r: arriving > mechanical > reading-issue > reading-guidelines > checking-scope > clean > awaiting-ci > held-up > keeping-agreed > confirmed  said rung-cost, rung-cost, rung-cost  rests finished
ok      cases/ci-result-needs-a-named-post: ...  r: arriving > mechanical > refused > sent-back  rests returned
ok      cases/command-cannot-run: ...  r: arriving > reading-angles > reading-angles-again > broken  rests failed
ok      cases/issue-already-written: ...  r: arriving > mechanical > reading-issue > reading-guidelines > checking-scope > clean > ready  said rung-cost, rung-cost, rung-cost  rests finished
ok      cases/statement-changes-code: ...  r: arriving > reading-angles > drafting-issue > mechanical > reading-issue > reading-guidelines > checking-scope > clean > ready  said rung-cost, rung-cost, rung-cost, rung-cost, rung-cost  rests finished
ok      cases/statement-changes-no-code: ...  r: arriving > reading-angles > drafting-issue > mechanical > reading-issue > refused > sent-back  said rung-cost, rung-cost, rung-cost  rests returned

7 passed, 0 failed
exit 0
```

## Fail, then pass

Change one state by hand, `ready`'s `"rests": "finished"` to `"failed"`, and the
two cases that end at `ready` fail:

```
$ stol test cases
not ok  cases/issue-already-written: ...
        r: arriving > mechanical > reading-issue > reading-guidelines > checking-scope > clean > ready  said rung-cost, rung-cost, rung-cost  rests failed
        wanted r: ...  rests finished
        the case wants the record r to rest `finished`, and the state `ready` says `failed`
not ok  cases/statement-changes-code: ...
        the case wants the record r to rest `finished`, and the state `ready` says `failed`

5 passed, 2 failed
exit 1
```

Restore the weave, and `stol test cases` prints `7 passed, 0 failed` again (the
weave matches `origin/main` byte for byte).

## `stol check` before and after

```
$ stol check design-loop.stol.json
design-loop.stol.json:196:5: warning: state "ci-result": it is not the start and no way out goes to it; only a post that names it, POST /records?state=ci-result, places a record here
exit 0
```

The cases touch nothing the check reads, so the warning stays the same. The next
section explains it.

## A case cannot reach `ci-result`

The warning holds. Nothing in the weave goes to `ci-result`. A record reaches
that state only by `POST /records?state=ci-result` (the host places a record at
the state the request names; `crates/host/src/host.rs:632-637`). But a `stol
test` case's `post` always sends `POST /records` with no state
(`crates/server/src/test/run.rs:327-340`, `query: None`), and a case has no
other way to name a state. No case reaches `ci-result` at all. Its `run:
["remember", "ci-result"]` and its `unkept` way out never run under `stol test`,
and the warning stands.

This is a limit of `stol test` for an entry state that is not the start (the case
format has no `state` on a post), not a fault in the weave's moves. The case
`ci-result-needs-a-named-post` pins the reachable half. A CI result posted to the
weave's start misses `ci-result`; it has no title and no statement, so it goes to
`mechanical`, which refuses it there.

(The state's `why` says a kept result "is then let go": that holds, since the
engine lets a record go when its command completes with no way out written
(`STOL-gone`, `crates/engine/src/step.rs:491-498`), so `ci-result` needs no
`completed` move.)
