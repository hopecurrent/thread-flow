# Glossary

The words the design depends on. A word here has one meaning. If the code needs a different word,
the code gets a different word.

| word | meaning |
|---|---|
| task | one piece of work with a requester, a doer, and a commitment. The existing task ledger owns it. |
| commitment | the promise between a task's requester and its doer: requested, promised, reported done, accepted, or one of the ways off. |
| thread | a conversation, independent of the channel it came from. It may produce tasks, answer a task, or wait on an external reply. |
| message | one turn in a thread: sender, recipients, body, attachments, time, and external ids. |
| attachment | a file or artifact carried by a message. |
| channel | a way Thread Flow reaches the outside world: email first, group chat later. |
| channel account | one configured identity on a channel, such as a mailbox. |
| channel port | the interface every channel adapter implements. |
| email adapter | the channel adapter for IMAP and SMTP, with maildir for tests. |
| resource | anything dispatchable or usable: a person, character, channel account, workspace, or budget. |
| character | a named resource that acts for a person, with a model, prompt, capabilities, tool kit, permissions, budget, memory, and availability. |
| agent spec | the definition of a character, whether builtin, user, or external. |
| template | a built-in character definition that a person may clone. |
| clone | a user-owned character made from a template, with its own settings and empty session. |
| external agent | a process or endpoint that runs its own loop. It is not a model-turn adapter. |
| dispatcher | the part that chooses a resource for a ready task, creates an assignment, and handles what happens next. |
| assignment | the durable link between a task and a resource: role, channel, budget, deadline, state, lease, and the reason for the choice. |
| lease | the time and capacity for which an assignment may keep a resource. |
| artifact | a durable result of an assignment: a file, draft, sent message, commit, summary, or decision. |
| run | one bounded stretch of work by a character on one task. |
| session | a character's state and memory across runs. |
| tool kit | the tools a character may use, and their settings. |
| permission | what a character may do alone, must propose, or may never do. |
| provider profile | a model endpoint as data: base URL, key reference, models, preferences, quirks, and local or hosted. |
| model-turn adapter | an adapter that sends one model request and reads one turn. It is not an agent. |
| intake | turning a thread or a person's words into proposed tasks. |
| approval | the person's yes to a proposed action. |
| waiting-on-external | an assignment state for a sent message or requested reply that has not come back yet. |
| attention | what needs the person now: a question, approval, term, failure, or finished work to check. |
| builtin | a resource or template shipped with Thread Flow. |
| user | a resource or template a person created or cloned. |
| external | a resource reached through a contract outside Thread Flow's runtime. |
