# The specification of Thread Flow's resources

**Reader.** Anyone who builds or changes the resource registry, provider profiles, character
templates, the cast, or the Settings screen. After reading, they can add a provider, clone a
character, assign a role, and run a card through the character.

MUST, MUST NOT, and SHOULD in capitals have the meaning that RFC 2119 and RFC 8174 give them, and
stand only in requirements. Requirements start with their ids, and sit in sections 2 and 4. The
Summary and sections 1 and 3 are informative: they explain, and require nothing. Every paragraph
marked *Informative* is informative too, and so is every example.

## Summary

A resource is one provider profile, one character, one mailbox account, one folder, one knowledge
base, or one weave the person owns or may use. Resources live in persistence, not in a compiled-in setting. A built-in provider profile and a
built-in character template ship with the server and are not resource rows. A clone and a mailbox
account are the person's resources.

A character owns its model, prompt, capabilities, tools, and permissions. The cast is the set of
enabled characters. Four roles name the characters that make cards, do cards, explain cards, and
deal the board.
A run uses its character's model and rules, never one global model.

The Settings screen lists providers, characters, templates, roles, and mailboxes, and sends
settings operations through the service's door.

## 1. Words

Every word that [`specs/01-domain.md`](01-domain.md) and [`specs/03-service.md`](03-service.md)
define keeps its meaning here. This spec's own words follow.

| word | meaning here |
|---|---|
| resource | one provider profile, character, mailbox account, folder, knowledge base, or weave stored as a record |
| kind | what a resource is: `provider`, `character`, `mailbox`, `folder`, `knowledge`, or `weave` |
| source | where a resource comes from: `builtin` or `user` |
| provider profile | what one model host states about itself and how to reach it |
| character template | a built-in definition a person may clone |
| character spec | one character: its model, prompt, capabilities, tools, and permissions |
| clone | a user character made from a template, with its own settings and empty session |
| cast | the enabled characters of one person |
| role | a named part in the orchestration: card maker, doer, explainer, or dealer |
| role assignment | the character a role names |
| settings operation | one change or test asked from the Settings screen |
| bootstrap | the first seed of one character from the command line |

## 2. Requirements

### 2.1 The resource registry

**`RES-store`.** Persistence MUST keep resources in a table of its shape 6, with columns `kind`,
`id`, `name`, `source`, `body`, `created_at`, and `updated_at`. A resource's kind MUST be
`provider`, `character`, `mailbox`, `folder`, `knowledge`, or `weave`. The pair `kind` and `id`
MUST be the key. The pair `kind` and `name` MUST be unique. The newest shape step MUST index
resources by kind, so one kind is listed without walking every other kind.

**`RES-id`.** A resource id MUST be 1 to 64 bytes of lowercase ASCII letters, digits, and `-`,
MUST start with a letter, and MUST NOT end with `-`.

**`RES-name`.** A resource name MUST be 1 to 100 bytes of UTF-8, MUST NOT be empty after trimming,
and MUST hold no control character.

**`RES-body`.** A resource body MUST be 1 to 16,384 bytes of UTF-8 JSON. Persistence MUST keep it
opaque and MUST refuse a body that is empty or over the largest size. The service MUST validate the
JSON for its kind before it writes it.

**`RES-source`.** A resource's source MUST be `builtin` or `user`. A built-in provider profile or
character template MUST NOT be a resource row. A user clone MUST be a resource row with source
`user`.

**`RES-list`.** Persistence MUST list every resource of one kind, in the order of its name, and
MUST NOT list a resource of another kind.

**`RES-write`.** A write MUST replace the body of an existing resource of the same kind and id and
MUST keep its `created_at`. A write of a new resource MUST set both times to the current time. A
refused write MUST change nothing.

**`RES-remove`.** The service MUST remove a user resource by kind and id. The service MUST refuse to
remove a provider profile while any character names it. The service MUST leave a built-in profile or
template untouched, since it has no row. A removed mailbox account MUST NOT be read again.

**`RES-migration`.** Persistence older than shape 6 MUST come forward to shape 6 after a copy, keeping
every entry, setting, and resource it held. The migration MUST add the resources table at shape 5
and index resources by kind at shape 6, and MUST NOT rewrite an older migration step.

### 2.2 Provider profiles

**`PROV-fields`.** A provider profile MUST hold:

- id and label
- base URL
- the environment variables a key may come from, in order
- up to 32 model ids, or none for any model
- hosted or local
- enabled or disabled
- serving preferences: only, first, and ZDR
- quirks: streams, temperature, JSON schema, serving preferences, and the reasoning effort sent
  for a call that states none with the field its host takes it in (`INF-effort` in
  [`specs/05-inference.md`](05-inference.md)), or none; the built-in `ollama` profile states `low`
  in `reasoning_effort`, and a profile kept before it had an effort states none
- how long a host on the device keeps a model loaded after a call, or none for the host's own
  default; the built-in `ollama` profile keeps it 30 minutes
- where a host on the device says how many tokens a model reads as it runs, or none; the built-in
  `ollama` profile reads it from Ollama's `/api/ps` and `/api/show`
- the result of its last test, or none

**`PROV-validate`.** The service MUST refuse a provider profile whose id is not a resource id, whose
label is empty, whose base URL is not `http://` or `https://`, whose key variable is not uppercase
ASCII letters, digits, and `_`, whose model list has more than 32 entries, or whose model entry is
empty. It MUST treat a missing ZDR preference as `true`.

**`PROV-builtin`.** The server MUST ship at least these built-in profiles: `openrouter`, `ollama`,
and `llamacpp`. A built-in profile MUST be read-only. A person MUST be able to add a user profile
that copies any built-in profile.

**`PROV-test`.** A provider test MUST send `GET` to the profile's base URL followed by `/models`,
with the key from the first variable the profile names that is set, in the file `env` of the data
folder or in the environment (`PROG-env-file` in [`specs/04-server.md`](04-server.md)). When the
profile names a variable and none is set, the test MUST send nothing and MUST fail with the words
that say where to write the key. It MUST wait at most ten seconds. A 2xx answer MUST mean the profile answered. A test MUST send no completion and
MUST NOT write a key, a header, a query string, or a body to the log.

**`PROV-live`.** A provider profile added, edited, enabled, or disabled MUST be used by the next
model call that names it, without a restart. A profile removed while unused MUST be absent from
the next list and the next call.

### 2.3 Characters

**`CHAR-template`.** A character template MUST hold an id, a version, a name, a system prompt,
capabilities, a tool kit, and default permissions. It MUST NOT name a provider profile or a model.
A template MUST be validated when it loads.

**`CHAR-builtin`.** The server MUST ship four templates, `assistant`, `auditor`, `coder`, and
`weaver`, at version 1. `assistant` MUST carry the general tools. `auditor` MUST read a folder and
propose cards for the person, and MUST NOT change a file (`AUD-template`). `coder` MUST add the code
capability and the same tools. `weaver` MUST carry `coder`'s tools and permissions and MUST add the
weaves capability, and the tool `add-weave` with a change of a definition it proposes
(`WEAVE-propose-permit`), and the tool `weaves` (`WEAVE-list-tool`). Its prompt MUST hold the
weavecode reference, MUST name the card's `check` and `test` scripts as what says a weave is right,
and MUST tell the character never to run the gate. Every built-in template MUST hold the tool
`look-up`, by which a character learns Thread Flow from its own words (`RUN-look-up`).

**`CHAR-job`.** The server MUST ship one job character's template, `keeper` at version 1, apart
from the four in `CHAR-builtin`. Its prompt MUST give it one purpose, a card's memory: the running
summary (`RUN-summary`) and the search queries. It MUST hold no tool and MUST NOT send, change a
file, or write an entry. Its model MUST be the model of the first enabled character, in name order,
with an enabled provider on this device, at low reasoning effort. With no such character there MUST
be no job character, so no job goes to a hosted model (`DOOR-job`). The settings MUST NOT list it as
a template or a character, and a person MUST NOT give it work. Its name is the owner's to change.

**`CHAR-spec`.** A character spec MUST hold an id, a name, its source, the template id and version
it came from, a provider profile id, a model, a system prompt, capabilities, a tool kit,
permissions, and enabled or disabled. The provider profile MUST exist and be enabled. The model
MUST be 1 to 200 bytes. The prompt MUST be at most 4,000 bytes. The spec MUST hold at most 32
capabilities, each 1 to 200 bytes.

**`CHAR-clone`.** A clone MUST be written as a user resource with an empty session. It MUST keep
the template id and version it was cloned from. Its name MUST be unique among characters. A clone
MUST be editable without changing its template.

