# The specification of Thread Flow's knowledge bases

**Reader.** Anyone who builds or changes a knowledge base, its index, or the call that searches it.
After reading, they can register a base over one or more folders, build its index, read its state,
and answer a query with pointers that can be checked against the folders.

MUST, MUST NOT, and SHOULD in capitals have the meaning that RFC 2119 and RFC 8174 give them, and
stand only in requirements. Requirements start with their ids, and sit in sections 2 and 4. The
Summary and sections 1 and 3 are informative: they explain, and require nothing. Every paragraph
marked *Informative* is informative too, and so is every example.

## Summary

**The server builds one index, and a character and a developer's command search it.** The service keeps a
knowledge base as a resource (section 2.1), and no screen offers one yet. The program ships one base
of its own, over its own words (section 2.4). At each start the server opens the SQLite index under
the data folder and, in the background, indexes that base: passages cut at headings and at a
glossary's rows, each passage's title weighing more than its text. A question's filler words stay out
of the search, and a passage whose title is exactly the question's words, as a glossary's row for a
term, comes first. Sections 2.2 and 2.3 say what the index owes. `cargo xtask knowledge` asks it one
question and prints the hits. A character asks it with the tool `look-up` (`RUN-look-up` in
[`specs/03-service.md`](03-service.md)); no screen searches it yet.

A knowledge base is an indexed, rebuildable view over one or more folders: a codebase, a reference
document set, or both together. The folders are the authority. The index is not a second truth and
never becomes one. Every answer is a pointer with a revision and a line range on it, so a claim
built on an answer can always be checked against the source.

The index lives under the data folder, never inside a covered folder. Deleting it loses no work:
a rebuild from the folders gives the same hits at the same revisions. A base that has gone stale
still answers, and each hit says which revision it came from.

The first index is lexical: a deterministic word index with the lines each word is on. It calls no
model and spends nothing. An embedding index may answer the same three calls later; it must give
the same hit shape, not the same scores.

## 1. Words

Every word that [`specs/01-domain.md`](01-domain.md), [`specs/03-service.md`](03-service.md), and
[`specs/06-resources.md`](06-resources.md) define keeps its meaning here. This spec's own words
follow.

| word | meaning here |
|---|---|
| knowledge base | a resource of the kind `knowledge`: an indexed view over one or more folders |
| covered folder | a folder resource a knowledge base names |
| index | the derived, rebuildable data that answers a search; never the authority |
| revision | a git commit for a folder with a place, or the digest of a document set's file set |
| hit | one answer of a search: a folder, a path, a revision, a line range, and a score |
| pointer | a hit's folder, path, revision, and line range, enough to check it against the source |
| line range | a first and last line, both numbered from 1 and both included |
| chunk | the most lines and bytes one hit's line range may hold |
| ignore list | patterns of paths a base leaves out although the tree walks them |
| denial list | data naming paths a base may never index |
| lexical index | a deterministic word index over the covered folders' text |
| embedding index | an index over model embeddings; it answers the same hit shape |
| state | where a base stands: `fresh`, `stale`, `rebuilding`, or `failed` |
| data folder | the folder the server keeps its records and derived data in |

## 2. Requirements

### 2.1 The knowledge base

**`KB-kind`.** `knowledge` MUST be a resource kind. It MUST be the word persistence keeps for it. A
knowledge base MUST keep its id, its name, its source, the folders it covers, its index kind, its
ignore list, its denial list, and its chunk bounds as its body.

**`KB-body`.** A knowledge base's body MUST hold:

- its id and the name a person reads
- one or more covered folders, each by resource id, and the revision its index stands on
- the index kind, `lexical` or `embedding`
- the ignore list and the denial list
- the chunk bounds: the most lines and the most bytes one chunk may hold
- its source

The body's folder list MUST NOT be empty, MUST NOT name one folder twice, and MUST NOT hold more
than 64 folders.

**`KB-validate`.** The service MUST refuse a knowledge base whose id or name is not a resource id or
name, whose folder list is empty or names a folder twice, whose folder entry is not a folder id,
whose ignore or denial pattern is empty, over 1,000 bytes, holds a control character, or is not a
glob, whose ignore or denial list holds more than 256 patterns, or whose chunk bounds are zero or
above the implementation's largest. A refused base MUST change nothing.

