# Design notes

Dated notes that are not decisions. A note proposes, compares, or reconciles. It is not normative;
`specs/` is. When the owner accepts a decision, it becomes an ADR in `decisions/`. When it becomes
required behaviour, it becomes a spec.

A note names the documents it must resolve with, ends with the questions still open, and says what
it does not settle.

## Notes

- `2026-11-27-workspaces-practices-and-governed-work.md` — workspaces, practices, routines,
  portable and networked data, policy scope, and the dispatcher split. Resolves with
  `2026-11-27-collaboration-challenges.md` and ADR 0008.
- `2026-11-27-collaboration-challenges.md` — the ten challenges of sharing a workspace: store,
  hub, core, resources, cast, policy and ledger, screens, deployment, billing, and data.
- `2026-12-14-angles.md` — eight questions to put to a statement, each drawing out one kind of
  meaning, and what each meaning is held against. Resolves with `2026-11-30-exchange.md`.
- `2026-12-15-mvp.md` — the first working design loop: the path, what is missing, and what is
  paused and where. Resolves when the path has run once on a real model.
- `2026-12-14-weaves.md` — the weaves feature: how its items are checked (read first), its words,
  its items T1 to T33, and the lanes they run in. Resolves with `2026-11-30-exchange.md`,
  `2026-12-14-angles.md`, and `AGENTS.md`.
- The design loop's own notes are with the weave, not here (ADR 0033):
  `weaves/design-loop/notes/2026-12-21-builtin-design-loop.md` (the weave held in the program, what
  it vendors, and where its copy lives), `weaves/design-loop/notes/2026-12-18-design-loop-in-thread-flow.md`
  (the runbook that registers it), and `weaves/design-loop/notes/2026-12-18-first-loop-tasks.md`
  (the waves that built the first loop).
- `2026-12-21-driving-the-app.md`: how an agent gets the app to do something, sees what happened,
  and checks the behaviour is as expected — the app's own recording of the model boundary, a
  fixture, a story reader, and two tiers of green light (the design-loop spine it names is the
  loop's own, kept at `weaves/design-loop/notes/2026-12-21-the-loops-own-steps.md`). Resolves with
  `specs/04-server.md` (`LOG-*`, §2.6, §4), `specs/05-inference.md`,
  `weaves/design-loop/notes/2026-12-18-first-loop-tasks.md` and `2026-12-15-mvp.md`.
- `2026-12-21-what-to-build-first.md`: what Thread Flow is for (the ledger, the gates, a swappable
  doer), why making it build itself was the hardest possible first target, the brain-and-hand split
  the local models' measurements point to, and the first target: one web page with its gate.
  Resolves with `2026-12-15-mvp.md`, `2026-12-21-driving-the-app.md`,
  `design/decisions/0031-a-card-is-a-task.md` and `2026-12-17-local-model.md`.
- `2026-12-23-the-overall-design.md`, the new design as of 2026-12-23: seven layers, candidate and
  canon, three-part storage, the translation layer, and the decisions the design needs. Resolves
  with ADRs 0034 through 0040, and with the owner's two desktop files `tfdesign.txt` and
  `tfdesign2.txt`.
- `2026-12-21-checks-that-cannot-fail.md`, every way this tree reports success without having run
  a skipped tool that still passes, `--no-tests=pass`, `--fast` skipping coverage and mutation,
  `#[ignore]` tests the record cannot see, and a command that fails to launch read as success —
  each with the command and its real output. Resolves with `AGENTS.md`, `TESTING.md`,
  `.config/nextest.toml`, `.github/workflows/check.yml`, and `crates/xtask/src/{check,lint,record,run}.rs`.
- `2026-12-23-the-overall-design.md`: the two design statements the owner saved on the desktop
  (`tfdesign.txt`, `tfdesign2.txt`) stated as one design, in this repository's own words. It names
  the shape, the parts, the life of a piece of work, the words (candidate and canon arrive), what the
  owner settled on the same date (a weave's git repository lives in the app's own space, and never in
  the repository that builds the app; the app's record is polyglot; the run history store waits), and
  the decisions that follow. Resolves with `design/architecture.md`, `design/data.md`,
  `design/glossary.md`, and decisions 0031, 0032, 0034, 0036, 0037, and 0038.
