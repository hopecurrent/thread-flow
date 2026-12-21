# The specification of thread-flow's service

**Reader.** Whoever builds the service, or writes a wrapper over it: the cli, the
desktop app, the server, or another app. After reading, they can write the service, write its tests,
or send it intents and read its views.

MUST, MUST NOT, and SHOULD in capitals have the meaning that RFC 2119 and RFC 8174 give them,
and stand only in requirements. Requirements start with their ids, and sit in sections 2 and 4.
The Summary and sections 1 and 3 are informative: they explain, and require nothing. Every
paragraph marked *Informative* is informative too, and so is every example.

## Summary

thread-flow's service is a library. It holds every rule and every record, computes every view, and
runs the character loop. It reaches outside itself only through the ports it defines, each with a
fake, so the service tests headless. The service has no process, no cli, and no socket.

The service's door is intents down and views up. A wrapper sends an intent and reads the views
that come back. A wrapper carries the door over whatever transport fits: a Rust call, Tauri's
commands, or HTTP. The service does not know which one.

The service knows seventeen intents and fourteen views. It checks an intent's shape and sizes at the
door. A view is a whole snapshot of one screen. The service checks every action before it
happens, writes an entry for every move the person makes, and runs each card's character.

## 1. Words

Every word that the [domain specification](01-domain.md), section 1, defines keeps its meaning
here: task, doer, requester, state, move, side, link, entry, persistence, and the rest. This crate's
own words follow.

| word | meaning here |
|---|---|
| service | thread-flow's rules and records as a library, `thread-flow-service` |
| door | the service's edge: an intent in, views out |
| intent | one request to the service, as plain data |
| view | one screen's whole content, as plain data |
| wrapper | a program that carries the door over a transport: the cli, the desktop app, the server |
| transport | how a wrapper carries the door: a Rust call, Tauri's commands, or HTTP |
| screen | one page a person looks at, named by what it shows |
| card | one task as thread-flow shows it, with a number |
| run | one bounded stretch of work on one card, started by the service, ended done, failed, or stopped |
| character | a named model that acts for the person |
| port | the trait the service defines for something outside itself |
| event | something that happened, which the wrapper hands the service |
| settings operation | one provider, character, or role change asked from the Settings screen |
| assignment | a card's durable link to the doer that owns it, with its role, state, rule, and one wait |
| wait | the assignment's record that the work is not running: what it waits on, since when, and a deadline or a next check |
| claim | the ledger's permission to take an offered card, or to start a claimed one |
| turn | one thing the person says and everything the character does until it answers: one run, often many requests |
| block | one part of a run's request, in the order `RUN-blocks` gives |
| running summary | a short text that stands in a request for a card's earlier turns (`RUN-summary`) |
| card's memory | the pointers to the passages a card's runs found (`RUN-memory-card`) |

## 2. Requirements

### 2.1 The library

**`CORE-library`.** The service MUST be a library. It MUST have no process, no cli, and no
socket.

**`CORE-ports`.** The service MUST reach everything outside itself through a port it defines, each
with a fake. A wrapper MUST fill the ports.

**`CORE-truth`.** The service MUST hold every rule and every record, MUST compute every view, and
MUST run the character loop.

**`CORE-nowrite`.** The service MUST write no log. A wrapper writes the log.

**`CORE-calls`.** The service MUST name the work each model request does with one call. The service MUST
answer each call from the model table: the model, its serving preferences, and the models to
fall back to in order. A run's model MUST come from the character that does the work, which
holds its capabilities and the person's approval.

### 2.2 The door

**`CORE-door`.** The service MUST take an intent and give back zero or more views. A wrapper MUST
reach the service through the door alone.

**`CORE-intents`.** The service MUST know these eighteen intents.

| intent | what it asks |
|---|---|
| `Show` | show a screen, named by what it shows |
| `NewCard` | start a new card, with its work, its doer, and the cards it waits on |
| `Move` | make a move on a card |
| `Report` | report the person's own work on a card done, with its result |
| `Decide` | answer an action the character proposed |
| `Stop` | stop the character on a card |
| `SetScripts` | put scripts in place of a card's scripts |
| `Explain` | ask a model to explain a card |
| `Advise` | ask the dealer what matters now, which move is legal, and what waits |
| `Say` | say something to the card maker |
| `PickDoer` | choose the doer of a draft |
| `Retry` | try a failed card's work again |
| `Later` | leave a card for later |
| `Answer` | answer the question a character stopped on |
| `AddDraft` | agree the read-back of a draft |
| `FromThread` | make a draft card from one email thread |
| `Settings` | add, edit, remove, or test a provider; clone, edit, or remove a character; add, edit, remove, or test a mailbox; assign a role |
| `SendToWeave` | send a card's words down to a weave as one record (`WEAVE-send-intent`) |