**`KB-cover`.** A knowledge base MUST cover only a folder resource that exists. The service MUST
refuse to register or change a base that names a folder it does not hold. The service MUST refuse to
remove a folder while a knowledge base covers it. Changing a base MUST NOT change a folder.

**`KB-store`.** Persistence MUST keep a knowledge base as a resource row of the kind `knowledge`.
The newest step in persistence's shape MUST keep resources listable by kind without walking every resource
of every kind, and MUST NOT rewrite a released step.

### 2.2 The index

**`KB-derived`.** An index MUST be derived from the covered folders. Removing it MUST lose no work.
A rebuild from the folders MUST answer the same hits at the same revisions. The index MUST NOT be
the authority for a file's content or for what a folder holds.

**`KB-location`.** The index writer MUST write only under the data folder, in the knowledge
folder inside it. It MUST NOT write inside a covered folder. The index path MUST be a function of
the base's id alone, and MUST NOT escape the data folder for an id that is not a plain name.

**`KB-rebuild`.** `index(knowledge)` MUST rebuild or refresh the index per covered folder. A run
at a revision the base already holds MUST change no answer; it is idempotent at a revision. The
write MUST be atomic per folder. A run that fails MUST leave the previous index usable, or leave
no index at all, and MUST NOT leave a half-written answer. The state after a failed run MUST be
`failed`.

**`KB-state`.** `state(knowledge)` MUST answer `fresh`, `stale`, `rebuilding`, or `failed`, with
the revision each covered folder was last indexed at. Staleness MUST be computed, not guessed: for
each covered folder the service MUST compare the indexed revision with the folder's current head. A
folder with a place contract MUST give its exact git head. A document set MUST give the digest of
its file set. A base that was never indexed MUST answer `stale` with no revision.

**`KB-stale`.** A stale base MUST still answer a search. Every hit from it MUST name the revision
its index stands on, and the state MUST say it is stale. A failed run MUST NOT make a previous
index unreadable while it remains whole.

**`KB-ignore`.** The index MUST leave out a path outside a covered folder, a path the folder or
the tree already ignores (`.git`, `node_modules`, and what `.gitignore` covers), a path the base's
ignore list names, a path the denial list names, a binary file, and every place folder under the
data folder's `places`.

**`KB-deny`.** The denial list MUST be data on the base. A denied path MUST be absent from every
hit, whatever the query. The index MUST always leave out keys, `.env`, and `*.pem`, whatever the
list holds, and a base SHOULD start with a denial list that states those names.

**`KB-index-kind`.** A lexical index MUST be deterministic, MUST use no model call, and MUST spend
nothing. An embedding index, when one exists, MUST answer the same three calls and the same hit
shape. A model request for an embedding index MUST name a call in the service's call table and record
its usage like any other model request.

### 2.3 The reading surface

**`KB-calls`.** The knowledge seam MUST answer exactly three calls:

| call | answers |
|---|---|
| `index(knowledge) -> IndexRun` | rebuild or refresh, per folder; idempotent at a revision |
| `state(knowledge) -> IndexState` | the condition, with the revision each folder was indexed at |
| `search(knowledge, query, most) -> Vec<Hit>` | at most `most` pointers, best first (`KB-term-first`) |

There MUST NOT be a call that answers a file's content without a folder and a revision.

**`KB-term-first`.** A lexical index's search MUST answer every passage whose whole title is the
query's searched words, in order and with ASCII case folded, before every other passage, and MUST
order each of those two groups by score, best first. "what is a card" MUST find the glossary's row
for `card` before a row titled `New card`, even when the word "card" is in most passages.

**`KB-hit`.** A hit MUST hold its folder, its path relative to that folder, its revision, its line
range, and its score, and nothing else. It MUST NOT hold a snippet, a body, or any other content
from the file.

**`KB-resolve`.** Every hit MUST name a real file in its folder at its revision, and its line range
MUST be inside that file. For a folder with a place contract the revision MUST be a git commit
that holds the path. A reader MUST be able to check a hit from its pointer alone.

