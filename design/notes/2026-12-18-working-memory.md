# A character's working memory

Written 2026-12-18, for the owner to mark up. Nothing here exists yet but the index and, in work,
the look-up tool. The note resolves when the owner has kept or struck each numbered part, and a
decision records the three choices under "What the owner decides".

## The owner's words

- "characters should have access to more than this, via RAG"
- "guessing what we do is have a model read a prompt and generate rag queries, run them, inject?"
- "the extra model call is background work. after a user types, but not necessarily before the answer comes back"
- "that is a 'big old function', it's the characters working memory. and it interacts with prompt caching a great deal"
- "long term project really"

Decision 0029 settles the first layer. It chooses an FTS5 index, pointers and not snippets, two
ways in, and retrieved text late in a request. It leaves open what memory keeps, for how long,
whose memory it becomes, and its budget. This note proposes answers.

Thread Flow serves ordinary people, and its characters are the experts. A character often runs on a
small local model that reads 16k tokens. It may run on a hosted model that caches a prompt's
beginning and bills by the token. Every part below has to work for both.

## What the code does today (main at `0a11758`)

**A run's first request.** `start_with` (`crates/service/src/core.rs:3816`) builds two texts:

- *The instructions.* `tell_run` (`core.rs:1026`) puts the told lines first (`context.rs:171`,
  `RUN-told-order`): the run's part and where its model runs, what Thread Flow is, `RUN-not-known`,
  `RUN-limits` when it has tools, today's date, then what is off on this device. A blank line
  follows, then `RULES` and the character's own prompt (`system_with`, `context.rs:214`).
- *The first message* (`prompt`, `context.rs:234`): the task, its brief and needs, an earlier
  result sent back, the larger cards over it, the results of the cards it waits on, and each
  earlier question and answer on the card (`said_before`, `context.rs:221`). Then the card's
  first-task text, "Go on with the work." after an answer, and the person's own words last.

**Each later request.** The host's loop (`crates/server/src/inner/ours.rs:123`) keeps the run's
messages in memory. A new run starts from the card's whole session on disk
(`sessions/card-N.jsonl`, `crates/service/src/sessions.rs:27`), so a card's earlier runs stay in
front. Before every request the loop asks the core for the context (`ours.rs:154`). The core
answers through `context::fitted` (`core.rs:507`, `core.rs:5175`). The loop then puts the
instructions first, unchanged, and the context after them (`ours.rs:163`). Tool results join the
end. The loop streams the answer through the model door (`ours.rs:179`, `model_door.rs:364`) and keeps nothing else
between requests.

**How the context fills** (`RUN-context`). The room is what Ollama reports from `/api/ps`, less the
instructions and the tool list (`ours.rs:141-153`). `budget` (`context.rs:608`) takes 4,000 tokens
off that for the answer, or allows 100,000 tokens when the host states nothing. `before_request`
(`context.rs:648`) first caps each tool result at 400 lines. It then replaces old tool results,
oldest first, with "[left out to save room]", and never touches the last four messages.

Two facts for caching follow. The request only grows at its end, so its beginning stays the same
from one request to the next. But once the cut starts, each request rewrites one more old message,
and a prefix cache holds only up to that message. Today's date also sits in the instructions, so a
run that crosses midnight loses its whole cache.

**Provider profiles** (`crates/inference/src/profile.rs:48`). A profile knows its address, its
quirks (streaming, temperature, JSON schema, preferences), how long Ollama keeps a model loaded,
and where the host states the model's context (`ContextFrom::OllamaLoaded`, `profile.rs:23`).
Local or hosted lives on the registry's provider (`crates/service/src/resources.rs:120`).
**Nothing about prompt caching exists in a profile.** No profile says whether its host caches, and
no request carries a cache marker. The program only reads what a host reports: `cached_input`
from the usage (`crates/inference/src/wire/chat.rs:415`), kept per request (`ours.rs:255`) and
priced from the catalog (`crates/inference/src/catalog.rs:22`).

**The index** (`specs/10-knowledge.md`). One SQLite FTS5 file indexes Thread Flow's own words.
`knowledge_passages.rs` cuts a file into passages of about 500 bytes at headings and glossary
rows (`PASSAGE_BYTES`, line 22). `knowledge_query.rs` turns any text into quoted words joined by
`OR`, with filler words dropped. A search ranks by `bm25`, with a title worth five times its text
(`knowledge_index.rs:58`, `knowledge_index.rs:208`). A hit holds a pointer and a score, never text
(`KB-hit`). `cargo xtask knowledge` reads the lines a hit names (`try_knowledge.rs:101`).

**The look-up tool** is in work on `work/a-character-looks-things-up` (commit `9e71772`), not on
main. It answers up to three passages of Thread Flow's own words in 1,500 bytes, with a line on
where each comes from (`RUN-look-up`).