**`CORE-views`.** The service MUST send these fourteen views.

| view | what it holds |
|---|---|
| `List` | the list of cards |
| `Card` | one card |
| `New` | the new-card form |
| `Help` | the help |
| `Settings` | every provider, character, template, mailbox, weave, folder, and role assignment |
| `Roster` | who exists, what each can do, what is running, and why dispatch chose |
| `Inbox` | the connected mailboxes and their threads |
| `Thread` | one email thread and its messages |
| `Weave` | one weave: its states, and the records in each (`WEAVE-view`) |
| `Status` | every card and where it stands, and what the models cost |
| `Advice` | the dealer's order, each card's legal move or wait, and one sentence beside it |
| `Go` | go to another screen, as the answer to an intent that moved the person |
| `Changed` | something the service holds changed, so a screen asks for its view again |
| `Failed` | the intent failed, with its reason |

**`CORE-check`.** The service MUST check an intent's shape and sizes at the door, and MUST refuse
one that does not fit with a `Failed` view. It MUST bound the intent at 16,384 bytes of JSON, a
text at 1,000 bytes, a character prompt at 4,000 bytes, the cards a new card waits on at 16, and
an idempotency key at 64 bytes.

**`CORE-whole`.** A view MUST be one screen's whole content, as a snapshot. The service MUST NOT
send a part of a view.

**`CORE-screen`.** A view addressed to one screen MUST go to that screen alone. A view
addressed to none MUST go to every screen.