**`KB-authority`.** Nothing MUST read the index as the authority for a file's content. A retrieval
answer MUST be a pointer. When a reader needs the content, it MUST read the folder at the hit's
revision, not the index.

### 2.4 The program's own words

**`KB-own-words`.** The program MUST carry inside itself the documents that teach how Thread Flow
works: its readme, its guide to the screens, its glossary, and the weavecode reference. Internal
design notes, decisions, policies, and specs MUST NOT be among them. The program MUST write them as
files into a folder under the data folder that its caller names, so a knowledge base can cover them
with no repository beside the program. Laying them out:

- MUST leave a file whose content already matches untouched
- MUST rewrite a file whose content differs
- MUST remove a file there that the program no longer ships
- MUST answer the folder's path

**`KB-builtin`.** The program MUST ship one knowledge base over its own words, with the id
`own-words`, whose source is `builtin`, and which covers one document set, also with the id
`own-words`: the folder `own-words` in the data folder, where the start lays the documents out.
The registry MUST hold that base and the document set's folder beside the person's resources,
and MUST NOT write either to the store. A person's base MUST NOT take a built-in base's id or name.
A built-in base MUST cover exactly one document set, in a folder that exists.

*Informative.* A folder resource is a repository with a branch, places, and a gate, and the
service picks one as a card's working folder. The own words are none of those, so the document set
is not a folder resource, and `KB-cover` holds for it through the registry instead of the store.

**`KB-start`.** At each start, the server MUST lay out the program's own words (`KB-own-words`),
ship the base `KB-builtin` names, and open the index at `knowledge/index.sqlite` in the data
folder, outside every covered folder. An index that does not open MUST stop the start, with its
reason. The server MUST hand the index a coverage read from the registry: a built-in base covers
its document set's folder, at a revision the server derives from the shipped documents' names and
bytes, so one build gives one revision and a second start rebuilds no passage. A base over the
person's folders covers no folder yet. Once the start ends, the server MUST ask the index to index
the built-in base on a task of its own; the start MUST NOT wait for that run. A run that ends MUST
log `knowledge.indexed` at info with the base's id and the counts of its folders, of the folders
it rebuilt, and of its passages. A run that fails MUST log `knowledge.index.failed` at warn with
its reason in `why`. Neither MUST stop the program.

## 3. What is not protected

This spec makes no security claim, so it names no attacker.

- **A denial list.** It keeps named paths out of the index; it does not remove those paths from the
  device or keep another program from reading them.
- **A model.** A lexical index sends no file to a model. An embedding index would send the text it
  embeds, under that character's provider and permissions.
- **A changed folder.** A hit is exact at its revision. A reader that opens the working tree after
  the folder moved must use the revision, not the working tree, to see the indexed text.
- **Two writers at once.** Persistence's own specification already states this gap. The index write
  is atomic per folder, not across two runs of two processes.

## 4. Tests

Each test's name or its doc comment holds the id it covers.

Until the index answers, `KB-tests` holds for sections 2.1 and 2.4 and for the fake alone, and
`KB-property` and `KB-rebuild-test` wait for the index.

**`KB-tests`.** The knowledge tests MUST cover `KB-kind`, `KB-body`, `KB-validate`, `KB-cover`,
`KB-derived`, `KB-location`, `KB-rebuild`, `KB-state`, `KB-stale`, `KB-ignore`, `KB-deny`,
`KB-calls`, `KB-term-first`, `KB-hit`, `KB-resolve`, `KB-own-words`, `KB-builtin`, and `KB-start`. One contract suite MUST run over the
lexical index and its fake.

**`KB-property`.** A property test MUST generate a folder and a query, index it, and show that
every hit resolves at its revision and that its lines match the file at that revision.

**`KB-rebuild-test`.** A test MUST delete an index, rebuild it, and compare the hits at their
revisions. A test MUST show that a denied file never appears, and that a stale base answers with
its revision.

**`KB-tests-mutation`.** The repo's full run, `cargo xtask check`, MUST pass, including the
mutation check.
