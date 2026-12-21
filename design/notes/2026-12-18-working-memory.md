# A character's working memory

Written 2026-12-18 as a proposal with three questions, D1 to D3. Reworked the same day once the
owner had answered all three. The answers settle three things:

- memory comes in layers;
- a request carries a running summary in place of the whole conversation;
- every model call stays on this device for now.

Of all this, only the index and the look-up tool exist today. The note resolves when the owner
settles the items under "What the owner still decides". Decision 0030 records what fills a
request: contributors offer pieces, an allocator chooses, and a fixed layout orders them.

## The owner's words

When the owner first asked for the work:

- "characters should have access to more than this, via RAG"
- "guessing what we do is have a model read a prompt and generate rag queries, run them, inject?"
- "the extra model call is background work. after a user types, but not necessarily before the answer comes back"
- "that is a 'big old function', it's the characters working memory. and it interacts with prompt caching a great deal"
- "long term project really"

The answers to D1, D2, and D3, as dictated:

**D1, whose memory.**

"The long-term solution is it's layered / If you are working on a card, the card has its memory / And then I think below that it's the character / And then below that, the entire application, basically the user / And then, of course, below that there is system stuff / But that's all gotta be optimized, so for now just build out the system that makes sense for the code they're writing. Every view the user is in everything on the view really adds to the context of the memory, I think, right?"

**D2, the budget.**

"I'm not planning on having a typical session where we just put the entire conversation into the models memory. I think that the conversation history should be summarized constantly for every single turn, or at least, you know, every two or three and then that's probably the most recent thing in the prompt, but then above that is just a whole suite of information that is important and how we allocate space for that all depends on what tools we have available. Right now we don't really have any except for some general knowledge about the app. And you're asking questions about limits. I just wanna say that for the most part, the models context will not be taken up by the conversation. It'll be a summary and the context will be hopefully supplying useful information, not just turn-by-turn stuff, which can be paraphrased"

**D3, which model writes queries.**

"it could be a different character with a different bio and a different purpose but definitely host everything local for now"

## What the answers settle

Each point here gives the writer's reading of the owner's answers, not the owner's words.

- **D1: memory comes in layers.** In the long term a request draws on four layers, each under
  the one before. First the card's memory, then the character's, then the person's (the whole
  app as one person uses it), and last the system's. Today's code supports the card layer, so
  the work builds that one now. Its shape leaves room for the other three without a rewrite
  (part 1). What the person has in view, the screen and what it shows, adds context too. This
  note names it as a source and leaves it for later.
- **D2: a request never carries the whole conversation.** A running summary of the
  conversation, refreshed every turn or every two or three, sits last in a request with the
  person's newest words. Before it comes gathered information: knowledge, the memory layers, the
  card's facts. The sources that exist decide how they share the room, and today only the app's
  knowledge exists. This overturns two parts of the first draft. Its list of what not to build
  held "a model that summarizes old messages", and its part 1 sent the whole session as the
  request. Parts 2, 3, and 6 replace them.
- **D3: a job character, on this device.** A different character, with its own prompt and
  purpose, may write the search queries. By the same reasoning it may write the summary. Every
  model call runs on this device for now. A job thus takes its model from a character,
  never from a hosted model the code fixes (part 5).

## What the code does today (main at `853b0f7`)

**A run's first request.** `start_with` (`crates/service/src/core.rs:3833`) reads the card's
session and builds two texts:

- *The instructions.* `tell_run` (`core.rs:1043`) puts the told lines first (`told`,
  `context.rs:179`, `RUN-told-order`): the run's part and where its model runs, what Thread Flow
  is, `RUN-not-known`, `RUN-limits` when it has tools, `RUN-told-look-up` when it has look-up,
  today's date, then what this device has turned off. A blank line follows, then `RULES` and the
  character's own prompt (`system_with`, `context.rs:225`).
