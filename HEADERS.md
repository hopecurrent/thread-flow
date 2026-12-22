# Dropping the colon from decision header fields

Work branch `work/adr-headers` (worktree `D:/hopecurrent/wt/tf-adr-headers`),
based on `origin/main` @ 28b10d2.

## What changed

Every file in `design/decisions/` carries a leading block of field lines
(`- Status: …`, `- Date: …`, `- Affects: …`, `- Specs: …`, and so on). The
house style put a colon after the field name. `Google.Colons` demands a
lowercase word after a colon and `Voices.ColonReveal` refuses one, so
`- Status: Accepted` failed the first rule and `- Affects: the domain` failed
the second. The edit drops the colon on the leading field block of all 36 files:

    - Status: Accepted            ->  - Status Accepted
    - Date: 2026-12-21            ->  - Date 2026-12-21
    - Affects: the domain, …      ->  - Affects the domain, …
    - Specs: `specs/03-service.md` ->  - Specs `specs/03-service.md`

Only the field-name lines change. The edit leaves continuation lines (indented
wraps of a field) and every body bullet untouched. A script did the edit, so the
diff is exactly one colon per field line.

## Convention document

No `design/decisions/README.md` exists, and no other file states the header
shape. `AGENTS.md` only says "a decision is a numbered file in
`design/decisions/`, append-only". The only files that show the old colon form
are the decisions themselves, so nothing else needs an update. (Confirmed:
`grep -rn '^- Status' .` outside `design/decisions/` finds nothing.)

## Vale, file by file

`vale --config D:/hopecurrent/spec/vale/vale.ini <file>` (vale 3.30.0 here;
the desk has 3.26, CI 3.30). Three warnings stood on changed field lines, and
the fix rewrites each one. Every suggestion stays standing:

- `0007` line 6, `write-good.Passive` "is named": `… where a doer is named`
  -> `… where the spec names a doer`.
- `0033` line 5, `Google.OxfordComma`: `… the spec of weaves and of knowledge`
  -> `… the spec of weaves, and of knowledge`.
- `0034` line 5, `Google.OxfordComma`: `… folders, gates and merges`
  -> `… folders, gates, and merges`.

After the fix, **36 of 36 files report 0 errors, 0 warnings on their changed
(header) lines**, the lines the org's check reads. Only 3 of 36 (0026, 0027,
0028) also report `0 errors, 0 warnings` for the whole file. The other 33
carry pre-existing errors and warnings on unchanged body lines (`Google.EmDash`,
`write-good.ThereIs`, `write-good.So`, …). The changed-line check does not read
those lines, and the task forbids rewriting them.

Per-file vale summary (whole file):

```
0001  0 errors,  8 warnings      0019  7 errors, 16 warnings
0002  1 errors, 13 warnings      0020  0 errors,  8 warnings
0003  3 errors,  6 warnings      0021  3 errors, 36 warnings
0004  0 errors,  6 warnings      0022  0 errors, 16 warnings
0005  1 errors, 11 warnings      0023  0 errors, 25 warnings
0006  1 errors,  8 warnings      0024  0 errors, 16 warnings
0007  0 errors,  6 warnings      0025  0 errors,  2 warnings
0008  3 errors, 10 warnings      0026  0 errors,  0 warnings
0009  4 errors, 16 warnings      0027  0 errors,  0 warnings
0010  0 errors, 21 warnings      0028  0 errors,  0 warnings
0011  1 errors, 12 warnings      0029  1 errors, 16 warnings
0012  0 errors,  8 warnings      0030  0 errors,  2 warnings
0013  2 errors,  9 warnings      0031  5 errors, 13 warnings
0014  0 errors,  7 warnings      0032  8 errors, 23 warnings
0015  0 errors,  4 warnings      0033  6 errors,  5 warnings
0016  2 errors,  5 warnings      0034 11 errors, 19 warnings
0017  0 errors, 16 warnings      0035  9 errors, 24 warnings
0018  0 errors,  4 warnings      0036  8 errors, 18 warnings
```

Whole-file `0 errors, 0 warnings`: **3 of 36** (0026, 0027, 0028).
Changed-line (header) `0 errors, 0 warnings`: **36 of 36**.

## `cargo xtask lint`

The build was cheap here (about 9 seconds), so `cargo xtask lint` ran. Its
prose step runs vale with the same config over the repo's `*.md` and gates only
on the lines this branch changes. It passes the decision files (0 findings on
their changed lines) and fails only on this report file, which the fix then
rewrites until clean.

## Nothing asserts the header shape

`grep -rn 'Status:' crates/ .github/ | grep -v ExitStatus` matches only Rust
enum variants (`Status::Finished`, `Status::Draft`, …) in
`crates/service/src/cards.rs` and the service tests, so nothing asserts a
decision's header. No workflow reads the header shape.

## Diff stat

