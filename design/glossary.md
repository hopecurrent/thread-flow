# Glossary

The words the design depends on. A word here has one meaning. If the code needs a different word,
the code gets a different word.

| word | meaning |
|---|---|
| task | one piece of work with a requester, a doer, and a commitment. The existing task ledger owns it. |
| card | one piece of work as the person sees it: a task, with its doer, and where it stands. |
| commitment | the promise between a task's requester and its doer: requested, promised, reported done, accepted, or one of the ways off. |
| thread | a conversation, independent of the channel it came from. It may produce tasks, answer a task, or wait on an external reply. |
| message | one turn in a thread: sender, recipients, body, attachments, time, and external ids. |
| attachment | a file or artifact carried by a message. |
| channel | a way Thread Flow reaches the outside world: email first, group chat later. |
| channel account | one configured identity on a channel, such as a mailbox. |
| channel port | the interface every channel adapter implements. |
| email adapter | the channel adapter for IMAP and SMTP, with maildir for tests. |
| workspace | the container of a body of work: its tasks, practices, resources, sessions, policy, and artifacts. Many people may share one. Isolation is between workspaces. |
| workspace registry | the record of workspaces: each workspace's id, name, people, and limits. |
| practice | a shareable way of working: a goal, roles, routines, policy, required resources, and character templates. A collection or sequence of routines, generalised so it transfers to another workspace. Its requirements are `PRAC-model`, `PRAC-import`, and `PRAC-expand` in `specs/09-practice.md`. |
| routine | a reusable sequence inside a practice: outcomes, approvals, escalations, and handoffs. Its requirements are `PRAC-routine`, `PRAC-step`, and `PRAC-expand` in `specs/09-practice.md`. |
| person | the one human whose work a workspace keeps. A person may belong to many workspaces. |
| resource | a provider profile, character, mailbox, folder, knowledge base, weave, or budget stored as a record: one kind, one id, one name, one source. |
| resource registry | persistence's resources, and the server's and service's one shared view of them. |
| character | a named resource that acts for a person or a workspace, with a model, prompt, capabilities, tool kit, permissions, budget, memory, and availability. |
| character spec | one character's definition: model, prompt, capabilities, tools, permissions, template and version. |
| template | a built-in character definition that a person may clone. |
| clone | a user-owned character made from a template, with its own settings and empty session. |
| cast | the enabled characters of one workspace, with personal characters allowed. |
| role | a named part in the orchestration: card maker, doer, explainer, or dealer. |
| role assignment | the character a role names. |
| settings operation | one provider, character, mailbox, or role change asked from the Settings screen. |
| bootstrap | the first seed of one provider and character from the command line. |
| external agent | a process or endpoint that runs its own loop. It is not a model-turn adapter. |
| dispatcher | the part that chooses a resource for a ready task, creates an assignment, and handles what happens next. |
| assignment | the durable link between a task and a resource: role, channel, budget, deadline, state, lease, and the reason for the choice. |
| lease | the time and capacity for which an assignment may keep a resource. |
| artifact | a durable result of an assignment: a file, draft, sent message, commit, summary, or decision. |
| run | one bounded stretch of work by a character on one task. |
| session | the file that keeps every message of a card's runs, whole, on the device (`sessions/card-N.jsonl`); a character's session keeps its state across cards. The core builds each request from a session, and derives the running summary and memory from it. |
| turn | one thing the person says and everything a character does until it answers: one run, often many requests. |
| running summary | a short account of a card's conversation so far, written by a job after a turn ends and kept in the card's session. A request carries it in place of the older messages; the core can write it again from the session. |
| tool kit | the tools a character may use, and their settings. |
| permission | what a character may do alone, must propose, or may never do. |
| provider profile | a model endpoint as data: base URL, key reference, models, preferences, quirks, local or hosted, and whether it is enabled. |
| model-turn adapter | an adapter that sends one model request and reads one turn. It is not an agent. |
| intake | turning a thread or a person's words into proposed tasks. |
| approval | the person's yes to a proposed action. |
| waiting-on-external | an assignment state for a sent message or requested reply that has not come back yet. |
| attention | what needs the person now: a question, approval, term, failure, or finished work to check. |
| builtin | a provider profile or character template shipped with Thread Flow, not a resource row. |
| user | a resource's source when a person created or cloned it. Not a person; see *person*. |
| folder | a resource kind: a working folder, repository, or document set. Renamed from *workspace* to free the word. |
| knowledge base | a resource kind: an indexed, rebuildable view over one or more folders. The folders are authoritative; every hit is a pointer with a revision, never a snippet. |
| passage | the lines a knowledge base's hit points at, read from its folder at the hit's revision. A request holds passages; the index never does. |
| working memory | what a character holds for its next requests, beyond its instructions, in layers: the card's, then the character's, then the person's, then the system's. The card's layer comes first: what its runs have found in knowledge bases, as pointers, and its running summary, both kept in the card's session. Decision 0029; `design/notes/2026-12-18-working-memory.md`. |
| memory layer | one level of working memory: card, character, person, or system, each under the one before. |
| what is in view | the screen a person is on and the cards and weaves it shows, which the app sends as ids with the person's words: a source of working memory that no code holds yet. |
| piece | one thing offered for a request: its text, where it comes from, how long it stays the same, and its worth. Decision 0030. |
| contributor | a source of pieces for a request: the rules, a knowledge base's search, the character, the card, the person, the state of the world, or the running summary. It may read through the ports; it never decides what goes in. Decision 0030. |
| allocator | the rule that decides which pieces go in a request within its room, and says why for each. It reads nothing else, and the same pieces and room give the same choices. It never orders the pieces. Decision 0030. |
| state of the world | what holds outside the conversation when a turn starts: the date, the device, what is running, and what is off. One contributor offers it. |
| look-up | the read-only tool by which a character looks something up in Thread Flow's own words and reads the passages found. `RUN-look-up`. |
| weave | a shared recipe for a kind of work, written as one file of weavecode; and, as a resource kind, that weave running: one process of the `stol` binary, one address, one token, its own records. Its requirements are `WEAVE-*` in `specs/11-weaves.md`. |
| weave's record | the thing a running weave holds, in one of the weave's states. It lives in the weave, never in Thread Flow; a card keeps only its id. Not a resource, which is also stored as a record. |
| gate | a weave, in its role: the check a card goes through before its doer starts, and whose record must come to rest before the doer may. Thread Flow is a gate builder. Not the *check*, which is the green light. |
| check | the green light: `cargo xtask check` and the `check` status it publishes — each system's job, the lint, and the mutation run. Decisions 0015 and 0019 say *gate* for it; *check* is the word from now on. |
| rest | how a weave's record held in a state has come to rest, as the weave's `rests` says: `finished`, `failed`, `returned`, or `forwarded`. |
| forced shutdown | the system ends a process, and everything it started, without the process's say. It follows an ask to stop that the process did not heed. Not the ask, which closes the process's standard input; not a *stop*, which names the whole procedure. It replaces `kill`, a retired word. |
| external | a resource reached through a contract outside Thread Flow's runtime. |