- *The first message* (`prompt`, `context.rs:245`): the task, its brief and needs, an earlier
  result sent back, the larger cards over it, the results of the cards it waits on, and each
  earlier question and answer on the card (`said_before`, `context.rs:232`). Then the card's
  first-task text, "Go on with the work." after an answer, and the person's own words last.

**Each later request.** The host's loop (`ran`, `crates/server/src/inner/ours.rs:123`) starts
from the card's whole session on disk (`sessions/card-N.jsonl`,
`crates/service/src/sessions.rs:28`), so a card's earlier runs stay in front, and keeps the run's
messages in memory. Before every request it asks the core for the context (`ours.rs:154`). The
core answers through `fitted` (`core.rs:512`, called at `core.rs:5194`). The loop puts the
instructions first, unchanged, and the context after them (`ours.rs:163`). Tool results join the
end. The loop streams the answer through the model door (`ours.rs:179`, `model_door.rs:364`).

**How the context fills** (`RUN-context`). The room is what Ollama reports from `/api/ps`, less
the instructions and the tool list (`ours.rs:141-153`). `budget` (`context.rs:619`) keeps 4,000
tokens of that for the answer, or allows 100,000 tokens when the host states nothing.
`before_request` (`context.rs:659`) first caps each tool result at 400 lines. It then replaces
old tool results, oldest first, with "[left out to save room]", and never touches the last four
messages. The core refuses, in words, a context that still does not fit (`context.rs:635`).

Today, then, the conversation forms the request: every message of every run on the card, cut
only when room runs out. The request grows at its end, so its beginning stays the same from one
request to the next, until the cut starts rewriting old messages. Today's date sits in the
instructions, so a run that crosses midnight loses its whole cache.

**Provider profiles** (`crates/inference/src/profile.rs:48`). A profile knows its address, its
quirks, how long Ollama keeps a model loaded, and where the host states the model's context
(`ContextFrom`, `profile.rs:23`). The registry's provider says whether it runs here or hosted
(`hosted`, `crates/service/src/resources.rs:120`). No profile says anything about prompt caching,
and no request carries a cache marker. The program only reads what a host reports:
`cached_input` in the usage (`crates/inference/src/call.rs:261`), kept per request
(`ours.rs:255`) and priced from the catalog (`crates/inference/src/catalog.rs:24`).

**The index** (`specs/10-knowledge.md`, decision 0029). One SQLite FTS5 file indexes Thread
Flow's own words, in passages of about 500 bytes (`PASSAGE_BYTES`,
`crates/persistence/src/knowledge_passages.rs:26`). A query keeps at most 32 words, drops filler
words, and joins the rest with `OR`; a word also finds its other forms. A search ranks by
`bm25`, with a title worth five times its text and a passage of code ranked below prose
(`knowledge_index.rs:71`, `knowledge_index.rs:208`). A hit holds a pointer and a score, never
text (`KB-hit`).

**The look-up tool now sits on main** (`RUN-look-up`, `crates/service/src/look_up.rs`). Every
built-in character holds it. It answers up to three passages in 1,500 bytes, each after a line
that says where it comes from (`core.rs:5256`). The instructions of a run that holds the tool
tell it to look Thread Flow up before it answers from memory (`RUN-told-look-up`).

**What memory could draw on today.** A card's session holds every message of its runs. The code
also names a character's session file (`sessions::character_file`, `sessions.rs:34`, through
`Character::session`, `characters.rs:122`), but no run reads or writes it yet. A tape
(`crates/server/src/tapes.rs`) holds every event so a test can replay it.

**Two surprises.** A small job always goes to `openrouter` and `deepseek/deepseek-v4-flash`
(`crates/server/src/model_door.rs:30-33`, used at line 149), whatever provider the character
has. No code outside the door's tests makes a job yet, so a change costs little. The door lets
eight small jobs run at once (`JOBS_AT_ONCE`, line 59) and puts no limit on turns. A local host
thus decides alone how two requests share its one graphics card.

## The design, part by part

### 1. Memory in layers, the card's first