**`CHAR-migration`.** Persistence older than shape 8 MUST come forward to shape 8 after a copy. The
migration at shape 8 MUST take the tool `tell`, which no longer exists, out of each character that
holds it, and MUST change nothing else.

**`CHAR-edit`.** A person MUST be able to change a user character's name, prompt, capabilities,
tools, permissions, provider, model, and enabled state. A built-in template MUST NOT be edited.
Changing a character MUST NOT change another character or a template.

**`CHAR-remove`.** The service MUST remove a user character. A role that named it MUST fall back to
the default character. If no default character remains, the role MUST name nobody.

**`CHAR-run`.** A character's run MUST use the model, system prompt, tool kit, and permissions of
that character. A card whose doer names a missing or disabled character MUST fail with a `Failed`
view that names the character, and MUST NOT fall back to another character.

### 2.4 The cast and its roles

**`CAST-roles`.** The service MUST know four roles: card maker, doer, explainer, and dealer.

**`CAST-default`.** The first seeded character MUST fill every role until the person assigns
another. The default character MUST be the first enabled character in name order.

**`CAST-assign`.** A person MUST be able to assign an enabled character to a role. An assignment to
a missing or disabled character MUST be refused and MUST change nothing.

**`CAST-doer`.** A doer run MUST use the character its task names. The service MUST NOT choose a
different character because the named one is busy, missing, or disabled.

**`DSP-invariants`.** Dispatch MUST fill only a card whose doer is `Nobody`, and only while its
commitment is `draft`, `requested`, `declined`, `released`, or `lapsed`. Dispatch MUST NOT
replace a doer a card names, for any reason. A dispatch round MUST be a pure function of the
entries and the cast: it MUST NOT call a model and MUST NOT read the clock beyond the
assignment's `since`. A choice MUST offer a claim, not take one: the card's doer and the
assignment's doer MUST agree, and a disagreement MUST void the dispatch. A dispatch with no
reason MUST be a refused write.

**`DSP-strategy`.** Dispatch MUST choose through a strategy that is data or a small trait on the
dispatcher, never a branch through the service. The built-in presets MUST be `capability-first`,
`cheapest`, `fastest`, and `balanced`. `capability-first` MUST rank by capability and
availability only. `balanced` MUST weigh money, time, and social standing with the person's
settings, and a missing weight MUST be a refusal, not a default of zero. A strategy that cannot
separate two candidates MUST say so in its reason, and MUST NOT break the tie silently. A strategy
that ranks cost MUST use the candidate's name as its last criterion, so the order of the cast does
not decide an equal-cost choice.

**`DSP-reason`.** A dispatch reason MUST be a readable rule id of 1 to 2,000 bytes of UTF-8 with
no control character, and the assignment's `rule` MUST hold it. The roster view MUST show the
reason, not only the choice.

**`DSP-roster`.** The service MUST send a `Roster` view that holds every doer the cast knows, what
each can do, the cards each runs now, every card with an assignment and its reason, the last
choice and its reason, and every blocked card once.

**`DSP-blocked`.** A card no candidate can do MUST get a `blocked` assignment whose rule names
the first need no candidate met. A blocked card MUST appear once in the roster, with that need
named, so the person can read what cannot be funneled away automatically.

### 2.5 The Settings screen

**`SET-view`.** The service MUST send a `Settings` view that holds every built-in and user provider
profile, every character template and user character, every role assignment, every mailbox
account, every weave (`WEAVE-settings` in [`specs/11-weaves.md`](11-weaves.md)) with, for one
Thread Flow runs, its file, its port, and the fault of its start when it has one, and every folder
with its location, default branch, gate, local scripts, and place root. The view MUST be the whole snapshot, as
every view is.

**`SET-intent`.** The service MUST take one `Settings` intent whose operation is one of:

- add, edit, remove, or test a provider profile
- clone, edit, or remove a character
- add, edit, remove, or test a mailbox account
- add, test, or remove a weave
- add or remove a folder, or set a folder's gate and local scripts
- assign a character to a role

**`SET-refused`.** A settings operation that does not fit this spec MUST fail with a `Failed` view,
MUST change no resource, and MUST leave the registry as it was.

### 2.6 Bootstrap

