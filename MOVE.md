# Applying ADR 0033: the design loop's own words move into the weave

Branch: `work/move-notes`. Decision: `design/decisions/0033-what-thread-flow-knows-and-where-a-weave-writes.md`
(accepted). Rule: "A weave's own words live with the weave, in its home (`weaves/<name>/`) ... The
app's design notes are for the app — its ports, its seams, its machinery — and never for a weave."

## Destination and why

`weaves/design-loop/notes/`. The weave's home is already organised by *kind* of file —
`guidelines/`, `leaves/`, `lib/`, `prompts/`, `mechanical/` — so a `notes/` directory is the shape
that fits: it keeps the loop's own prose together, beside the weave's prompts and guidelines, and
away from the app's `design/notes/`. Vale reads only a scratch folder's `title.md`/`body.md`/
`done.md` (`mechanical/vale.ini`), and the CUE rules read the weave's prompts and guidelines, so
prose under `notes/` does not enter the weave's mechanical lint. Filenames keep their dates.

## Judgement of each note

- `2026-12-18-design-loop-in-thread-flow.md` — the loop's own story (a runbook to register the
  weave, its settings, its port). MOVES whole.
- `2026-12-21-builtin-design-loop.md` — the loop's own story (why the program holds this weave,
  what it vendors). MOVES whole.
- `2026-12-18-first-loop-tasks.md` — the loop's own story (the waves that built the first loop).
  MOVES whole.
- `2026-12-21-driving-the-app.md` — MIXED. The app's machinery (the recording, `cargo xtask story`,
  the tape, the spine reader, the two tiers) STAYS. The account of the loop's own eight steps
  (section 4's spine, and section 3's one-line-per-step list) moves to the weave; section 4 keeps a
  short pointer.

## What stays

`2026-12-21-what-to-build-first.md`, `2026-12-21-how-a-wave-runs.md`,
`2026-12-21-the-run-needs-a-place.md`, `2026-12-17-local-model.md`, and the rest of the app's notes.

## Acceptance

### `grep -rli 'design.loop' design/notes/`

```
design/notes/2026-12-14-weaves.md
design/notes/2026-12-15-mvp.md
design/notes/2026-12-17-local-model.md
design/notes/2026-12-21-driving-the-app.md
design/notes/2026-12-21-how-a-wave-runs.md
design/notes/2026-12-21-the-run-needs-a-place.md
design/notes/2026-12-21-what-to-build-first.md
design/notes/README.md
```

No note left whose subject is the loop's own story. Every file above is an app note that only
mentions `design-loop` in passing (the mvp path, the local model, the app's run and place, the
owner's plan, the wave method, the README), or is the mixed `2026-12-21-driving-the-app.md`, whose
subject is the app and which now points to the weave for the loop's own steps.

### Old paths: references updated

`grep -rn '<old file name>' --include='*.md' --include='*.ts' .` returns only intended mentions —
the moved files themselves, references now pointing at `weaves/design-loop/notes/`, and the
weave's own prose citing its siblings by bare name. No reference still points at `design/notes/`
for any moved note.

### `python D:/hopecurrent/spec/tools/sanitize.py --root . --tree --history origin/main..HEAD`

```
sanitize: clean
```

### `cargo xtask lint` (run by the commit hook)

```
lint: clean in what ran; 1 check skipped: app/node_modules; `cargo xtask setup` installs them
```

(Vale's prose pass errored out with `E100 [--config] Runtime error` on every prose file —
pre-existing ones included — so prose was not actually checked; this is an environment fault, not
this change.)