| layer | what it holds | when |
|---|---|---|
| card | what the card's runs found in knowledge bases, as pointers; the card's running summary | now |
| character | what one character keeps across cards, in its own session file | later |
| person | what holds across the whole app for one person | later |
| system | Thread Flow's own knowledge, and what this device offers | now, as the app's knowledge |

The system layer today consists of the index of Thread Flow's own words and the told lines. The
card layer comes next. Each memory entry names its layer, and the request takes the layers in a
fixed order (part 2). A later layer then adds a field value and a block, not a new design.

**What is in view**, a source for later. With each thing the person says, the app would send
what the person has in view: the screen's name, and the ids of the cards and weaves it shows,
with the one selected. Ids only, never their text: the core reads each record itself, as it
reads a passage at its pointer. A character then hears the person's words together with what
they were looking at. This needs one intent field in `crates/protocol` and a row in
`design/data.md`, and waits until the card layer works.

### 2. A request as ordered blocks

The core builds a request afresh for each turn from blocks, most stable first:

1. **Instructions and tools.** The told lines, the rules, the character's prompt, the tool list.
2. **The app's knowledge.** Passages from Thread Flow's own words that hold for the whole card.
3. **The character.** The character layer, empty until the work builds it.
4. **The card.** The card's facts (its task, brief, needs, the cards it waits on) and its memory:
   the passages its runs have found, read again at their pointers.
5. **The running summary** of the card's conversation (part 3).
6. **The newest turn.** Any turns the summary does not yet cover, then the person's newest words,
   then every message of the run so far.

A *turn* means one thing the person says and everything the character does until it answers:
one run, often many requests. The session file on disk still keeps every message. The summary
and the blocks derive from it, and the core can build them again from it.

**What this does to prompt caching.** A prefix cache, hosted or local, holds a request up to its
first changed byte. Blocks 1 to 3 change rarely, so they stay cached from turn to turn. From the
first changed block on, the cache holds nothing. The summary changes at every refresh, so it
costs the cache only for what follows it, the newest turn. For that reason it goes last but one.
Block 4 changes when a search finds something new, which costs the summary and the newest turn
as well.

**Inside one turn the blocks hold still.** The core fixes blocks 1 to 5 at the run's first
request, and they stay byte for byte the same until the run ends. During the run the request
grows only at its end, as today, so the cache holds across its requests. A finding that arrives
during a run waits for the next turn.

**Tool results within a run.** A run in the middle of tool calls needs its recent results as they
came. The proposed rule: every message since the person's newest words goes verbatim, under
today's cut (`RUN-context`: 400 lines a result, the oldest results of this run left out first,
the last four messages kept). Tool results of earlier turns never go verbatim; the summary carries
what they established, and the session keeps them. A run that outgrows the room falls back to
the cut. A summary of a run's own earlier steps waits until the rubric shows the need.

**What it costs on a local 16k model.** At each new turn the host computes again everything
after the first changed block: at least the summary and the newest turn, and the card block when
memory changed. Within a run it computes only the new end. On top of that comes the summary call
itself, once per refresh, on the same graphics card. A small request to `gpt-oss:20b` took about
2 seconds warm (measured Dec 17).

**B1, measured 2026-12-18** on the desk's `gpt-oss:20b` at 16k, one graphics card:

- The local host runs requests one at a time, never side by side, at about 170 tokens a second.
- A job already running when the person's request arrives delays their first words by what the
  job has left. A three-query job costs about 0.13 s. A summary (832 tokens in, 160 out) costs
  about 0.8 s at low reasoning effort, and far longer at the default effort (a median near
  10 s), since the length of the reasoning varies widely.
- Once, at the default effort, a summary's reasoning used the whole token limit, and the reply
  came back with no text and no error.
- A job sent after the answer has started delays nothing; it waits its turn.

Three rules follow. Background jobs start after the answer has started, never before. They run at
low reasoning effort. An empty reply counts as a failed job.

### 3. The running summary

