# 0032. Knowledge is a portion behind the `Knowledge` seam, and the app holds no index of its own

- Status: Accepted
- Date: 2026-12-21
- Affects: the service (the knowledge index and the `look-up` tool), the knowledge seam, the spec
  of knowledge
- Specs: `specs/10-knowledge.md` (`KB-*`), `specs/03-service.md` (`RUN-look-up`,
  `RUN-told-look-up`, `RUN-not-known`), `design/seams/knowledge.md`

## Context

The owner, on 2026-12-21:

> I don't want "folder" a hard-coded concept in Thread Flow, exactly. I think it makes sense in the
> knowledge portion, but not the app. Might be good to start making a split there. Knowledge is what
> goes in a database — Honcho, RAG, whatever. Thread Flow assumes knowledge is structured a certain
> way so it can search, add to it, use it in prompts, whatever. Ideally we just follow the lead on
> some already proven tools, ok? ClickHouse Loom is a coding specific example, maybe even good for
> websites. Anyway, that's knowledge. Thread Flow is different — it's kinda useless without
> knowledge, but still functions.

What the tree already holds. The seam is drawn at `crates/ports/src/knowledge.rs`:
`Knowledge { index, state, search }`, called there "the whole reading surface". A knowledge base is
named and covers folder resources at a revision; a `Hit` is a pointer — folder, path, revision,
lines — with a score, and never a file's content; `IndexKind` already names `lexical` and
`embedding`; a base stands fresh, stale, rebuilding or failed. One implementation exists: the
lexical index over the program's own words (`KB-builtin`, decision 0029), kept under the data
folder.

What the word *folder* carries in the tree. Two things: the app's work target (`FOLD-*`, `GATE-run`,
`MERGE-*`) and knowledge's indexed corpus (`KnowledgeFolder`, `CoveredFolder`, `FolderRev`,
`Hit.folder`). The owner's split separates them, and keeps the corpus sense.

## Decision

1. **Knowledge is a portion, not a feature of the app.** The app holds no store of its own: no
   index, no embedding, no schema. The seam `Knowledge` is the whole of what the app may ask, and
   `specs/10-knowledge.md` is its contract.
2. **The app works with the seam unwired.** Nothing but the characters' knowledge depends on it.
   With no base, `look-up` answers that it found nothing, or that the index is not ready, and every
   character simply knows less. The commitments, the states, the moves, the records, the gate and
   the merge do not consult it, and must not be made to.
3. **Implementations are pluggable, and their shape follows the leading tools rather than our own
   invention.** The built-in lexical index stays, as `KB-builtin` requires. Behind the same trait, a
   proven retrieval service may answer instead: ClickHouse Loom (Apache-2.0, self-hosted, MCP and
   HTTP — documents with citations, a code index of repositories, shared memory, hybrid search
   scoped to namespaces, every run logged) or Honcho (reasoning-first memory over sessions and
   peers, served as a representation to drop into a prompt). The seam's own shapes are already the
   shapes those services answer in — a named base is a namespace, a hit is a passage with its source
   and revision, a kind is lexical or embedding — so an implementation over one of them is a new
   implementation, not a new contract.
4. **The seam is read-only, and a write side would be a new decision.** `index`, `state` and
   `search` are the whole reading surface; the folders are the authority, so adding knowledge means
   adding a folder and indexing it. Both services named above can also *write* (Loom's shared
   memory, Honcho's sessions and messages). If the app is to add to a store that is not a folder,
   that is a change to the seam and to `specs/10-knowledge.md`, decided on its own — never extended
   silently.

## Consequences

- A second implementation is the next step: one `Knowledge` that speaks to a retrieval service over
  HTTP or MCP, and the setting that names which implementation runs. Nothing in the service has to
  change to accommodate it, because the seam's width was chosen for it.
- A knowledge base's coverage stays folder-shaped (`FolderRev`, `Hit.folder`), and that is the
  owner's sense of the word: a corpus is a folder. It is knowledge's word first.
- The prompt discipline holds: retrieved passages go late in a request and never move a stable start
  (`RUN-told-order`, decision 0030).
- `KB-builtin` still requires the program to ship its own-words base, so the built-in index remains
  the default implementation and the fallback.
- The app's own work target — `FOLD-kind`, `FOLD-place`, `GATE-run`, `MERGE-*` — is untouched here
  and remains a separate question the owner has not settled. This decision does not rename it, and
  nothing in it depends on that question being answered.

## Alternatives considered

- **Keep the index built in and grow it.** Rejected: it is the thing the owner asked to stop
  hard-coding, and retrieval is a field with proven tools that are better maintained than ours
  would be.
- **Invent a write side now, so a store can be added to.** Rejected as premature: a folder is
  already how knowledge is added, and a write surface invented before a tool needs it would fix a
  shape we cannot yet check.
- **Take the app's work target out of the app in the same change.** Rejected as unrelated: it is
  about 3,000 references, a fourteen-id spec family, a port and its screens. It deserves its own
  decision rather than riding on this one.
