# The knowledge seam

**Question.** How does a resource the person registered become a reading surface over what is in
its folders, without the surface ever becoming a second truth?

**Answer.** A knowledge base names one or more folder resources and an index kind. The seam builds
a derived index over those folders under the data folder and answers three calls: `index`, `state`,
and `search`. Every answer is a pointer with a folder, a path, a revision, and a line range on it.
The folders are authoritative; the index is a rebuildable view of them. The port is
`thread_flow_ports::Knowledge`; the fake is in `thread_flow_testkit::knowledge`.

**No adapter is built.** The sections below are the design for the first one, which the server
would hold. Nothing in Thread Flow builds or searches an index today.

The requirements are `KB-kind`, `KB-body`, `KB-validate`, `KB-cover`, `KB-store`, `KB-derived`,
`KB-location`, `KB-rebuild`, `KB-state`, `KB-stale`, `KB-ignore`, `KB-deny`, `KB-index-kind`,
`KB-calls`, `KB-hit`, `KB-authority`, and `KB-resolve` in
[`specs/10-knowledge.md`](../../specs/10-knowledge.md).

## The two sides

| side | what it knows |
|---|---|
| `service` | the knowledge base is a resource; its body says its folders, index kind, ignore and denial lists, and chunk bounds; it depends on `ports`, never on a device |
| `ports` | the three calls and their answers: `IndexRun`, `IndexState`, and `Hit` |
| `server` | the lexical adapter, not built: walks the folders, sniffs binaries, writes one file per folder under the data folder, and searches the word index |
| `testkit` | the fake, with one trouble class for each refusal |

## The index is not the authority

The hit type has no content field. `search` can only answer a pointer, and `index` and `state`
answer metadata. There is no call that returns a file's body from the index. A reader that wants
the body reads the folder at the hit's revision: `git show <rev>:<path>` for a folder with a place,
or the file itself while a document set is still at the indexed digest.

That is the whole reason for the revision. A hit without one could not be checked, and an index
that could be cited as the fact itself would go stale as a second truth.

## Staleness is computed

For each covered folder the adapter compares the revision in the index with the folder's head now.
A folder with a place contract gives its exact git head. A document set gives the digest of its
allowed file set, so a changed file changes the revision. A changed index kind, ignore list, denial
list, folder list, or chunk bound also makes the base stale. A base that was never indexed is `stale`
with no revision. A stale base still answers; each hit names the revision its index stands on.

The state also carries `rebuilding` while a run is under way and `failed` when the last run failed.
A failed run leaves the previous index whole, so its search still answers.

## Where the index lives

The index is under `DATA/knowledge/<id>/`, never in a covered folder. The path is a function of the
base's id and a safe file name, so no body can send the writer outside the data folder. Each
folder's index file is written beside its target and renamed over it; the current revision set is
written the same way after every folder is whole. A failed run writes a failed status and leaves
`current.json`, the index the search reads, as it was.

Deleting `DATA/knowledge` loses no work. A rebuild scans the folders again and gives the same hits
at the same revisions.

## The three calls

| call | answers |
|---|---|
| `index(knowledge)` | `IndexRun`: the kind, the state, and the revision each covered folder now stands at |
| `state(knowledge)` | `IndexState`: `fresh`, `stale`, `rebuilding`, or `failed`, with each folder's revision |
| `search(knowledge, query, most)` | at most `most` hits, best score first; each a pointer |

`index` is idempotent at a revision: a run at a revision the base already holds changes no answer.

## Lexical first

The lexical index tokenizes each allowed line and stores the words with the line number. It calls
no model, spends nothing, and is deterministic. The same three calls can later be answered by an
embedding index; the check then is that the same hit shape comes back, not that the scores agree.
An embedding request is a model request, so it would name a call in `CORE-calls` and record usage
like any other request. It is not part of this seam yet.

## What is never indexed

A path outside a covered folder, a path the tree already ignores (`.git`, `node_modules`, and what
`.gitignore` covers), a path the base's ignore list names, a path the denial list names, a binary
file by extension or by content sniff, and every place folder under `DATA/places`. The ignore and
denial lists are data on the base. Keys, `.env`, and `*.pem` are always left out, and a base starts
with a denial list that states those names.

## No new table

A knowledge base is a resource, not a new record type. Its body lives in the resources table. The
shape step indexes resources by kind so a kind's records are found without walking every other
kind.