- **What it holds.** A short text in plain words: what the person wants on this card, what they
  have decided, what the character has done, what stays open, and the facts the turns
  established (names, numbers, files). It replaces the old messages in a request, not in the
  session.
- **When.** After a turn ends, in the background, while the person reads the answer. Every N
  turns, N from 1 to 3 (the owner sets N). Until a refresh lands, the turns since the last one go
  verbatim in block 6, so a late or skipped refresh loses nothing.
- **Input.** The previous summary, the turns since it, and the card's title and brief.
- **Output.** JSON in a schema: one field for each heading in "What it holds", with a cap in
  tokens for the whole (its share, part 6).
- **Where.** In the card's session file, as an entry of a new type, naming the last message it
  covers. The next request takes the newest summary and every turn after the message it names.
- **Rebuilt.** From the session's messages, by summarizing them again in order. A person who
  forgets the card's memory (part 4) forgets its summary too, and the next turn rebuilds it.
- **Slow or failed.** The previous summary stands and the turns since stay verbatim. A reply
  with no text counts as a failure (B1). It never fails a run.
- **Seen.** The card's screen shows the current summary. Nothing that shapes a request stays
  hidden from the person.
- **The risk.** A small model loses facts when it summarizes. The tests carry fixed
  conversations with facts that must survive, and the rubric compares answers with and without
  the summary (part 7).

### 4. The card's memory, as data

- **What it holds.** One entry for each passage found: the layer (`card` for now), the pointer
  (base, folder, path, revision, lines), what found it (look-up, push, or the background search),
  the query, and the turn that found it. The text stays out: the program reads it again at the
  pointer's revision (`KB-authority`).
- **Where.** In the card's session file, as entries of a new type. No new store;
  `design/data.md` gains the row first.
- **How long.** As long as the card's session. Deleting the card deletes its memory.
- **Bound.** At most 50 entries a card; the oldest goes first.
- **What a person sees.** The card's screen lists what the card's runs found, each with its
  source's name and headings, beside the summary, and offers "Forget these". Forgetting writes an
  entry that hides what came before from every later request.
- **Never kept.** Keys, `.env`, `*.pem`, and denied paths (`KB-deny`). The person's name, the
  device's name, and paths on the device (`C-ai-unlinkable`). The words a model writes while it
  streams (`RUN-partial`).

Passages reach the card's memory three ways:

- **Pull.** The character calls look-up. The result goes into the run as an ordinary tool result,
  and its pointers join the card's memory.
- **Push.** The program searches with the person's words, the card's title and its brief, with
  no model call, once per thing the person says. It drops a hit that shares fewer than two
  content words with the query, and never adds a pointer the memory already holds.
- **The background search.** A job (part 5) writes at most three queries from the person's words
  and the card's title and brief. It starts once the answer to the person's words has started
  (B1). What it finds lands in the card's memory and shows from the next turn.

### 5. Jobs belong to a character, on this device

- **The change.** `Job::new` takes the model to call, and the door's fixed `JOB_PROVIDER` and
  `JOB_MODEL` go. The caller names the model of the character that does the job.
- **The job character.** A built-in character template with its own prompt and purpose: to keep
  a card's memory. Its work covers the running summary and the search queries. A person assigns
  the job the way they assign a role today, and may give it to another character. Its default
  model matches the local one the desk already runs.
- **On this device.** Every job runs on a local provider for now. A person who chose a local
  model sends nothing out.
- **The order of calls.** A job starts only once the answer has started, so it never delays the
  person's first words; the local host runs one request at a time and the job waits its turn
  (B1). It asks for low reasoning effort, and a reply with no text counts as a failed job.

### 6. Shares of the room

Let R be the tokens a request may hold beside its instructions and tools, as `budget` computes
it. Each block that exists takes at most its share of R. A source that does not exist yet takes
nothing, and its share goes to the newest turn.