**What memory could draw on today.** A card's session holds every message of its runs.
Earlier questions and answers sit among them. The first message carries the results of the cards it waits on.
A tape (`crates/server/src/tapes.rs`) holds every event, for replay and tests, and opens to the
person's account alone.

**Two surprises.** A small job always goes to `openrouter` and `deepseek/deepseek-v4-flash`
(`crates/server/src/model_door.rs:30-33`, used at line 149), whatever provider the character has.
The door limits small jobs to eight at once (`JOBS_AT_ONCE`) and does not limit turns, so a local
host decides alone how two requests share its one graphics card.

## The design, part by part

### 1. Retrieved text goes at the end, as an entry the session keeps

The stable beginning (instructions, tool list, first message, and every message since) must stay
the same byte for byte from one request of a run to the next. Retrieved text goes only
at the end: after the last message, as one new message from the program, written into the
session. The core appends it when it answers the loop's request for context (`core.rs:5175`). It
never inserts text before a message the model has already read.

"Late" here means the next request after the passages arrive. Once in the session, a passage
becomes part of the prefix, so a hosted cache holds it from then on. An append-only session also
helps a local host. llama.cpp and Ollama reuse the computed prefix of the last request, so
appending costs only the new tokens. This note has not measured that reuse in Thread Flow.

A model with no cache pays every token on every request, and a 16k model pays in room.
Retrieved text counts against part 5's budget. The cut treats the program's message as a tool
result and leaves it out before old tool results, since a later search finds the passage again.

### 2. Two ways to find a passage: pull and push

- **Pull.** The character calls look-up when it knows what it lacks. The search costs nothing,
  and its result is an ordinary tool result. A large model does this well. A small one often
  does not call the tool, or calls it with poor words.
- **Push.** The program searches by itself with the person's words, the card's title, and its
  brief, with no model call. It suits the turn's first request, and a small model most.

Push must never:

- run on every request: once per thing the person says, at most;
- add a passage already in the context, by pointer;
- take more than part 5 allows, or add anything when the context is already half full;
- add a hit that shares fewer than two content words with the query (one shared word on a
  16k model is noise);
- name a path on the device, or read a denied path (`KB-deny`, `C-ai-unlinkable`).

### 3. The background call that writes queries

- **Start.** The person speaks: a new card's words, an answer to a question, a say on a card. A
  run's own requests never start it.
- **Input.** The person's words, the card's title and brief, and the names of the knowledge
  bases. Not the session: small input keeps the call cheap and fast.
- **Output.** At most three queries, as JSON in a schema. The program runs each through the index,
  reads the passages at their revisions, and drops those part 2 forbids.
- **Where findings wait.** In the card's working memory (part 4), marked as not yet shown.
- **Pick-up.** The core's next answer for context appends whatever has arrived (part 1). Nothing
  waits for the call. A finding that comes after the run ends waits for the card's next run.
- **Slow or failed.** After the run's turn time it ends with nothing added. The card's memory
  shows that the search did not finish. It never fails the run.
- **Cost on a local host.** One graphics card serves both calls, and nothing in the program orders
  them. If the background call starts first, the person's answer waits for it: about 2 seconds
  warm on `gpt-oss:20b` for a small request (measured Dec 17), more under load. A second, smaller
  model would also need memory a 16 GB card may lack. Item B1 measures the risk. Until then, on a
  local host, the call waits for the run's current request to end.
- **Cost on a hosted host.** A few hundred tokens in and out, once per thing the person says. It
  runs alongside the answer and delays nothing.
- **Which model.** The character's own provider, never the door's fixed job model. A person who
  chose a local model sends nothing out. This needs the door to take a job's model from the run.

### 4. Working memory, as data

- **Whose.** A card's. The card's session already holds the card's runs, and a person already
  reads the card. Memory for a character across cards, or for the person, waits; see "What this
  note would not build".
- **What it holds.** One entry for each passage found: the pointer (base, folder, path, revision,
  lines), who found it (look-up, push, or the background call), the query, and whether a request
  has shown it. The text stays out: the program reads it again at the pointer's revision
  (`KB-authority`). Questions and answers already live in the session. A note a character writes
  for itself comes later, as a tool of its own.
- **Where.** In the card's session file, as entries of a new type. No new store; `design/data.md`
  gains its row first.
- **How long.** As long as the card's session. Deleting the card deletes its memory.
- **Bound.** At most 50 entries a card; the oldest goes first.
- **What a person sees.** The card's screen lists what the card's character has found, each with
  its source's name and headings, and offers "Forget these". Forgetting writes an entry that hides
  what came before from every later request. Nothing that shapes a request stays hidden from the
  person.
- **Never kept.** Keys, `.env`, `*.pem`, and denied paths (`KB-deny`). The person's name, the
  device's name, and paths on the device (`C-ai-unlinkable`). The words a model writes while it
  streams (`RUN-partial`).

