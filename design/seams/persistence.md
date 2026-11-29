# The persistence seam

**Question.** How are records kept, and how does an old shape come forward?

**Answer.** The store port has two implementations: an in-memory store for tests and a SQLite store
for the data folder. Both keep entries in the order appended and answer them equal. The shape is
the length of `MIGRATIONS`: a new shape appends one step, a released step never changes, and
opening an older store copies it, brings it forward in one transaction, and keeps the copy beside
it.

The requirements are `TASK-store`, `TASK-store-shape`, `TASK-tests-every-store`, and
`RES-store`/`RES-migration` in [`specs/01-domain.md`](../../specs/01-domain.md) and
[`specs/06-resources.md`](../../specs/06-resources.md). ADR 0009 names the part.

## Invariants

1. **Entries are append-only, and reading answers them equal and in order** (`TASK-store`). Held by
   `the_memory_store_keeps_the_contract_every_store_keeps` and
   `a_sqlite_store_keeps_the_contract_every_store_keeps`, and by
   `entries_are_there_again_in_order_after_the_store_is_dropped_and_opened`.
2. **A failed append leaves the store as it was.** Held by
   `each_entry_the_adapter_cannot_keep_is_refused_with_invalid_input_and_nothing_is_kept` and
   `the_edge_values_the_adapter_can_keep_come_back_equal`
   (`crates/persistence/tests/store_sqlite.rs`).
3. **The shape is the count of migrations, and a new shape only appends** (`TASK-store-shape`).
   `SHAPE = MIGRATIONS.len()` is held by `opening_a_new_store_holds_the_newest_shape`; "only
   appends" is a rule with no check. See the gap below.
4. **An older store comes forward without losing a row, after a copy.** Held by
   `an_older_store_comes_forward_and_keeps_its_entries`, `the_copy_holds_the_store_as_it_was`, and
   `each_older_shape_comes_forward_and_keeps_a_copy`; a new store keeps no copy
   (`a_new_store_keeps_no_copy`).
5. **Opening the same store twice runs no migration a second time.** Held by
   `opening_a_store_again_runs_the_migrations_no_second_time`; `shape_reads_the_number_the_store_holds`.
6. **A store newer than the program is refused, not read.** Held by
   `a_store_newer_than_the_program_is_refused`.
7. **An entry kind the adapter does not know is `InvalidData`, never a panic.** Held by
   `entries_fails_with_invalid_data_when_a_row_has_a_kind_it_does_not_know`.
8. **A setting holds now; an entry holds history.** Shape 3 adds the settings table beside the
   entries (`crates/persistence/src/shape.rs`). The port documents it, and the writer's round trip is
   held by `the_writer_carries_a_setting_and_gives_it_back` (`crates/server/tests/writer.rs`).
9. **The two implementations answer one contract.** The store tests are written once and run twice
   (`TASK-tests-every-store`), so a difference between memory and SQLite fails a test rather than a
   person.
10. **A file that is not a database is `Other`, not a crash.** Held by
    `opening_a_file_that_is_not_a_database_fails_with_other`.

## Illegal states and their mechanism

| illegal state | the mechanism that makes it unrepresentable or refused |
|---|---|
| an entry written out of order or overwritten | the entries table is append-only in the adapter; no update or delete path exists |
| a half-applied migration | `shape::migrate` runs every step after the held version in one transaction (`crates/persistence/src/shape.rs`) |
| a migration that silently overwrites its copy | `free_copy` takes `.1`, `.2`, and so on; `backup_of` never reuses a name |
| a store from a newer build read by an older one | the held shape is compared with `SHAPE` before any step |
| an unknown stored kind accepted | the adapter answers `InvalidData`; the row is not guessed at |
| the memory store and SQLite disagreeing | the one contract suite, run against both |
| a released migration edited in place | the append-only rule and review; no mechanical check. Proposal: keep a checked-in database at each released shape, or a hash of each released step, and assert the prefix is unchanged, so an edit fails a test. |

## Failure classes and their oracle

| failure class | oracle |
|---|---|
| the file is not a database | `opening_a_file_that_is_not_a_database_fails_with_other` |
| an entry the adapter cannot keep | `each_entry_the_adapter_cannot_keep_is_refused_with_invalid_input_and_nothing_is_kept` |
| a store that is newer than the build | `a_store_newer_than_the_program_is_refused` |
| a migration step fails | the step's transaction rolls back; the copy stays beside the store (`crates/persistence/src/shape.rs`) and `cargo xtask migrate` reports it |
| a store cannot be opened at start | `start_fails_when_the_store_cannot_be_opened` (`crates/server/tests/run.rs`), which ends the process with status 3 (`PROG-exit`) |
| two processes write one data folder | `PROG-one-writer`: the start takes the folder for its own; the server's writer serialises its own requests (`crates/server/src/writer.rs`) |

## Non-goals

- No rule about a task, a move, a link, or a need. The store keeps an entry; the domain checks it.
- No derived state. A level, a readiness, or a priority is never a column (`TASK-derived`).
- No view, screen, or protocol type. The store keeps records, not answers.
- No network store and no server database. The one file is the person's device (`design/policies/data.md`).
- No backup schedule and no restore UI. The copy before a migration is the only copy the code makes.

## Checks

| check | what it holds |
|---|---|
| `cargo xtask test persistence` | both implementations of the store and every migration case |
| `cargo xtask migrate` | brings every data folder on the desk forward ahead of time, keeping its copy |
| `cargo xtask test server` | opening the store at start, and the single writer |
| `cargo xtask check` | the full run, including coverage and the mutation check |

No check holds that a released migration stays byte-for-byte unchanged. The append-only rule is in
[`AGENTS.md`](../../AGENTS.md) and `TASK-store-shape`, and a reviewer is the only oracle today.
Proposal: a test that opens a database kept at each released shape and asserts the migration from
it still lands on `SHAPE`, and a hash of each released step so an edit is a diff a test refuses.