| block | proposed share of R | today |
|---|---|---|
| the app's knowledge | 1/8 | the only source of passages |
| the character | 1/8 | empty, so its share goes to the newest turn |
| the card | 1/8 | facts, and memory once built |
| the running summary | 1/8 | none yet |
| the newest turn | the rest, at least 1/2 | the whole session, as today |

On the desk's 16k `gpt-oss:20b`, R comes to about 12,000 tokens less the instructions and tools,
so each share holds at most about 1,500 tokens. A block that overflows its share ends at a
passage's end, never mid-passage. The newest turn's floor protects a run in the middle of tool
calls. On a hosted model with no stated room, R reaches 100,000, and cost decides, not room:
each passage block keeps a ceiling of 2,000 tokens until the owner says otherwise.

### 7. Tests

Unit tests, with no model:

- **Order.** A request's blocks come in part 2's order, and an absent block adds nothing.
- **Within a turn.** Two requests of one run share every byte of the first as a prefix.
- **Across turns.** A changed summary changes nothing before it; a changed card block changes
  nothing before the card block.
- **Determinism.** The same session, clock, and index give the same request bytes, twice.
- **The tail.** With a summary covering turn 3 of 5, turns 4 and 5 go verbatim and turns 1 to 3
  do not.
- **Shares.** Each block stays within its share; an absent block's share goes to the newest turn.
- **Jobs.** A fake door that never answers delays no request; one that fails changes no request
  and fails no run. A job names the job character's model, never a constant.
- **Rebuilt.** Removing every summary entry and summarizing again gives a request of the same
  shape.
- **Privacy.** A denied file never reaches a request; a passage's source line names no device
  path.

With a real model, under the rubric: ten fixed questions about Thread Flow, plus three fixed
conversations of ten turns with facts that must survive, on `qwen3:8b` and on `gpt-oss:20b`.
Each runs once with the whole session, as today, and once with the blocks and summary. A grader
scores each answer against the guide's text and the facts. On a hosted model, the same run
reports `cached_input` against input per request.

Measured 2026-12-18, `gpt-oss:20b` with look-up, six runs at each level: `low`, the Ollama
profile's, scored a mean of 5.8 of 10 (4.2 to 7.3) in about 14 s a run; the host's default 6.7
(5.7 to 8.7) in about 28 s; `medium` 6.1 (5.3 to 6.7, three runs). The ranges overlap, so a
character's turn stays at `low`, and one run of the ten questions is too few to choose by.

## The order to build it in

Recut on 2026-12-18 around decision 0030: contributors offer pieces, an allocator chooses, a fixed
layout orders them. Landed or in review are A1 to A4 (the `RUN-blocks` family and the rows in
`design/data.md`), A5 (`DOOR-job`), A6 (`shares()`), B1 (part 2), and R1's ten questions. Each item
below takes about ten minutes. Items in one wave run in parallel and share no file; an item
starts when its needs have landed.