**`CORE-async`.** A wrapper MUST carry the door asynchronously. A call MUST NOT go deep into the
stack (the spec's principle 11).

**`CORE-transport`.** A wrapper MAY carry the door over a Rust call, Tauri's commands, or HTTP.
The service MUST NOT depend on which one.

### 2.3 The service's work

**`CORE-actions`.** The service MUST check every action against the permissions in force for the
character before it happens, and MUST stop an action the rules forbid.

**`CORE-ask`.** A doer run's question to the person MUST NOT need a permission: the check MUST
allow the question tool whatever the permissions in force say, and MUST give it no kind of action.
The question MUST still stop the run until the person answers (`ATTN-question`).

**`CORE-entries`.** The service MUST write one entry for each move the person makes, and MUST
refuse a move that the task rules refuse.

**`CORE-runs`.** The service MUST run each card's character, at most one run on one card at a time, and
MUST keep the model host behind its port.

**`CORE-usage`.** The service MUST write one use entry for each model request a run tells it of,
on the card the run serves, written by the character that made the request: the card's doer for
the doer's run, and the person's character for the card maker's and an explanation's run. A use
whose entry persistence refuses MUST become a fault, and the run MUST go on. A card's cost MUST
count its own requests and those of every task part of it, and the status view's spend MUST hold
today's, this week's, and this month's cost for each key, and this month's for each character.

**`CORE-state`.** What must outlast a restart MUST live in persistence. What lives only while the
wrapper runs, such as a run's grants, MUST stay in memory.

*Informative.* Persistence holds entries, which only grow, and settings, each of which holds now
and keeps no history. The settings the service keeps for itself are the outside's applied keys
(`OUT-once`) and, one for each card, the kept reading of a weave's record at rest
(`WEAVE-record-kept` in [`specs/11-weaves.md`](11-weaves.md)) and the weave the card goes through
first (`WEAVE-first-set`).

**`CORE-doer-told`.** The first message of a doer's run MUST hold the card's title, its brief, and
its needs, as the person agreed them. For a card that went through a weave first it MUST hold the
task the weave gave as well (`WEAVE-first-task`).

### 2.4 The assignment and its wait

**`ASG-one`.** A card MUST have at most one assignment in `claimed`, `running`, or `waiting`. An
assignment MUST stand in exactly one of `offered`, `claimed`, `running`, `waiting`, `finished`,
`failed`, `released`, or `blocked`. An offer to a card whose assignment is live MUST be refused,
and a refused offer MUST change nothing. An offer to a card whose assignment has ended, or is
blocked, MUST make a new `offered` assignment for that card. A blocked assignment MUST name no
doer and MUST carry the reason no doer could take the card (`DSP-blocked`).

**`ASG-wait`.** A wait MUST be entered only from `running`, and MUST name a `WaitOn` and a
deadline or a next check. A `WaitOn` MUST be exactly one of three cases: `Work`, which names a
run, build, script, or weave's record to poll; `Person`, which names a reviewer, the owner, or someone outside;
and `World`, which names what it waits on and has a deadline only. The name a wait carries MUST
hold 1 to 200 bytes of UTF-8 with no control character. A next check MUST be longer than zero. A
`World` wait MUST have a deadline and MUST NOT have a next check. The service MUST refuse a wait
that breaks any of these, and change nothing.

**`ASG-wake`.** Waking MUST be the only way out of `waiting`, and it MUST go to `running`,
`finished`, or `failed`. `Finish`, `Fail`, and `Release` MUST be refused while an assignment is
`waiting`. A waking from any state but `waiting` MUST be refused.

**`ASG-claim`.** A claim MUST move an `offered` assignment to `claimed`, or a `claimed`
assignment to `running`. A claim to `claimed` MUST be refused for a card that is not `offered`,
and a claim to `running` MUST be refused for a card that is not `claimed`, so a second claim on a
card that runs or waits MUST be refused. A claimed assignment whose process stopped MUST be
recoverable by a new claim to `running`, which MUST keep the same doer and MUST NOT make a second
owner.

**`ASG-wait-done`.** A run that ends on a wait MUST NOT report the card done. The card MUST stay
as it stood, and the view that shows it MUST say it waits. This generalises the mail channel's
`MAIL-wait` to every wait.

**`ASG-derived`.** The assignment ledger MUST come from the entries alone. The service MUST NOT keep
an assignment or a wait in a table of its own, and a restart MUST give the same assignment and the
same wait for the same entries. Replay MUST stop at the first assignment entry that breaks an
`ASG-` requirement and MUST treat persistence as broken.

### 2.5 The dispatch round

**`DSP-invariants`.** Dispatch MUST fill only a card whose doer is `Nobody`, and only in the
states `TASK-hand-over` allows. It MUST NOT replace a doer a card names, and a card that names
one MUST be unchanged by a dispatch round. It MUST be a pure function of the entries and the
cast, with no model call and no clock read beyond the assignment's `since`. A dispatch MUST
offer a claim, not take one, and the card and its assignment MUST agree or the dispatch MUST be
void. A choice with no reason MUST be refused.

**`DSP-strategy`.** Dispatch MUST take one of the presets `capability-first`, `cheapest`,
`fastest`, and `balanced`, or another strategy declared as data on the dispatcher. `balanced`'s
weights MUST be the person's; a missing weight MUST be refused. A strategy that cannot separate
two candidates MUST name the tie in its reason. A strategy that ranks cost MUST use the
candidate's name as its last criterion, so the order of the cast does not decide an equal-cost
choice.

**`DSP-reason`.** The assignment's `rule` MUST hold the readable reason dispatch chose, and a
reason MUST be 1 to 2,000 bytes of UTF-8 with no control character.

**`DSP-roster`.** The `Roster` view MUST hold every doer, what each can do, what each runs now,
every assignment's reason, the last choice and its reason, and each blocked card once with the
unmet need named.

**`CORE-contract`.** From thread-flow's first release, whoever changes the service MUST keep every
intent, view, port, and guarantee that this doc gives. Before that release, whoever changes one
MUST change this doc in the same commit.

### 2.6 The dealer

The dealer reads the whole board and answers what the person should do next, which move is legal
now, and what is not the person's to do yet. It is the fourth role beside the card maker, the doer,
and the explainer. It never disposes: it writes no entry, artifact, or assignment.

**`DEAL-order`.** An advice row's order MUST be its place in
[`thread_flow_domain::derived::by_priority`], counted from 0, with the card first in that order
first. The rows MUST follow that order. A model answer MUST NOT reorder, filter, or add a row.

**`DEAL-rules`.** Each row MUST name the rule that put it there: one of the `ATTN-*` ids in
section 2.10. A card that needs nothing from the person MUST NOT carry a move, and MAY be left out
of the advice.

**`DEAL-moves`.** A row MUST offer either no move or one `Action` from
[`thread_flow_service::cards::actions`] for that card and the person. The service MUST drop a row whose
move is not one of the card's actions now.

**`DEAL-waits`.** A row that offers no move MUST say what the card waits on, and when it has a
deadline, when that deadline is. A row that says neither what it waits on nor a move MUST be left
out.

**`DEAL-ties`.** A row's tie group MUST be the group [`thread_flow_domain::needs::shown`] gives its
place, so two equally important cards share one group. The dealer MUST NOT break a tie the ledger
keeps.

**`DEAL-write`.** `Advise` MUST be a view. It MUST NOT write an entry, an artifact, or an
assignment, and the advice type MUST have no field that could carry one.

**`DEAL-one`.** The service MUST compute the advice again when the attention set changes, and MUST
serve the advice it kept between those changes. In one wake it MUST call a model at most once.

**`DEAL-speech`.** A setting that is off by default MAY let the dealer put its advice into words.
The words MUST come from one Explain-shaped call with no tools, on the top card, and MUST sit
beside the advice as text. They MUST NOT change an order, a move, or a rule. With the model host
down the advice MUST still be complete; only the words are absent.

### 2.7 The auditor

The auditor is a doer, not the card maker. The card maker shapes one task with the person by
conversation; the auditor reads one folder or knowledge base and proposes a set of cards for the
person to agree. Its artifact is the proposed cards, and every one cites a pointer the person can
open. The shipped `auditor` template is the character it runs.

**`AUD-template`.** The `auditor` template, version 1, MUST offer exactly the tools `read`, `ls`,
`find`, `grep`, `propose`, and `look-up` (`RUN-look-up`). It MUST NOT offer a tool that writes or changes a file, sends a
message, runs a script, publishes, merges, or accepts. Its permissions MUST allow reading the
source it was given and writing its own draft entries alone, and MUST never allow changing a file,
sending, publishing, or merging.

**`AUD-propose`.** `propose` MUST be the only tool in the auditor's kit that writes. It MUST write
only drafts. It MUST write each draft as the person's entry, with the auditor recorded as its
author in the change, so `cards::actions` gives the person the requester's moves and
`Intent::AddDraft` remains the only writer of the ask.

**`AUD-evidence`.** A draft written by `propose` MUST carry evidence that resolves at the revision
the run pinned. A proposal with no pointer, a pointer to a missing path, or a pointer whose lines
are outside its file MUST be refused with the pointer named. A proposal whose pointer is already
on a live card MUST be refused with the pointer named. Resolution MUST run again when the board is
derived, so a folder that moved cannot hide a stale pointer.

**`AUD-rev`.** A run MUST pin the revision it reads once, at its start, and MUST write that
revision in every file pointer it proposes. The model MUST NOT choose the revision. A pointer that
names another revision MUST be refused, naming both.

**`AUD-bound`.** A run MUST propose at most 16 cards. A call that would exceed the bound MUST be
refused with the bound named. A run MUST read one folder or knowledge base and no more. A proposal
MUST fit the ledger's terms and needs bounds.

**`AUD-dedupe`.** Before it writes a proposal, the auditor MUST read the evidence on every live
card. The same pointer MUST NOT stand on two live cards. A run on an unchanged folder MUST add
nothing.

**`AUD-actions`.** A proposed draft MUST be indistinguishable from the person's own draft to
`cards::actions`: before it is asked it MUST offer the requester's draft moves, and after it is
asked it MUST offer the requester's moves from the resulting state. The auditor MUST NOT be able to
take a move, merge, publish, or accept.

### 2.8 The forge flow

A run whose character may change a file works in its card's place, not in the person's folder. The place comes from the folder seam (`FOLD-place`); the person's folder is untouched until an accept.

**`RUN-forge-flow`.** A run that may change a file MUST open its card's place for the card's folder and revision, and MUST make that place its working folder. The tools MUST be the existing file tools, `read`, `edit`, `write`, `ls`, `find`, `grep`, and `run` where scripts can run (`RUN-tools-here`); a tool argument MUST name a path inside the place and MUST NOT name a folder id. The card's `local` scripts MAY run in the place. A `build` script MUST NOT be the character's to run: the script is the gate, and the run MUST refuse it by name. A run that ends `done` MUST, in this order, commit with a message built from the card's number and brief and never from the model's text, push to the card's branch, and enter `waiting(WaitOn::Work)` naming the gate. It MUST NOT report the card done (`ASG-wait-done`). A run that ends `failed` or `stopped` MUST NOT commit or push, and MUST leave the place for the next run.

**`RUN-branch`.** A card MUST have one branch, named from its number alone, and the branch name MUST come from one function. A run MUST make one commit per run and MUST push that commit's sha to the branch. The commit trailer MUST name the card's number and the run's idempotency key, so a retry of the same run finds the same place and branch and makes no second branch. `ActionKind::Publish` MUST carry the permission for a push; a coder character's permission MUST be `propose`, so a run's push is allowed once and is not a grant for the rest of the run. A model that asks for a merge, a push to the folder's default branch, or a force push MUST be refused with a `Failed` naming the missing tool or the refused ref. No tool variant may reach the folder's contract.

**`RUN-change-shown`.** A card's view MUST hold what the card's branch changes in its folder, as the folder seam's `diff` answers it, at most 50,000 bytes, and MUST say whether it was cut. It MUST hold none when the branch changes nothing that has not landed. The card's screen MUST show the text as it is, as text alone, and MUST say plainly where it was cut.

**`CORE-maker-last`.** The card maker's run MUST make at most 12 model requests. Its last request
MUST offer only the tools that end its work, `ask`, `draft` and `ready`, so it ends with a question
or a draft. A run that reaches its last request and leaves neither a question, a draft, nor a
ready mark MUST end with a failure of its own kind, which the screens tell the person in plain
words; one that left any of them MUST end with no failure.

**`RUN-context`.** The context the service answers for one request of a run MUST fit what the
model reads: 100,000 tokens, or, when the host states the room the model has beside its
instructions and tools, that room less 4,000 tokens for the answer, counting a token for every
four bytes. The service MUST leave out old tool results first, oldest first. The service MUST
refuse a context that still does not fit within a stated room, in words that say so, so the
provider never cuts it without a word.

**`RUN-partial`.** The service MUST keep the words a run's model request has written so far, which
the model host tells as the provider writes them, in memory alone, cut to 64 KiB, until the
request's whole answer comes or the run ends. It MUST NOT write them to the session, the store, or
a tape.

**`RUN-about-itself`.** Every run's instructions MUST start by telling the model who it plays: a character in Thread Flow, working for one person; the character's name, from its `CharacterSpec`, on a character's run; its role's one-line work, from `roles.rs`; that its model's maker and product name are not its name; and where its model runs, from its provider's profile: on this device for a local provider, and at the provider by the name a person reads for a hosted one. The instructions of a run that no character makes, the explainer's, the dealer's, or one with no cast, MUST name its role alone. They MUST NOT name the person or the device (`C-ai-unlinkable`). The instructions of a run whose provider the registry does not hold MUST say nothing of where.

**`RUN-thread-flow`.** Every run's instructions, whatever its role, MUST tell the model what Thread Flow is, in under 70 words: a helper for one person's work; each piece of work is a card; a character does a card; a weave is a shared recipe for a kind of work; the person decides and a character proposes. The text MUST have one home, and each word in it that `design/glossary.md` defines MUST keep the glossary's meaning, which a test holds.

**`RUN-limits`.** The instructions of a run handed any tool MUST tell the model, after `RUN-not-known`, how much it reads at once, so it reads a long file in parts: that a tool result keeps its first `TOOL_RESULT_LINES` lines, 400, and that old results drop out as the work grows (`RUN-context`). They MUST NOT carry a number the run cannot know when it starts, such as the room its model has. The instructions of a run with no tools MUST say nothing of it.

**`RUN-today`.** Every run's instructions, whatever its role, MUST tell the model today's date, read from the service's clock when the run starts, on the device's own calendar, its offset from UTC read through the clock port from the system part, and written as RFC 3339 writes a date, after `RUN-not-known`. They MUST NOT carry the time of day, a time zone, a place, or anything else from the clock.

**`RUN-not-known`.** Every run's instructions, whatever its role, MUST tell the model, after what `RUN-about-itself` tells it, that it states as fact only what the request or its tools show it, and that for anything else it says it does not know. The text MUST have one home, and a role's own rules MUST NOT repeat it.

**`RUN-tools-here`.** The service MUST NOT hand a run a tool that cannot work on this device, as the program found it when it started: where the device has no sandbox set up for a card's local scripts, the service MUST NOT hand a doer's run `run`, whatever its character's tools say.

**`RUN-look-up`.** A run's tool kit MAY hold the tool `look-up`, by which a character looks something up in Thread Flow's own words, the built-in base `KB-builtin` names. Its call MUST take one argument, `query`, the question or the words to look for; the server MUST refuse a call without one before it asks the core. The call MUST change nothing and MUST NOT ask the person: the permissions check MUST take it as it takes `ls` of the working folder. The answer MUST hold at most `PASSAGES_MOST` passages, 3, most relevant first. The core MUST read each from the laid-out document at its hit's lines (`KB-authority`), and MUST put a line before it that says where it comes from: the document's name, and the headings over it or the term its table row defines, never a path on the device (`C-ai-unlinkable`). The whole answer MUST stay within `ANSWER_BYTES`, 1,500 bytes, before the words that mark a cut: a passage the budget cuts MUST end with words that say so, and the answer MUST leave out a passage with less than `PASSAGE_LEAST`, 120 bytes, of room. A search with no passage MUST answer, with no failure, that it found nothing. While the start's index run holds the index, or before any run filled it, the call MUST answer, with no failure, that the index is not ready yet, and MUST NOT wait for the run.

**`RUN-told-look-up`.** The instructions of a run handed `look-up` MUST tell the model, after `RUN-limits`, in one line, that before it answers from memory about Thread Flow, its cards, weaves or weavecode, it looks it up with that tool. The instructions of a run without the tool MUST say nothing of it.

**`RUN-told-off`.** The service MUST tell a doer's run, after today's date and before its role's rules, one short line for each tool its character's tools hold that `RUN-tools-here` left out, with the reason: for `run`, "You cannot run scripts on this device: no sandbox is set up." The service MUST tell a run with nothing left out nothing of it, and MUST tell a run with no tools, the explainer's and the dealer's, nothing of tools.

**`RUN-told-order`.** The lines a run's instructions carry before its role's rules MUST come in this order, one line each, what never changes first and what changes last, so a prompt's cache keeps the longest start byte for byte: `RUN-about-itself`, `RUN-thread-flow`, `RUN-not-known`, `RUN-limits`, `RUN-told-look-up`, `RUN-today`, then `RUN-told-off`. A blank line MUST part them from the role's rules. Together they MUST stay under 200 words, for a model that reads 16k tokens.

*Informative.* The requirements from `RUN-blocks` on say how the core makes a run's request from
the card's session so a prompt's cache holds. The core writes the entries of `RUN-memory-card` and
`RUN-summary` to the card's session and reads them back, but no request reads them yet. The order of the work is in
`design/notes/2026-12-18-working-memory.md`, and each one's test comes with its code
(`CORE-tests-cover`).

**`RUN-blocks`.** The core MUST build each request of a run from these blocks, in this order, the
most stable first: (1) the instructions and the tool list (`RUN-told-order`, the role's rules, the
character's prompt); (2) passages from Thread Flow's own words that hold for the whole card; (3)
the character's memory; (4) the card: its task, brief and needs, the cards it waits on, and its
memory, each passage read again at its pointer; (5) the card's running summary; (6) the newest
turn: the turns the summary does not cover, then the person's newest words, then every message of
the run so far. A block with nothing in it MUST add nothing to the request. The core MUST fix
blocks 1 to 5 at a run's first request and MUST keep them the same, byte for byte, until the run
ends; within a run the request MUST grow only at its end, under the cut of `RUN-context`. A
passage found during a run MUST NOT enter blocks 2 to 5 before the next turn. The same session,
clock and index MUST give the same request bytes.

*Informative.* `RUN-blocks` fixes the order of the blocks and what holds still for a turn, and
nothing more. A coming decision sets how the blocks share a request's room: one interface
through which many kinds of source add to a request.

**`RUN-summary`.** The core MUST keep a running summary of each card's conversation, and the
request MUST carry it in place of the turns it covers. The summary:

- MUST hold, in a schema with one field for each, what the person wants on the card, what they
  have decided, what the character has done, what stays open, and the facts the turns
  established, such as names, numbers, and files. The model's answer MUST be JSON in that schema
  (`DOOR-shape`), within a cap in tokens for the whole.
- MUST come from a small job (`DOOR-job`) in the background, after every `SUMMARY_EVERY` turns,
  2, one constant whatever the provider. The job MUST NOT start before the answer to the
  person's words has started. Its input MUST be the previous summary, the turns since it, and the
  card's title and brief.
- MUST come from the one job character that also writes the search queries, on a model on this
  device, the one the characters run on, at low reasoning effort (`CHAR-job` in
  [`specs/06-resources.md`](06-resources.md)).
- MUST stay in the card's session as an entry of its own type that names the last message it
  covers, and MUST replace those messages in a request, never in the session.
- A request MUST carry the newest summary and, word for word, every turn after the message it
  names, and no turn before that message.
- A job that is slow or fails, or whose reply holds no text, MUST leave the previous summary
  standing and the turns since it word for word, and MUST NOT fail a run.
- The core MUST be able to make the summary again from the session's messages alone, by
  summarizing them again in order; a request built after that MUST have the same blocks.
- The card's screen MUST show the current summary.

*Informative.* `SUMMARY_EVERY` is the owner's to set. The summary's cap in tokens waits on the
same coming decision as the shares of the room.

**`RUN-memory-card`.** The core MUST keep a card's memory in the card's session, as entries of
their own type, one for each passage found. An entry:

- MUST hold its layer, `card`; the passage's pointer, its base, folder, path, revision, and lines;
  what found it, the `look-up` tool, the push of the person's words, or the background search;
  the query; and the turn that found it.
- MUST NOT hold the passage's text: the core reads it again at the pointer's revision
  (`KB-authority`).
- MUST NOT hold a key, a `.env` or `*.pem` file, or a denied path (`KB-deny`); the person's name,
  the device's name, or a path on the device (`C-ai-unlinkable`); or the words a model writes
  while it streams (`RUN-partial`).

A card MUST hold at most 50 entries; a new one past that MUST put out the oldest. The memory
MUST last as long as the card's session, and deleting the card MUST delete it. The card's screen
MUST list the memory beside the summary, each entry with its source's name and headings, and MUST
offer to forget it: forgetting MUST write an entry that hides every earlier memory entry and
summary from every later request.

**`GATE-run`.** The folder's gate words MUST run in the card's place, through the service's `Runner`, on the head sha the run pushed. The outcome MUST be one entry, `Gate { card, folder, sha, outcome, log_tail }`, whose outcome is green or red, and whose log is the end of the gate's output bounded by `GATE_LOG_BYTES` and kept outside the folder. A gate that cannot start MUST be recorded red with the reason. A card whose gate is red MUST show the end of its output. The card MUST NOT be reported done by its run; a green gate MAY report it done, with the branch, the sha, and the gate as its result.

**`GATE-fresh`.** An accept of a code card MUST read the last gate entry for its folder. It MUST refuse with the sha named when that entry is absent, red, or for a sha that is not the place's head. A green entry for another sha MUST NOT be evidence, and the refusal MUST name the sha the entry read. A refused accept MUST change nothing in the folder.

**`MERGE-once`.** The accept of a code card MUST be the merge, and the merge key MUST be `(folder, branch, sha)`. One key MUST merge once: a second accept for it MUST be refused and MUST NOT retry the merge. The merge MUST be done only by the person's accept. `ActionKind::Merge` MUST have no row for a new character, and no tool variant MAY reach the folder's contract.

**`MERGE-conflict`.** A merge that conflicts MUST refuse the accept, MUST name the files, and MUST return the card to `promised` as the reject move does. It MUST leave the folder as it was and MUST keep the card's place.

**`MERGE-after`.** A merge that lands MUST advance the folder's default branch, MUST discard the card's place, and MUST keep the merge as an entry. The card's result MUST name the branch, the sha, and the gate entry. Whether the gate is green after the merge MUST be left to the folder's observation, never assumed here.

### 2.9 The outside's facts

The outside reports what happened to a card's work as an event the service applies once. The old
mailbox poller reads and the service takes an `Event`; an outside fact also carries an id at its
source, because a poller, a webhook, and a retry may all deliver the same fact.

**`OUT-event`.** The service MUST take `Event::Outside(OutsideEvent)`. The event MUST name its
folder, its kind, an external id, and its branch or its sha. Its kinds MUST be
`Pushed { branch, sha }`, `GatePassed { sha, entry }`, `GateFailed { sha, log_tail }`, `ReviewAsked { branch, who }`,
`ReviewApproved { who, sha }`, `Merged { branch, sha }`, and `Closed { branch, why }`. A branch in
an event MUST be the one that truly moved, landed, or closed, and never the one the folder has
checked out for that reason alone. A `Merged` MUST name the branch whose head landed on the folder's
default branch, and that head.

**`OUT-card`.** An event that names a card's branch (`RUN-branch`) MUST be about that card, while
that card has a place in the event's folder. An event that names only a sha MUST be about the one
card whose place stands on that sha. Any other event is about no card: the service MUST NOT choose a
card for it, MUST change nothing for it, and MUST NOT show it on a card. The service keeps no such
event, since the folder's own history already holds it.

**`OUT-once`.** The service MUST apply an event once by the key `(folder, kind, external id, sha)`.
The applied-key set MUST live in persistence, so a restart keeps it. A duplicate MUST change no
card, no wait, and no entry, and MUST add no history.

**`OUT-stale`.** An event that names a card's branch, with a sha that is not the card's place head,
MUST NOT wake the card, and a `Merged` of such a sha MUST make no merge entry. The service MUST record the event and MUST ignore
it with a reason that names the sha it read.

**`OUT-wake`.** The wake table MUST be the routine's, and the service MUST apply it by name. A
`Pushed` MUST leave the card's wait unchanged and MUST enter none: the run that pushed the branch
entered the wait on the gate (`RUN-forge-flow`). A `GatePassed` MUST make the wait `Person` with
the reviewer a `review` routine names, or `running` when the routine has no review. A
`GateFailed` MUST record the gate red, keep the end of its output bounded by `GATE_LOG_BYTES`,
and make the card `running`. A `ReviewAsked` MUST wait on the person named. A `ReviewApproved`
MUST make the card `running`. A `Merged` MUST be a fact: the service MUST keep it as one merge entry
with the default branch it landed on and the sha, MUST NOT keep a second one for a merge an accept
already kept (`MERGE-after`), MUST NOT report the card done, and MUST NOT accept it. A `Closed` MUST end the wait `failed` with the reason. An event MUST NOT move
a card to `accepted`; only the person's accept does (`TASK-moves`).

**`OUT-cursor`.** A poll MUST read each folder from the last cursor persistence kept and MUST keep
the next one. A folder's cursor MUST be the last commit seen on each of its branches. A folder with
no cursor MUST start at its branches' commits of that moment, with no event for what is older. A
pull that delivers nothing MUST write nothing. A poller restart MUST re-read from that cursor and
apply no duplicate.

*Informative.* An earlier release kept the cursor as a count of commits. Such a cursor reads as no
cursor, so its folder starts at the commits of that moment. That release also kept merges that never
happened, on cards that had nothing to do with them. Those entries are in the person's history,
which only grows, and nothing tells them from true ones for certain, so they stay as they are.

**`OUT-view`.** A card's view MUST show the last outside event it saw, whether the service applied
it, and the reason when it ignored it.

### 2.10 The attention set and the notice

Attention is what wants the person now. It is derived from states, never from a model, and each
entry names the rule that put it there.

**`ATTN-derived`.** The attention set MUST be a pure function of the entries, the assignment
ledger, the clock, and the repository's patience. It MUST NOT depend on the order in which the
same entries are read, on a model, or on a value the service stores beside the entries.

**`ATTN-rules`.** Each entry MUST name one of these rule ids, and the rule MUST name the state
that produced it.

| rule | the state that produces it |
|---|---|
| `ATTN-answer` | a card whose doer is the person, at `requested` or `promised` (`needs::need`, `Need::Answer`) |
| `ATTN-accept` | `reported-done`, `DoneWhen::Person`, doer not the person (`Need::Accept`) |
| `ATTN-counter` | `countered` on the person's own card (`Need::Counter`) |
| `ATTN-wait-ended` | a wait that woke into attention, including a wait on a person |
| `ATTN-wait-expired` | a wait past its deadline with no next check |
| `ATTN-blocked` | a card no cast member can do (`DSP-blocked`), or a gate failure a person must decide |
| `ATTN-stuck` | a card in `waiting` for longer than its repository's patience |
| `ATTN-question` | the card's character stopped on a question |
| `ATTN-action` | the card's character proposed an action for the person |
| `ATTN-failed` | the card's last run failed |

**`ATTN-silent-work`.** A wait on work that still has a next check MUST NOT put the card in the
attention set. A build passing is not the person's turn.

**`ATTN-own-list`.** The `Status` view MUST show the attention set as one section titled as the
person's own work, so `ATTN-blocked` and `ATTN-wait-expired` read as what cannot be funneled away
automatically, not as a queue of the machine's.

**`ATTN-patience`.** A folder MUST carry its patience as seconds, defaulting to one day. A card
whose wait has sat longer than the patience of the folder it belongs to MUST be in the set under
`ATTN-stuck`; a card in no folder MUST use the default.

**`NOTIFY-transition`.** The service MUST tell the wrapper when the set changes, and MUST NOT wait
for a timer. For each entry that entered the set it MUST emit a `Notice { card, rule, at }`, where
`at` is the version of the entry that put it there. When an entry leaves and no entry for that card
remains, it MUST emit one `Free { card }`.

**`NOTIFY-port`.** The service MUST reach the wrapper through the `Notify` port's
`show(&mut self, notice: &Notice)`. The shell's adapter MUST show an operating-system notification
grouped by card. The server's adapter MUST write the notice to its own log. The testkit's adapter MUST
record it.

**`NOTIFY-dedupe`.** A notice's identity MUST be `(card, rule, the entry's version)`. One identity
MUST be shown once. A restart MUST re-derive the set and emit nothing for an entry that was already
true before it. A card that flaps within one version MUST NOT make a stream.

**`NOTIFY-bounds`.** One wake MUST show at most one notice for one card and at most
`NOTICES_MOST` notices. A notice MUST carry the card, the rule, and the version, and MUST NOT carry
a card's body, a model's text, or a key.

## 3. What is not protected

This doc makes no security claim, so it names no attacker.

**What the service's rules do protect.** The service checks every action against the person's
permissions, refuses a move the task rules refuse, and keeps what must outlast a restart in
persistence.

**What they do not protect.**

- **The ports are the edge.** Whatever a wrapper puts behind a port is the wrapper's own. The
  service trusts the port's contract and nothing more.
- **A wrapper that reaches past the door.** The service checks the door. A wrapper that writes
  persistence or the files by another path is the wrapper's fault.
- **Two wrappers at once on one persistence.** The service holds no lock across two wrappers.
- **A model's words.** The service takes nothing a model says on trust; it checks every action, and a model can still be wrong in what it writes.

## 4. Tests

**`CORE-tests-cover`.** The service's tests MUST cover every id of section 2 but `CORE-contract`, including every `OUT-` requirement and one test for each outside kind.
Each test's name or its doc comment MUST hold the id it covers, and its name MUST say what it
checks.

**`CORE-tests-fakes`.** The service's tests MUST run against the fakes in the crate, with no real
persistence, clock, network, or model.

**`AUD-tests`.** The auditor's tests MUST cover a proposal without evidence, a pointer to a missing
path, a pointer at a stale revision, a pointer already on a live card, the bound of 16, a run on an
unchanged folder that adds nothing, and `cards::actions` on a proposed draft. A property test MUST
show that every card a run adds carries resolving evidence and that no two live cards share a
pointer.

**`CORE-tests-mutation`.** The repo's full run, `cargo xtask check`, MUST pass. It includes a mutation
test: a tool changes each line of the code in turn, and at least one test MUST fail for each
change.
