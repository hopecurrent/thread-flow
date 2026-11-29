# The auditor seam

**Question.** What may one run add to the board, and what must it cite to be allowed to add it?

**Answer.** An intake card goes to the auditor, a doer. The run reads one folder or knowledge base,
pins the revision it read once, and proposes cards. A proposal is a file, a requirement or decision
id, or a command and its digest, and the pointer must resolve at the pinned revision. The drafts are
written as the person's, with the auditor named as author. The person's ask is still the only thing
that makes a proposed card work.

The requirements are `AUD-template`, `AUD-propose`, `AUD-evidence`, `AUD-rev`, `AUD-bound`,
`AUD-dedupe`, and `AUD-actions` in [`specs/03-service.md`](../../specs/03-service.md), and
`TASK-evidence` in [`specs/01-domain.md`](../../specs/01-domain.md).

## The two sides

| side | what it knows |
|---|---|
| `domain` | the sixteenth field, its bounds, and that a character-authored draft without evidence is refused |
| `ports` | `Tool::Propose`, `Question::Propose`, and the proposed card's title, brief, needs, and evidence |
| `service` | the pin, the resolution, the dedupe, the 16-card bound, and the person's draft entry |
| `persistence` | the two new draft values in columns the entry table already has, so no shape step |
| `server` | the tool's schema and its one call into the core |
| `screens` | the card's evidence, when it has one |

## The record

```text
Evidence = file | id | command
file     = folder/path@rev:lines
id       = a requirement or decision id the folder states
command  = a command line and the digest of its output

Pin { folder, rev, card }
```

`Evidence` is one bounded text, 1 to 500 bytes with no control character. A file pointer names the
revision the run read; the model writes the path and lines, and the tool fills the folder and the
revision. A model that names another revision is refused rather than corrected.

## Why it is not the card maker

The card maker shapes one task with the person by conversation. It writes the person's own draft,
so its tools are `draft`, `ask`, `ready`, and its input is a thread or the person's words. The
auditor has no conversation: it reads a folder and proposes a set. Its failure is different too: a
wrong card maker wastes a question, and a wrong auditor fills the board.

The seam is still the same draft path. `cards::draft`, `Intent::AddDraft`, and `cards::actions`
are unchanged. That is deliberate: if the auditor wrote `Writer::Character`, `asked()` would make
the card look like someone else's, and the person would lose every requester-side move, including
withdraw. The author is recorded on the change, not used as the entry's writer.

## Invariants

1. **Evidence resolves.** A character-authored draft carries a pointer that resolves at its
   revision, or nothing is written. Resolution runs again on derive.
2. **The kit cannot dispose.** No tool in the auditor's kit writes a file, sends, runs a script,
   publishes, merges, or accepts.
3. **The person keeps the card.** The entry's writer is the person; the auditor is its author.
   `cards::actions` is unchanged by the proposal.
4. **The run chooses the revision.** The pin is taken at the run's start and filled into every
   pointer. A model's revision is never trusted.
5. **A pointer has one live card.** A pointer already on a live card is a duplicate, and the
   proposal is refused by name.
6. **The bound is named.** One run proposes at most 16 cards and reads one folder or base. A call
   over either bound is refused with the bound named.

## The dedupe

Before proposing, the run reads the open cards and their evidence. A proposal without a pointer is
an opinion; a pointer already on the board is a duplicate. The board may not grow a duplicate, and
a run on an unchanged folder adds nothing.

## Failure classes and their oracle

| failure | the oracle |
|---|---|
| a proposal with no pointer | the named refusal, and no draft added |
| a pointer to a path that is not there | the refusal names the pointer |
| a pointer at a stale revision | the refusal names both revisions |
| a pointer already on a live card | the dedupe refusal names the pointer |
| more than 16 proposals in one run | the refusal names the bound |
| a second run on an unchanged folder | no entry is added |
| `actions()` losing the person's moves | the test comparing `actions()` before and after a proposal |

## Non-goals

- **A new role.** The auditor is a doer on an intake card, not a fifth role.
- **A new state.** The ledger's draft, requested, and the rest stay as they are.
- **A second board.** There is no auditor table, no proposal table, and no new store shape step.
- **A model's confidence.** Only a pointer a person can open is evidence.
- **Editing code, running the gate, merging, or mirroring a tracker.** Those are later cards.
