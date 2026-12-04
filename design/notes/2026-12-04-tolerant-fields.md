# Note, Dec 4, 2026: the fields that read a missing value

**Status.** A note. It lists and does not decide; it removes no attribute. The owner reads the list
and the removals become later issues.

**Reader.** The owner, deciding which tolerances to keep.

## What this lists

`crates/protocol/src/lib.rs` marks 40 fields with `#[serde(default)]`, alone or beside
`skip_serializing_if`. The command that finds them is:

```sh
grep -n -E 'serde\((.*, *)?default' crates/protocol/src/lib.rs
```

Such a field reads a message that lacks it. The table below gives each one: who sends it without
the field, the evidence for that, and whether a spec or a client still needs the tolerance. The
verdict is `keep` when a client named in a spec, or a file a test keeps, sends the field's message
without it; it is `remove` otherwise. A row's evidence is a spec id, a file and line, or a comment;
where nothing says, the row says `none found`.

A field marked only `skip_serializing_if` is not in this table. It leaves a null out of what is
sent and reads nothing differently. `crates/service/src/resources.rs` (33 such lines) and
`crates/ports/src/mail.rs` (10) are not listed here either: both hold what the store keeps, not
what crosses the protocol's edge.

## The list

| line | type and field | who sends it without the field | evidence | verdict |
|---|---|---|---|---|
| 207 | `Intent.Say.card` | the screens, and a scenario | `app/screens/src/screens/new.ts:25` sends `{kind:"say", text, request}` for a new card; `app/screens/test/new.test.ts:62` and `crates/service/tests/scenarios/card-maker.json:5` send the same shape | keep |
| 300 | `MailboxInput.path` | the screens | `app/screens/src/screens/settings.ts:224` omits an empty line's field; `MAIL-account` makes the path the Maildir kind's field | keep |
| 304 | `MailboxInput.host` | the screens | `app/screens/src/screens/settings.ts:225` omits an empty line's field; `MAIL-account` makes the host the IMAP kind's field | keep |
| 308 | `MailboxInput.port` | the screens | `app/screens/src/screens/settings.ts:226` omits a line that is not digits; `MAIL-account` makes the port the IMAP kind's field | keep |
| 312 | `MailboxInput.user` | the screens | `app/screens/src/screens/settings.ts:227` omits an empty line's field; `MAIL-account` makes the user the IMAP kind's field | keep |
| 316 | `MailboxInput.key_env` | the screens | `app/screens/src/screens/settings.ts:228` omits an empty line's field; `MAIL-account` says a missing key fails as a mailbox that cannot be read | keep |
| 320 | `MailboxInput.folder` | the screens | `app/screens/src/screens/settings.ts:229` omits an empty line's field; `MAIL-account` says an IMAP folder defaults to `INBOX` | keep |
| 402 | `ProviderInput.key_env` | nobody | none found | remove |
| 405 | `ProviderInput.base_env` | nobody | none found | remove |
| 408 | `ProviderInput.models` | nobody | none found | remove |
| 431 | `CharacterInput.capabilities` | nobody | none found | remove |
| 434 | `CharacterInput.tools` | nobody | none found | remove |
| 437 | `CharacterInput.permissions` | nobody | none found | remove |
| 884 | `AdviceWait.until` | nobody | none found | remove |
| 931 | `AdviceRow.action` | nobody | none found | remove |
| 937 | `AdviceRow.wait` | nobody | none found | remove |
| 960 | `AdviceView.sentence` | nobody | none found | remove |
| 986 | `ListView.advice` | nobody | none found | remove |
| 991 | `ListView.attention` | a kept tape or a recorded view | `crates/protocol/src/lib.rs:989`: "a kept tape or a recorded view never has to be thrown away for a field the core added"; ADR 0022 removes the kept tape from the gate | remove |
| 1029 | `AttentionRow.rule` | nobody | none found | remove |
| 1112 | `StatusRow.wait` | nobody | none found | remove |
| 1117 | `StatusRow.gate` | nobody | none found | remove |
| 1122 | `StatusRow.merge` | nobody | none found | remove |
| 1149 | `WaitView.deadline` | nobody | none found | remove |
| 1169 | `StatusView.attention` | nobody | none found | remove |
| 1442 | `OutsideView.reason` | nobody | none found | remove |
| 1446 | `OutsideView.log_tail` | nobody | none found | remove |
| 1450 | `OutsideView.who` | nobody | none found | remove |
| 1533 | `CardView.branch` | nobody | none found | remove |
| 1537 | `CardView.head` | nobody | none found | remove |
| 1542 | `CardView.gate` | nobody | none found | remove |
| 1547 | `CardView.merge` | nobody | none found | remove |
| 1551 | `CardView.wait` | nobody | none found | remove |
| 1555 | `CardView.last_event` | nobody | none found | remove |
| 1559 | `CardView.event` | nobody | none found | remove |
| 1577 | `CardView.attention` | nobody | none found | remove |
| 1582 | `CardView.parts` | a comment of the field itself | `crates/protocol/src/lib.rs:1580` ("A view written before a card could hold parts reads with none") | remove |
| 1590 | `CardView.waiting` | nobody | none found | remove |
| 1615 | `DraftView.evidence` | nobody | none found | remove |
| 1751 | `NewView.attention` | nobody | none found | remove |

## Counts

- `keep`: 7
- `remove`: 33

The 7 kept rows are the six `MailboxInput` fields and `Intent::Say.card`. The screens build the
mailbox input by leaving an empty line's field out (`settings.ts:224`), and `MAIL-account` makes
each one the field of one kind or the default of another. The new-card screen says something to
the card maker with no card to continue (`new.ts:25`), and the card maker makes a new draft.

The 33 removed rows have no sender. The core sets every one of them and the screens read the ones
they use (`views.ts` checks each fixture against the generated types), so nothing arrives without
them. `ListView.attention` and `CardView.parts` carry the reason in a comment rather than a sender:
each says a view written before the field existed reads with no rows. That reason was the kept
tape, and ADR 0022 takes the kept tape out of the gate.

## What this does not settle

- The order in which the removals happen, and whether a field is removed alone or with its
  neighbours in one group, such as the five `StatusRow` fields beside `wait`, `gate`, and `merge`.
- Whether `skip_serializing_if` on a field whose `default` goes stays. Removing `default` alone
  leaves a field that is left out of what is sent and required in what is read, which is a
  narrower tolerance than today's.