| wave | item | what | files | needs |
|---|---|---|---|---|
| 1 | I1 | decision 0030's types, `Allocator`, `estimate` and `lay_out`; tests of order and estimate | `crates/domain/src/room.rs`, `crates/domain/src/lib.rs`, `crates/domain/tests/room.rs` | nothing |
| 1 | C1 | the memory entry type in the session, with its reader | `crates/service/src/sessions.rs` | A3, A4 |
| 1 | Q1 | the job character's template: its prompt and purpose | the built-in characters | A5 |
| 1 | R1 | the rubric's three conversations and its grader | `crates/testkit` | nothing |
| 2 | I2 | `Shares` as the first allocator; `shares()` and its numbers move into it; tests every allocator must pass | `crates/domain/src/shares.rs`, `crates/domain/src/lib.rs`, `crates/service/src/context.rs`, `crates/service/tests/context.rs` | I1 |
| 2 | I3 | `Contributor` and `Turn`; `contributors/` with one empty file for each contributor of wave 3 | `crates/service/src/request.rs`, `crates/service/src/contributors/`, `crates/service/src/lib.rs` | I1 |
| 2 | C2 | the summary entry type in the session, with its reader | `crates/service/src/sessions.rs` | A2, A4 |
| 2 | Q3 | the query job's instructions and schema | its own file under the jobs | Q1 |
| 3 | K1 | the rules contributor: told lines, rules, the character's prompt, tools, as `must` pieces | `contributors/rules.rs` | I3 |
| 3 | K2 | the world contributor: what is off, and today's date as a `Turn` piece; `RUN-told-order`, `RUN-today` follow | `contributors/world.rs`, `specs/03-service.md` | I3 |
| 3 | K3 | the knowledge contributor: push search over the app's words, a piece for each passage, with relevance | `contributors/knowledge.rs` | I3 |
| 3 | K4 | the card contributor: the card's facts, then its memory read again at its pointers | `contributors/card.rs` | I3, C1 |
| 3 | K5 | the summary contributor: the newest summary as one piece | `contributors/summary.rs` | I3, C2 |
| 3 | Q2 | the summary job's instructions and schema | its own file under the jobs | Q1, C2 |
| 4 | W1 | the core answers for context through the contributors, `Shares` and `lay_out`; `fitted` on `Fill::newest` | `crates/service/src/core.rs` | I2, K1 to K5 |
| 4 | P1 | the view of a fill: each piece's label, origin, tokens, choice, and reason | `crates/protocol` | I1 |
| 4 | C6 | push fills the card's memory, once per thing the person says | `contributors/knowledge.rs` | K3, C1 |
| 5 | W2 | the host loop stops subtracting the instructions and tools from the room | `crates/server/src/inner/ours.rs` | W1 |
| 5 | E1 | the card's screen shows what went in and why, its summary, and its memory | `app/screens` | P1, W1 |
| 5 | C7 | a turn's end starts the summary job every N turns; slow and failed leave the tail | `crates/service/src/core.rs` | Q2, W1 |
| 5 | C8 | the query job's findings land in the card's memory | `crates/service/src/sessions.rs` | Q3, C6 |
| 6 | C9 | rebuild the summary from the session | the summary job's file | C7 |
| 6 | E2 | "Forget these" | `app/screens`, `sessions.rs` | E1 |
| 6 | R2 | the rubric run: the whole session, then the pieces with the summary | `crates/testkit` | R1, C7 |

Wave 1 can start now, all four at once. The person's layer, the character's layer and what is in
view each become a contributor later, with no change to the allocator.

## What the owner still decides

- **N, how often the summary refreshes:** every turn, every two, or every three. Proposed:
  every turn on a hosted model, every two on a local one.
- **The shares in part 6:** 1/8 for each block and at least 1/2 for the newest turn, with a
  ceiling of 2,000 tokens a block on a hosted model.
- **The job character:** one character for both the summary and the queries (proposed), or one
  for each; and its name.
- **The job character's model on the desk.** The same `gpt-oss:20b` the characters use,
  at low reasoning effort (proposed; B1 puts its cost to the answer under a second), or a
  smaller second model, which the 16 GB card may not hold beside the first.

## What this note would not build

- **Embeddings now.** The owner asked for plain SQL first, and push with good words may close
  most of the gap. The rubric shows whether it does.
- **Memory a person cannot see.** The people this serves distrust AI. The summary and every
  memory entry show on the card, and the person can clear them.
- **A second store.** The card's session holds memory and the summary. A new database means one
  more thing to migrate, back up, and explain.
- **The character's, the person's, or the view's layer now.** They wait until the card layer
  works and the rubric shows it helps. The person's layer also links one piece of work to
  another, and the person to a model's provider (`C-ai-unlinkable`). While every call stays on
  this device that risk shrinks; the owner weighs it again when hosted models return.
- **Retrieved text in the instructions.** It would change the beginning on every turn, and no
  cache would hold (decision 0029).
- **Hosted jobs.** Every job stays on this device until the owner says otherwise.
- **Cache markers now.** No profile needs them yet. A host that asks for them becomes its own
  small item once a character runs there.
