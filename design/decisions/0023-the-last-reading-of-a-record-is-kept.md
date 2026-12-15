# 0023. The last reading of a record at rest is kept

- Status: Accepted
- Date: 2026-12-14
- Supersedes: 0021 in part (no copy of the record in persistence; "Persistence holds no record")
- Affects: service (the card's view of its record, Settings' removal of a weave), persistence
  (one setting for each card)
- Specs: `specs/11-weaves.md` (`WEAVE-record-outside`, `WEAVE-record-kept`, `WEAVE-rest-*`);
  `specs/03-service.md` (`CORE-state`); `specs/01-domain.md` (section 2.6)

## Context

0021 kept nothing of a record but its two ids, and left open where the last reading of a record
is kept across a restart: "Today it is read again." A record on its way is read again within two
seconds of a start, so nothing is lost. A record at rest is not: the card no longer waits on it,
so nothing reads it. After the app started again, a card that asked the person about a returned
record still asked, and the answer still reached the right record, but the state's `why` and the
record's fields, the reasons, were gone from the card. A finished or failed record's result was
gone the same way.

Thread Flow is a client app. It is quit, force-quit, and started again as a matter of course, so
what a card shows of its record has to outlast that.

## Decision

1. **Thread Flow keeps the reading a card shows of its record at rest.** When a read shows the
   record in a resting state, of any kind of rest or none, the service keeps the weave's id, the
   record id, the state's name, its kind of rest, its `why`, and the fields as the card shows
   them: at most 50, each name at most 200 bytes and each value at most 1,000, with the count of
   the rest. It keeps what is shown and no more, so the store never holds a record's 2 MiB.
2. **It is a copy for showing.** The running weave stays the owner of the record. Nothing is sent
   from the kept reading, and it is drawn as plain text, as before (`WEAVE-shown-as-text`).
3. **It is a setting, one for each card.** Persistence already holds settings beside the entries:
   a name, and what was last kept under it. The reading of card N is the setting
   `weave-reading-N`. No table, no migration, no new file. An entry was the other candidate, and
   was not taken: entries only grow (`TASK-store`), and a kept reading must be replaced by a newer
   rest and must go when its weave is removed.
4. **The view of a record at rest comes from the kept reading alone.** The core holds no second
   copy in memory, so the card's view before and after a restart is the same by construction.
5. **It goes when the record no longer rests, or the weave goes.** The setting is left empty when
   the person's answer is sent, when the card is sent again, and when the weave is removed
   (`WEAVE-remove`). No requirement removes a card today, so nothing else lets it go.
6. **A secret is not looked for.** The weave's fields are shown and kept as they are. The spec
   lists it among what is not protected.

## Consequences

- A card shows the reasons, the result, or what went wrong after a restart, with no call to the
  running weave, and whether or not the weave still runs.
- The data folder's store now holds words a weave wrote, bounded to about 62 kB for each card
  that has a record at rest.
- A kept reading can be older than the record: a running weave may change a record after it
  rests. The view says what was last read, as it did.
- A session that keeps a tape reads no record, so it keeps no reading, and no tape changes.
- What a card shows of a record on its way, the trouble of the last read, and an answer whose
  patch failed stay in memory, and a restart reads the record again.

## Alternatives considered

- **Read the record again at start.** Rejected: a card that waits on the person, or whose wait
  ended, names no record to the asking loop, and a weave that is not running has no answer. The
  card would show nothing until the weave ran again, and for a weave somebody else runs, maybe
  never.
- **An entry for each rest.** Rejected: see 3 above. The words would stay in the store for ever.
- **Keep the whole record.** Rejected: the card shows a bounded part, and a copy of more than is
  shown is a copy with no use.
