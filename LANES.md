# Lanes

The work in this repo, a row for each lane (the spec, WORKING.md, `work-item-file-in-repo`). A
commit that changes a lane's row opens, starts, or closes the lane.

First written 2026-12-17 from git: each branch on `origin` that is not merged into `main` is a
lane in progress, described by its last commit; a parked one says so. The lanes with no branch
yet are the ones the repo's notes decide and write down.

| id | what it is | whose | state | waits on | branch | doc |
|---|---|---|---|---|---|---|
| `every-system` | Thread Flow on every system: what differs by system is one part, Windows beside Unix, and the pipeline on macOS, Linux and Windows (pull request #71) | session | in progress | | `work/every-system-joined` | design/notes/2026-12-17-every-system.md |
| `model-key` | A provider's key entered in the app and kept in the keychain (the first design loop's piece 1); parked: the code type-checks, and the tests, the settings baselines and the specs are not done | session | in progress | | `feat/the-model-key` | design/notes/2026-12-15-mvp.md |
| `call-cost` | What each model call cost, kept in a table of its own in the store; parked: the code type-checks, and the tests and the specs are not done | session | in progress | | `feat/what-a-call-cost` | design/notes/2026-12-15-mvp.md |
| `card-maker-finishes` | The card maker made against a real model served by Ollama, in tests ignored by default; unfinished: the corrected tests have not had a full run | session | in progress | | `fix/the-card-maker-finishes` | design/notes/2026-12-17-local-model.md |
| `maildir-saved` | A reply a Maildir account writes to a folder is called saved, not sent, and starts no wait; parked: the workspace does not compile, and no test has run | session | in progress | | `wip/maildir-says-saved-not-sent` | design/notes/2026-12-15-mvp.md |
| `first-design-loop` | The path from one typed sentence to a change the person accepts, run once on a real model: the missing pieces the note lists | session | open | | | design/notes/2026-12-15-mvp.md |
| `local-model` | A character on a model served on the device: a place for the models, the models compared, one chosen; now the first wait, the context, the card maker's last request, and a reply shown as it is written | session | in progress | | `work/local-model-2` | design/notes/2026-12-17-local-model.md |
| `sandbox-windows` | The script sandbox on Windows, where a card's scripts and the gate run; not set up, so the pipeline's Windows leg leaves out the tests that run a script in it; three faults found on Dec 17 are where it starts | session | open | | | design/notes/2026-12-17-every-system.md |
| `stop-by-stdin` | A weave asked to stop by closing its standard input on every system, which takes the signal out of Thread Flow; a change of behaviour on Unix, so its own decision, after the move | session | waiting | `every-system` | | design/notes/2026-12-17-every-system.md |
| `same-error-text` | Whether the text of an error the system gives, which differs by system, is made the same on every system; it changes what a person reads | owner | open | | | design/notes/2026-12-17-every-system.md |
| `weave-tells` | `stol` tells Thread Flow, with no timer; the screen of one weave goes; a weave that dies is noticed | session | open | | | design/notes/2026-12-15-mvp.md |
| `lock-off-network` | The core's lock is not held during a network call | session | open | | | design/notes/2026-12-15-mvp.md |
| `walk-through-door` | The walk-through goes through the model door, applies what it gathered, and is cut down | session | open | | | design/notes/2026-12-15-mvp.md |
| `working-memory` | A character's working memory, and under it the first knowledge index, in SQLite's full-text search behind the `Knowledge` port, kept by persistence, over the product's own words first; retrieved passages go late in a request so the prompt cache holds. In: the index, built at each start over the own words, titles weighing more, filler words left out, and `cargo xtask knowledge` to ask it. Left: the character's look-up tool, the background model call that writes queries, and a person's own folders as a base | session | in progress | | `work/knowledge-index` | design/decisions/0029-the-first-knowledge-index-is-sql-full-text-search.md |
| `secrets-scrubbed` | Real secrets are removed from any input before it is kept in memory or on disk | session | open | | | design/notes/2026-12-15-mvp.md |