**`BOOT-seed`.** When the registry holds no character and `--model` names a built-in provider
profile with a model, the first start MUST create one user character from the `assistant`
template. Its name MUST come from `--character`, default `character`, and its provider and model
MUST come from `--model`.

**`BOOT-once`.** The seed MUST run once. Persistence that recorded the seed MUST NOT seed again, even
when the person later removes every character.

**`BOOT-none`.** When no model is named, the first start MUST seed no character, and a workspace
without a model MUST be a setup state the person leaves, not a supported mode. The Settings screen
MUST remain the way to add a provider and clone a character.

### 2.7 The model table

**`CHAR-model`.** The model table MUST hold no row for a run. A run's model MUST come from its
character. The model table MUST keep the calls that are not runs. A core whose settings name no
model MUST take the model the table names first — a `run` row an older store wrote, else the
table's first row — so the card maker's role has a model the workspace already runs; a workspace
whose table is empty too MUST refuse a run (`BOOT-none`).

### 2.8 Folders

**`FOLD-kind`.** `folder` MUST be a resource kind. It MUST be the word persistence keeps for it. The
server MUST NOT invent a separate `repository` kind: a git repository is a folder, and a goal over
three repositories is a goal over three folders.

**`FOLD-body`.** A folder's body MUST hold its id, its name, its own location, an optional remote
URL, its default branch, the gate's words, its local scripts, an optional place root, its merge
policy, its patience in seconds, and its source. The merge policy MUST be `person` or `gate`. A folder that
names no place root MUST have one of its own under the server's data folder, unless the folder holds
that data itself. That folder, and a folder that is not a git repository, MUST answer `Unsupported`
when a card asks for a place; neither MUST copy itself so that a change looks possible.

**`FOLD-patience`.** A folder's patience MUST be the time a card in it may wait before
`ATTN-stuck` puts it in the person's attention. It MUST default to one day when the folder names
none, and it MUST be read from the folder the card belongs to.

**`FOLD-policy`.** A folder's merge policy MUST be read by one rule, named `MERGE-once`, and that rule MUST require the person's accept unless a recorded rule id says the gate alone may merge. The `gate` policy MUST NOT merge without that recorded rule.

**`FOLD-validate`.** The service MUST refuse a folder whose id or name is not a resource id or name,
whose own location is not a folder that exists, whose remote is set without a default branch,
whose gate words are not a `build` script's words (`TASK-scripts`), whose scripts break
`FOLD-scripts`, whose place root is not
writable, or whose place root is inside the folder. A refused folder MUST change nothing. The
refusal MUST say what is missing: a folder with no gate MUST be told to name the command a card's work
must pass, and Settings MUST send an unfinished folder to be refused rather than say nothing.

**`FOLD-scripts`.** A folder MAY hold local scripts beside its gate. Each MUST have a name and a
command line as `TASK-scripts` bounds a `local` script's. The gate MUST count as the folder's one
`build` script, named `gate`: a folder MUST hold at most 20 scripts with it, and no two with one
name. The service MUST refuse a change of a folder's scripts that breaks any of these, or that
holds a `build` script beside the gate, MUST say which in words, and MUST keep nothing of it. A run
in a card's place MUST find a script by name among the card's scripts first and then among its
folder's local scripts, and MUST start a folder's script as it starts the card's own
(`RUN-forge-flow`).

**`FOLD-place`.** A folder's place for a card MUST be a real location under the folder's place
root, and its path MUST be a function of that root and the card number only. The place MUST be a
git worktree of the folder's own repository. It MUST NOT be a cache or a virtual path.

**`FOLD-calls`.** The folder seam MUST answer eight git-only calls: `open`, `head`, `commit`,
`push`, `merge`, `diff`, `forget`, and `observe`.

- `open` MUST make the card's place at a revision, and MUST make it once for a `(folder, card)`
  pair. It MUST answer `Unsupported` for a folder that cannot accommodate a worktree.
- `head` MUST answer the place's sha and branch.
- `commit` MUST stage the place's work and answer `Nothing` or the new sha.
- `push` MUST refuse the folder's default branch and MUST refuse force.
- `merge` MUST answer `Done`, `Already`, or `Conflict`, and MUST answer `Already` for a
  `(folder, branch, sha)` that already landed.
  It MUST land on the branch it names and on no other, and what landed MUST be asked of that branch. The person's checkout MUST move only when it stands
  on that branch. Their uncommitted work, staged or not, and a merge or a rebase they have not
  finished MUST stay as they are. When git will not move the branch because of these, or because
  another worktree has it, the merge MUST change nothing and MUST say why and what to do.
