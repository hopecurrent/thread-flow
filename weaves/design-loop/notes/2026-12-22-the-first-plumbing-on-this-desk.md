# The first plumbing run on this desk

The design loop's weave has never run on this machine. Its document is
valid, and its seven cases pass under `stol test`. No record has gone
through its states here. This note records the first run. One record
made one pass through the weave, and this note gives the exact place it
stopped.

## The commands

This run started the weave the way its own help says, with the document
alone. It posted one record to its start, and read the trace back.

```sh
# the worktree
git -C D:/hopecurrent/thread-flow fetch origin
git -C D:/hopecurrent/thread-flow worktree add D:/hopecurrent/wt/tf-first-run -b work/first-run-plumbing origin/main

# in D:/hopecurrent/wt/tf-first-run/weaves/design-loop, with
# /d/hopecurrent/tools/bin/weave on the PATH
stol check design-loop.stol.json          # before
stol test cases
stol design-loop.stol.json --port 4251    # the weave, in the foreground

# from another shell
curl -sS -X POST "http://127.0.0.1:4251/records" \
  -H 'content-type: application/json' \
  -H 'Idempotency-Key: "first-run-1"' \
  --data-binary @first-record.json
curl -sS "http://127.0.0.1:4251/records/1"
stol check design-loop.stol.json          # after
```

The record is the first target's own brief, verbatim, with a local path
as its `source`:

```json
{"statement": "I want a page headed 'Notes' where a person types a note and sends it, and what they wrote is kept in answers.txt.", "source": {"path": "D:/hopecurrent/wt/tf-first-run"}}
```

The post answered `{"id":"1"}` with HTTP 201.

## The trace

The record entered four states. The start runs no command. The two
states after it run the one leaf, `read-angles`, and it failed both
times. The record came to rest in `broken`.

| state | its leaf | what the leaf printed | way out |
|---|---|---|---|
| `arriving` | none | nothing | `when`: to `reading-angles` |
| `reading-angles` | `read-angles` | the line below, exit 1 | `failed`: to `reading-angles-again` |
| `reading-angles-again` | `read-angles` | the same line, exit 1 | `failed`: to `broken` |
| `broken` | none | nothing | rests `failed` |

The leaf's one line, on standard error, both times:

```text
read-angles: scripts/setup has not been run on this machine, or did not finish; not found: the spec's Vale style. Run /d/hopecurrent/wt/tf-first-run/weaves/design-loop/scripts/setup once
```

The stol's own log says the same, once for each run:

```text
stol: command 1: read-angles: scripts/setup has not been run on this machine, or did not finish; not found: the spec's Vale style. Run /d/hopecurrent/wt/tf-first-run/weaves/design-loop/scripts/setup once
stol: command 2: read-angles: scripts/setup has not been run on this machine, or did not finish; not found: the spec's Vale style. Run /d/hopecurrent/wt/tf-first-run/weaves/design-loop/scripts/setup once
```

## Where it stopped, and why

The record stopped in `broken`, resting `failed`, at the second run of
`read-angles`. The stop names its reason, so it counts as clean.

The reason is not the model call. `read-angles` reads `lib/settings`
first, and that file calls `set_up`. `set_up` ends the command with
exit 1 when a tool or the spec's Vale style is absent. On this desk the
tools are present, and the spec's Vale style is absent. The leaf
stopped before it built a request.

The model call is the next gate, and the gate past this one. With the
style's folder named in `DESIGN_LOOP_SPEC_STYLE`, the same leaf on the
same record reaches the key check and prints:

```text
read-angles: OPENROUTER_API_KEY is not set: it holds the OpenRouter key
```

That is the stop the task expected. It lies one gate past the one this
desk hit. The record never reached `send`, `report-stuck` or `remember`,
so nothing left this desk.

## What the weave needs to start here

The document alone starts the weave. `stol design-loop.stol.json` binds
a port and serves it. To start, the weave needs no threading, no host
file, and no environment variable. The document names no token, so the
stol is open on loopback, and it says so.

The first leaf needs more than the document and a record. It reads
`lib/settings`, which needs these:

| what | where it looks | present? |
|---|---|---|
| `jq`, `cue`, `vale` | on the PATH `scripts/setup --path` prints | yes, in `/d/hopecurrent/tools/bin/weave` |
| `curl`, `git` | on the PATH | yes, in `/ucrt64/bin` |
| the spec's Vale style | `DESIGN_LOOP_SPEC_STYLE`, else `~/.local/share/hopecurrent-spec/HopeCurrent`, else `/usr/local/share/hopecurrent-spec/HopeCurrent` | no |
| a folder for costs | `DESIGN_LOOP_DATA`, else `~/.local/share/design-loop` | not made, and not needed until a call happens |

`scripts/setup --check` agrees. It reports `spec missing (wants
e5c4b11a)` and `socat missing`. Every other tool is there. The style
sits in this desk's spec checkout at
`/d/hopecurrent/spec/vale/styles/HopeCurrent`, but not where the weave
looks for it.

## A script written for Linux or macOS

No leaf in this path failed for that reason. `read-angles` stopped on
the missing style, which a Linux or macOS desk without a `scripts/setup`
run would also hit.

One script the leaf runs does assume Linux or macOS. `lib/settings`
calls `scripts/setup --path` on every command, and that path works here.
The install path does not. `scripts/setup` line 440 is:

```sh
*) say "this script installs on macOS and Linux, not $os" ;;
```

On this desk `uname -s` prints `MSYS_NT-10.0-26300`, so a run of
`scripts/setup` with no argument says:

```text
setup: this script installs on macOS and Linux, not MSYS_NT-10.0-26300
```

The tools are present anyway, so this line did not stop the record. It
explains why the weave's own setup cannot install the tools on Windows.

## `stol check`, unchanged by the run

Before the run:

```text
design-loop.stol.json:196:5: warning: state "ci-result": it is not the start and no way out goes to it; only a post that names it, POST /records?state=ci-result, places a record here
```

Exit 0. After the run, the same line and exit 0. The run changed
nothing in the weave.

## What the run left behind

The run left nothing outside the worktree. The style install did not
finish, so `~/.local/share/hopecurrent-spec` never appeared. No
`costs.jsonl` appeared, because no call happened. The worktree is clean.
