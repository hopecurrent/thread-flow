---
date: 2026-12-13
state: ready
size: S
blocked-by: []
waits-on: []
touches: [sift/leaves/read, sift/prompts/read.md, sift/test/read]
---

# 1. `read`: one reading of an idea

The state `reading` runs `["read", "reading"]` as a `take`. The record is a copy of an idea:
`is: "reading"`, `parent`, and `text`, the idea as said.

## What to build

- One request to `SIFT_READ_MODEL`. The fixed text is `prompts/read.md`, then the lines of
  `examples/<state>.jsonl`, where `<state>` is the command's argument; a state with no file has no
  examples.
- The reply follows a schema: `things`, a list of `{says, kind, about}`, the concrete things in
  the idea, and `takes_for_granted`, a list of sentences the idea assumes.
- `kind` is one of `check`, `step`, `order`, `example`, `warning`, `wish`.
- The command adds `things` and `takes_for_granted` to the record.

## Done when

- With the stand-in, a reading record comes out with both fields and nothing else changed.
- A reply that breaks the schema fails the command.
- Exit 3 from the stand-in gives `result: "waiting"`.