- `diff` MUST answer what the card's place has committed against the point it left the folder's
  default branch at, as git's plain text, and nothing for a card with no place or work that has
  landed. It MUST run no program the folder's own settings name, and MUST write nothing.
- `forget` MUST remove the place and keep the branch.
- `observe` MUST answer, as the service's outside events (`OUT-event`), what happened in the folder
  since a cursor, and the next cursor. The cursor MUST be the commit each branch, local or
  remote-tracking, stands on, and with no cursor there MUST be no event. Each branch that moved or
  appeared MUST be one `Pushed` with the commit it stands on now, for any number of commits. Each
  other branch whose head the folder's default branch newly holds MUST be one `Merged`, even after
  the person deletes that branch. A deleted branch MUST leave the cursor. When git no longer has the
  last seen commit of the default branch, the observation MUST start at its new commit and MUST
  answer no `Merged`.

Every call MUST read the folder it names as Settings holds it at that moment: a folder the person
adds MUST answer at once, with no restart of the server, and a folder the person removes MUST be
unknown at once.

There MUST NOT be a `fetch` or a `changed` call: `open` resolves the revision, the place
is a real directory, and `commit` answering `Nothing` is the answer to "did anything change". The
gate MUST run through the service's runner, never inside this seam.

**`FOLD-one-card`.** A card MUST name at most one folder. A card's place path MUST NOT depend on a
second folder. A change that spans folders MUST be several cards joined by `part of` and ordered by
`waits on`.

**`FOLD-write`.** Thread Flow MUST NOT write inside a folder's own checkout except when an explicit
accept lands a merge. Committing and pushing happen in the place, not in the folder. A merge MUST
land only on an accept.

**`FOLD-remove`.** The service MUST refuse to remove a folder while a card names it. A card names a
folder while it has a place in it.

**`FOLD-gone`.** A folder location that stops existing MUST make every folder call fail with a
named reason, and MUST NOT make the server panic.

## 3. What is not protected

This spec makes no security claim, so it names no attacker.

- **A key in the environment.** The process can read every key in its environment; the OS key
  store comes later.
- **A provider test.** A profile that answers `/models` may still refuse or fail every completion.
- **A built-in template.** The server trusts the templates it ships; a template is not a
  security boundary.
- **A role assignment.** A role names a character; it grants no permission the character does not
  already hold.
- **Two writers at once.** Persistence's own specification already states this gap.
- **A provider that changes under a run.** A profile edited during a call changes the next call;
  the call in flight keeps the profile it started with.

## 4. Tests

Each test's name or its doc comment holds the id it covers.

**`RES-tests`.** The resource registry's tests MUST cover every id of section 2.1, and the one
persistence contract MUST run against the in-memory and SQLite persistence implementations.

**`PROV-tests`.** The provider profile's tests MUST cover `PROV-fields`, `PROV-validate`,
`PROV-builtin`, `PROV-test`, and `PROV-live`. A test that reads a host MUST use a recording or a
fake probe, and never the network.

**`CHAR-tests`.** The character tests MUST cover every id of sections 2.3, 2.4, 2.5, and 2.6, with
one test for each refusal.

**`DSP-tests`.** The dispatch tests MUST cover every `DSP-` requirement, with one test for each
preset, one for a missing `balanced` weight, one for a tie, one for a blocked card, and a
property that a card naming a doer is unchanged by a dispatch round.

**`SET-tests`.** The Settings view and intent tests MUST cover every operation, a refused
operation, and a restart that keeps the person's profiles, characters, roles, and mailboxes.

**`FOLD-tests`.** The folder tests MUST cover `FOLD-kind`, `FOLD-body`, `FOLD-validate`,
`FOLD-scripts`, `FOLD-place`, `FOLD-calls`, `FOLD-one-card`, `FOLD-write`, `FOLD-remove`, and
`FOLD-gone`. One
contract suite MUST run against the real git adapter and the fake. The refusals MUST be tests: no
location, a remote with no branch, two folders on one card, removal with an open card, a place root
inside the folder, and a document set asked for a place.

**`RES-tests-mutation`.** The repo's full run, `cargo xtask check`, MUST pass, including the
mutation check.