```
 design/decisions/0001-threads-are-first-class.md               |  8 ++++----
 design/decisions/0002-email-is-the-first-channel.md            |  8 ++++----
 design/decisions/0003-resources-and-assignments-are-first-class.md |  8 ++++----
 design/decisions/0004-characters-are-templates-on-our-runtime.md  |  8 ++++----
 design/decisions/0005-openai-compatible-is-a-model-turn-adapter.md |  8 ++++----
 design/decisions/0006-configuration-is-a-resource-registry.md  |  8 ++++----
 design/decisions/0007-characters-own-their-runs.md             |  8 ++++----
 design/decisions/0008-work-is-shared-in-one-workspace.md       | 10 +++++-----
 design/decisions/0009-parts-are-named-for-what-they-answer.md  |  8 ++++----
 design/decisions/0010-setup-is-the-first-card.md               |  8 ++++----
 design/decisions/0011-setup-starts-from-a-new-card.md          | 10 +++++-----
 design/decisions/0012-dispatch-takes-a-strategy.md             |  8 ++++----
 design/decisions/0013-practices-import-into-a-workspace.md     | 10 +++++-----
 design/decisions/0014-membership-and-policy-scope.md           | 10 +++++-----
 design/decisions/0015-end-to-end-proof-is-a-gated-tape.md       |  8 ++++----
 design/decisions/0016-the-bar-is-for-shipped-code.md           |  8 ++++----
 design/decisions/0017-the-first-release-requires-a-model.md    |  8 ++++----
 design/decisions/0018-the-dealer-is-a-role.md                  | 10 +++++-----
 design/decisions/0019-resources-are-capability-bundles.md      |  8 ++++----
 design/decisions/0020-notifications-are-the-wrappers-act.md    |  8 ++++----
 design/decisions/0021-a-running-weave-is-a-resource.md         |  8 ++++----
 design/decisions/0022-stol-is-a-pinned-release.md              | 10 +++++-----
 design/decisions/0023-the-last-reading-of-a-record-is-kept.md  | 10 +++++-----
 design/decisions/0024-one-home-for-each-fact-one-door-to-a-model.md | 10 +++++-----
 design/decisions/0025-what-differs-by-system-is-one-part.md    |  8 ++++----
 design/decisions/0026-the-windows-file-calls-windows-itself.md |  8 ++++----
 design/decisions/0027-this-machine-is-the-system-parts.md      |  8 ++++----
 design/decisions/0028-one-tls-in-rust-on-every-system.md       |  6 +++---
 design/decisions/0029-the-first-knowledge-index-is-sql-full-text-search.md |  8 ++++----
 design/decisions/0030-what-fills-a-request.md                  | 10 +++++-----
 design/decisions/0031-a-card-is-a-task.md                      |  8 ++++----
 design/decisions/0032-knowledge-is-a-portion-behind-the-seam.md |  8 ++++----
 design/decisions/0033-what-thread-flow-knows-and-where-a-weave-writes.md |  8 ++++----
 design/decisions/0034-the-app-owns-abilities-and-records.md    |  8 ++++----
 design/decisions/0035-practice-is-parked.md                    |  8 ++++----
 design/decisions/0036-the-designs-nouns.md                     |  8 ++++----
 36 files changed, 152 insertions(+), 152 deletions(-)
```

## One whole file, showing the field block

`design/decisions/0030-what-fills-a-request.md`:

```diff
@@ -1,14 +1,14 @@
 # 0030. What fills a request: contributors offer pieces, an allocator chooses
 
-- Status: `Accepted`
-- Date: 2026-12-18
-- Affects: `crates/domain` (the pieces, the allocator and the first allocator), `crates/service`
+- Status `Accepted`
+- Date 2026-12-18
+- Affects `crates/domain` (the pieces, the allocator and the first allocator), `crates/service`
   (the contributors, the turn they read, `context.rs`, the core's answer for context),
   `crates/server` (the room the host loop passes), `crates/protocol` and the screens (later: what
   went in, shown on the card)
-- Spec: `specs/03-service.md` (`RUN-context`, `RUN-told-order`, and the `RUN-blocks` family, in
+- Spec `specs/03-service.md` (`RUN-context`, `RUN-told-order`, and the `RUN-blocks` family, in
   later items)
-- Research: `design/notes/2026-12-18-what-fills-a-request-research.md`
+- Research `design/notes/2026-12-18-what-fills-a-request-research.md`
 - Builds on decision 0029 and `design/notes/2026-12-18-working-memory.md`
 
 ## Context
```

## Left unfixed

- The pre-existing errors and warnings on unchanged body lines (33 files). The
  org's check reads changed lines only, and the task forbids rewriting a
  decision's words beyond the colon and the warnings on the changed lines. The
  fix silences no rule and adds no exclusion or ignore.
- Nothing else. `cargo xtask lint` passes once this report file is clean.