**A term to change.** The glossary says working memory is "what a run has found in knowledge bases
and holds for its character's next requests". This part makes it a card's, across runs. The note
proposes "what a card's runs have found in knowledge bases, kept as pointers in the card's session, for the
card's next requests". The glossary's "session" already says "a character's state and memory
across runs"; the two need one line between them.

### 5. Budgets, from the room the model really has

Let R be the tokens a request may hold, as `budget` (`context.rs:608`) computes it, and U the
tokens the context already uses.

- Push adds at most R/10 at once, never more than a ceiling C, and nothing when U exceeds R/2.
- All retrieved text in the context, pull and push, stays under R/4. Past that, the cut leaves
  retrieved text out first.
- A look-up result keeps its own cap of 1,500 bytes, or R/10 when that is smaller.

On the desk's 16k `gpt-oss:20b`, R is about 12,000 tokens less the instructions and tools, so push
takes at most about 1,000 tokens: up to eight short passages. On a hosted model with no stated
room, R is 100,000, and R/10 would allow 10,000. There cost decides, not room, so C starts at
2,000 tokens. C and both fractions are the owner's to set.

### 6. Tests

Unit tests, with no model:

- **The prefix test.** Build two requests of one run as the loop sends them, with a push between.
  The first request's bytes, instructions and tool list and messages, are a prefix of the
  second's. A second test shows the cut keeps the prefix up to the one message it rewrites.
- **Determinism.** The same card, clock, and index give the same request bytes, twice.
- **Placement.** Retrieved text appears only after the last message, never earlier.
- **Budgets.** Push stays within R/10, adds nothing past half full, and never repeats a pointer.
  The cut leaves retrieved text out before old tool results.
- **The background call.** A fake door that never answers delays no request. One that fails adds
  nothing and fails no run.
- **Privacy.** A denied file never reaches a request; a passage's source line names no device path.

With a real model, under the rubric: ten fixed questions about Thread Flow, on `qwen3:8b` and
`gpt-oss:20b`, with no retrieval, with pull, and with push. A grader scores each answer against
the guide's text. Retrieval earns its place when it raises the score and cuts confident wrong
answers. On a hosted model, the same run reports `cached_input` against input per request.

### 7. The order to build it in

Each item takes about ten minutes. Items run in parallel once their needs have landed.

| item | what | needs |
|---|---|---|
| A1 | the prefix test against today's code (part 6) | nothing |
| A2 | a test that the cut keeps the prefix up to the rewritten message | nothing |
| A3 | `retrieval_share(R, U)` with its tests (part 5) | D2 |
| A4 | spec ids in `specs/03-service.md`: `RUN-memory-late`, `RUN-push`, `RUN-memory-budget` | D1 |
| A5 | glossary line for working memory and session | D1 |
| B1 | measure on the desk: two requests to Ollama at once, time to first words of each | nothing |
| C1 | a memory entry type in the session, with its reader | A4, look-up on main |
| C2 | the cut leaves the program's messages out first | C1 |
| C3 | push: search with the person's words, apply part 2's rules | A3, C1 |
| C4 | the core appends unshown memory when it answers for context | C1, C3 |
| C5 | dedupe by pointer across look-up and push | C4 |
| Q1 | the door takes a job's model from the run, not a constant | D3 |
| Q2 | the background call's instructions and schema | Q1 |
| Q3 | its findings land in memory; tests for slow and failed | Q2, C4, B1 |
| E1 | the card's screen lists its memory | C1 |
| E2 | "Forget these" | E1 |
| R1 | the rubric's ten questions and grader | nothing |
| R2 | the rubric run with and without push | R1, C4 |

A1, A2, B1, and R1 can start today. C1 waits for the look-up tool to land on main.

## What the owner decides

- **D1, whose memory.** A card's (proposed), a character's across cards, or the person's.
- **D2, the budget.** The fractions R/10 and R/4, and the ceiling C of 2,000 tokens.
- **D3, which model writes queries.** The character's own (proposed; on a local host it shares the
  graphics card), the door's hosted job model (fast, but the person's words leave the device), or
  no background call on a local host.

## What this note would not build

- **Embeddings now.** The owner asked for plain SQL first, and push with good words may close
  most of the gap. The rubric shows whether it does.
- **Memory a person cannot see.** The people this serves distrust AI. Every entry shows on the
  card, and the person can clear it.
- **A second store.** The card's session holds memory. A new database is a new thing to migrate,
  back up, and explain.
- **Memory across cards, or about the person.** It links one piece of work to another, and the
  person to the model's provider (`C-ai-unlinkable`). It waits until card memory proves itself.
- **Retrieved text in the instructions.** It would change the beginning on every turn, and no
  cache would hold (decision 0029).
- **A model that summarizes old messages to save room.** It rewrites the middle of the context,
  which costs the cache, and a small model loses facts doing it. The cut already exists.
- **Cache markers now.** No profile needs them yet. A host that asks for them, such as a model
  behind OpenRouter that caches only on a marker, becomes its own small item once a character
  runs there.
