// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The store in SQLite (`src/sqlite.rs`): the contract every store
//! keeps, and what only a file shows.
#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]

#[path = "common/store.rs"]
mod contract;

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thread_flow_domain::commitment::{Move, Party, Terms, What};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::{Edge, TaskId};
use thread_flow_domain::task::{Doer, DoneWhen};
use thread_flow_domain::usage::{CallEnd, Caller, MicroUsd, ModelCall, ModelUse, Priced, Usage};
use thread_flow_persistence::shape::{COPIES_MOST, MIGRATIONS, Migrated, SHAPE, backup_of};
use thread_flow_persistence::sqlite::SqliteStore;
use thread_flow_ports::Store;

/// A file no other test uses; the file is removed when this drops.
struct TempFile(PathBuf);

impl TempFile {
    fn new(name: &str) -> TempFile {
        let p = std::env::temp_dir().join(format!("gt_sqlite_{}_{name}.db", std::process::id()));
        let _ = fs::remove_file(&p);
        TempFile(p)
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn open(f: &TempFile) -> SqliteStore {
    SqliteStore::open(&f.0).expect("open the store")
}

/// Opens the file, appends all, and closes it again.
fn put(f: &TempFile, all: &[Entry]) {
    let mut s = open(f);
    all.iter().for_each(|e| {
        s.append(e).expect("append");
    });
}

/// Opens the file and reads it.
fn read(f: &TempFile) -> Vec<Entry> {
    open(f).entries().expect("entries")
}

fn terms(text: &str, by: Option<SystemTime>) -> Terms {
    Terms {
        what: What::new(text).expect("a short what"),
        by,
    }
}

fn id(n: u64) -> TaskId {
    TaskId::numbered(n)
}

fn entry(secs: u64, change: Change) -> Entry {
    let at = UNIX_EPOCH + Duration::from_secs(secs);
    Entry {
        writer: Writer::Person,
        at,
        change,
    }
}

fn spend(n: u64) -> Entry {
    entry(n, Change::Spend { task: id(0), ms: n })
}

fn big() -> u64 {
    i64::MAX as u64 + 1
}

fn old() -> SystemTime {
    UNIX_EPOCH - Duration::from_secs(1)
}

fn add(by: Option<SystemTime>) -> Change {
    let doer = Doer::Person;
    Change::Add {
        terms: terms("x", by),
        done_when: DoneWhen::Person,
        doer,
    }
}

fn link(from: u64, to: u64) -> Change {
    let kind = Edge::PartOf;
    Change::Link {
        from: id(from),
        kind,
        to: id(to),
    }
}

/// The file lists each kind in name order, replaces a body and keeps `created_at`,
/// refuses an empty or over-large body, and removes a resource
/// (`RES-list`, `RES-write`, `RES-body`, `RES-remove`).
#[test]
fn a_sqlite_store_keeps_the_contract_every_store_keeps() {
    let f = TempFile::new("contract");
    contract::contract(&mut open(&f));
}

#[test]
fn a_sqlite_store_keeps_the_contract_of_calls() {
    let f = TempFile::new("calls-contract");
    contract::calls_contract(&mut open(&f));
}

#[test]
fn entries_are_there_again_in_order_after_the_store_is_dropped_and_opened() {
    let f = TempFile::new("reopen");
    let before = {
        let mut s = open(&f);
        contract::contract(&mut s);
        s.entries().expect("entries")
    };
    assert!(before.len() > 20);
    assert_eq!(read(&f), before);
}

#[test]
fn opening_again_keeps_the_entries_and_new_ones_come_after_them() {
    let f = TempFile::new("more");
    put(&f, &[spend(1), spend(2)]);
    put(&f, &[spend(3)]);
    assert_eq!(read(&f), vec![spend(1), spend(2), spend(3)]);
}

#[test]
fn opening_makes_an_absent_file_with_no_entry() {
    let f = TempFile::new("absent");
    assert!(!f.0.exists());
    let s = open(&f);
    assert!(f.0.exists());
    assert!(s.entries().expect("entries").is_empty());
}

#[test]
fn opening_a_file_that_is_not_a_database_fails_with_other() {
    let f = TempFile::new("garbage");
    fs::write(&f.0, "this is not a database. ".repeat(100)).expect("write");
    let e = SqliteStore::open(&f.0).err().expect("open must fail");
    assert_eq!(e.kind(), ErrorKind::Other);
}

#[test]
fn opening_a_new_store_holds_the_newest_shape() {
    let f = TempFile::new("shape-new");
    let s = open(&f);
    assert_eq!(s.shape().expect("shape"), SHAPE);
}

#[test]
fn shape_reads_the_number_the_store_holds() {
    let f = TempFile::new("shape-reads");
    let s = open(&f);
    let db = rusqlite::Connection::open(&f.0).expect("db");
    db.pragma_update(None, "user_version", 7).expect("set");
    drop(db);
    assert_eq!(s.shape().expect("shape"), 7);
}

#[test]
fn an_older_store_comes_forward_and_keeps_its_entries() {
    let f = TempFile::new("shape-old");
    put(&f, &[spend(7)]);
    // An older build wrote the store and recorded no shape number.
    let db = rusqlite::Connection::open(&f.0).expect("db");
    db.pragma_update(None, "user_version", 0).expect("reset");
    drop(db);
    SqliteStore::migrate(&f.0).expect("it comes forward");
    let _ = fs::remove_file(backup_of(&f.0, 0));
    let s = open(&f);
    assert_eq!(s.shape().expect("shape"), SHAPE);
    assert_eq!(s.entries().expect("entries"), vec![spend(7)]);
}

#[test]
fn opening_a_store_again_runs_the_migrations_no_second_time() {
    let f = TempFile::new("shape-again");
    put(&f, &[spend(7)]);
    let again = open(&f);
    assert_eq!(again.shape().expect("shape"), SHAPE);
    assert_eq!(again.entries().expect("entries"), vec![spend(7)]);
}

/// The migration indexes resources by kind at shape 6 (`RES-migration`).
#[test]
fn the_shape_that_holds_uses_indexes_the_kind_of_entry() {
    let f = TempFile::new("shape-kind-index");
    let _s = open(&f);
    let db = rusqlite::Connection::open(&f.0).expect("db");
    let indexed: String = db
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'index' AND name = 'entries_kind'",
            [],
            |row| row.get(0),
        )
        .expect("the index is there");
    assert!(indexed.contains("(kind)"), "{indexed}");
}

#[test]
fn a_store_newer_than_the_program_is_refused() {
    let f = TempFile::new("shape-newer");
    let shape = open(&f).shape().expect("shape");
    let db = rusqlite::Connection::open(&f.0).expect("db");
    db.pragma_update(None, "user_version", shape + 1)
        .expect("bump");
    drop(db);
    let err = SqliteStore::open(&f.0).err().expect("open must fail");
    assert_eq!(err.kind(), ErrorKind::InvalidData);
}

#[test]
fn the_table_is_named_entries_and_its_kind_column_holds_text() {
    let f = TempFile::new("table");
    put(&f, &[spend(1), entry(2, Change::Lapse { task: id(0) })]);
    let db = rusqlite::Connection::open(&f.0).expect("db");
    let kinds: Vec<String> = db
        .prepare("SELECT kind FROM entries ORDER BY rowid")
        .expect("prepare")
        .query_map([], |r| r.get::<_, String>(0))
        .expect("query")
        .map(|r| r.expect("a text kind"))
        .collect();
    assert_eq!(kinds.len(), 2);
    assert_ne!(kinds[0], kinds[1]);
    assert!(kinds.iter().all(|k| !k.is_empty()));
}

#[test]
fn entries_fails_with_invalid_data_when_a_row_has_a_kind_it_does_not_know() {
    let f = TempFile::new("badkind");
    put(&f, &[spend(1), spend(2)]);
    let db = rusqlite::Connection::open(&f.0).expect("db");
    let sql = "UPDATE entries SET kind = 'no such kind' \
               WHERE rowid = (SELECT MAX(rowid) FROM entries)";
    assert_eq!(db.execute(sql, []).expect("update"), 1);
    let got = open(&f).entries();
    assert_eq!(got.err().map(|e| e.kind()), Some(ErrorKind::InvalidData));
}

fn refused() -> Vec<Entry> {
    let r = What::new("r").expect("what");
    let doer = Doer::Person;
    let mv = Move::Promise;
    let changes = vec![
        add(Some(old())),
        Change::Counter {
            task: id(0),
            offer: terms("x", Some(old())),
        },
        Change::Lapse { task: id(big()) },
        link(big(), 0),
        link(0, big()),
        Change::Make {
            task: id(big()),
            by: Party::Performer,
            mv,
        },
        Change::Counter {
            task: id(big()),
            offer: terms("x", None),
        },
        Change::ReportDone {
            task: id(big()),
            result: r,
        },
        Change::GiveTo {
            task: id(big()),
            doer,
        },
        Change::OwnPriority {
            task: id(big()),
            priority: None,
        },
        Change::Spend {
            task: id(big()),
            ms: 1,
        },
        Change::Spend {
            task: id(0),
            ms: big(),
        },
        Change::Spend {
            task: id(0),
            ms: u64::MAX,
        },
    ];
    let mut all: Vec<Entry> = changes.into_iter().map(|c| entry(1, c)).collect();
    let mut early = entry(1, Change::Lapse { task: id(0) });
    early.at = old();
    all.push(early);
    all
}

/// When the file cannot keep an entry, it refuses the whole entry and stays unchanged
/// (`TASK-store`).
#[test]
fn each_entry_the_adapter_cannot_keep_is_refused_with_invalid_input_and_nothing_is_kept() {
    let f = TempFile::new("refused");
    {
        let mut s = open(&f);
        s.append(&spend(1)).expect("append");
        refused().iter().enumerate().for_each(|(n, bad)| {
            let err = s
                .append(bad)
                .err()
                .unwrap_or_else(|| panic!("refusal {n} was kept: {bad:?}"));
            assert_eq!(err.kind(), ErrorKind::InvalidInput, "refusal {n}");
            assert_eq!(s.entries().expect("entries"), vec![spend(1)], "refusal {n}");
        });
        s.append(&spend(2)).expect("append after the refusals");
    }
    assert_eq!(read(&f), vec![spend(1), spend(2)]);
}

#[test]
fn the_edge_values_the_adapter_can_keep_come_back_equal() {
    let f = TempFile::new("edges");
    let top = i64::MAX as u64;
    let priority = |p| Change::OwnPriority {
        task: id(0),
        priority: Some(p),
    };
    let mut first = entry(0, add(Some(UNIX_EPOCH)));
    first.at = UNIX_EPOCH;
    let all = vec![
        first,
        entry(
            1,
            Change::Spend {
                task: id(top),
                ms: top,
            },
        ),
        entry(2, link(top, top)),
        entry(3, priority(i64::MIN)),
        entry(4, priority(i64::MAX)),
    ];
    put(&f, &all);
    assert_eq!(read(&f), all);
}

/// A store at `shape`, as a build that knew only the first `shape` steps
/// left it, holding one entry when it has the table for one.
fn store_at(f: &TempFile, shape: u32) {
    let db = rusqlite::Connection::open(&f.0).expect("db");
    for step in MIGRATIONS.iter().take(shape as usize) {
        db.execute_batch(step).expect("an old step");
    }
    db.pragma_update(None, "user_version", shape)
        .expect("the shape");
}

/// An older store comes forward to the newest shape after a copy, keeping every
/// entry, setting, and resource (`RES-migration`), and the step adds the practices table
/// and its unique pair (`PRAC-migration`).
#[rstest::rstest]
fn each_older_shape_comes_forward_and_keeps_a_copy(#[values(1, 2, 3, 4, 5, 6, 7)] shape: u32) {
    let f = TempFile::new(&format!("shape-from-{shape}"));
    store_at(&f, shape);
    let kept = SqliteStore::migrate(&f.0).expect("it comes forward");
    let backup = backup_of(&f.0, shape);
    let _ = fs::remove_file(&backup);
    assert_eq!(
        kept,
        Some(Migrated {
            from: shape,
            to: SHAPE,
            backup,
        })
    );
}

#[test]
fn the_copy_holds_the_store_as_it_was() {
    let f = TempFile::new("shape-copy");
    put(&f, &[spend(7)]);
    let db = rusqlite::Connection::open(&f.0).expect("db");
    db.pragma_update(None, "user_version", 2)
        .expect("an older shape");
    drop(db);
    SqliteStore::migrate(&f.0).expect("it comes forward");
    let backup = backup_of(&f.0, 2);
    let copy = rusqlite::Connection::open(&backup).expect("the copy opens");
    let shape: i64 = copy
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("its shape");
    let rows: i64 = copy
        .query_row("SELECT count(*) FROM entries", [], |row| row.get(0))
        .expect("its entries");
    drop(copy);
    let _ = fs::remove_file(&backup);
    assert_eq!((shape, rows), (2, 1));
}

#[test]
fn a_new_store_keeps_no_copy() {
    let f = TempFile::new("shape-new-no-copy");
    assert_eq!(SqliteStore::migrate(&f.0).expect("a new store"), None);
}

#[test]
fn a_store_at_the_newest_shape_keeps_no_copy() {
    let f = TempFile::new("shape-same-no-copy");
    put(&f, &[spend(7)]);
    assert_eq!(SqliteStore::migrate(&f.0).expect("already there"), None);
}

#[rstest::rstest]
fn an_older_store_opens_and_comes_forward_by_itself(#[values(1, 2, 3, 4, 5, 6, 7)] shape: u32) {
    let f = TempFile::new(&format!("shape-opens-{shape}"));
    store_at(&f, shape);
    let s = open(&f);
    let backup = backup_of(&f.0, shape);
    let kept = (
        s.shape().expect("shape"),
        s.migrated().cloned(),
        backup.exists(),
    );
    let _ = fs::remove_file(&backup);
    assert_eq!(
        kept,
        (
            SHAPE,
            Some(Migrated {
                from: shape,
                to: SHAPE,
                backup,
            }),
            true
        )
    );
}

#[test]
fn a_store_migrated_ahead_of_time_opens_with_nothing_more_to_do() {
    let f = TempFile::new("shape-after-task");
    store_at(&f, 2);
    SqliteStore::migrate(&f.0).expect("it comes forward");
    let _ = fs::remove_file(backup_of(&f.0, 2));
    assert_eq!(open(&f).migrated(), None);
}

/// Each entry of a model request moves to the table of calls, and the other
/// entries stay (`TASK-calls`).
#[test]
fn shape_eight_moves_the_use_entries_to_the_table_of_calls() {
    let f = TempFile::new("shape-eight");
    store_at(&f, 7);
    let db = rusqlite::Connection::open(&f.0).expect("db");
    db.execute_batch(
        "INSERT INTO entries (kind, writer, at_s, at_n, task, sub, text) VALUES
            ('use', 'Zoë', 1797206400, 5, 3, 'card-3',
             'model openrouter/a/b c' || char(10) || 'served_by Particle AI' || char(10) ||
             'requests 1' || char(10) || 'ms 50' || char(10) || 'input_tokens 10' || char(10) ||
             'output_tokens 20' || char(10) || 'cached_input_tokens 3' || char(10) ||
             'reasoning_tokens 4' || char(10) || 'cost_micro_usd 100' || char(10) ||
             'estimated_micro_usd 40' || char(10) || 'unpriced 0' || char(10)),
            ('use', NULL, 1797206401, 0, 3, 'draft-3',
             'model a/b' || char(10) || 'requests 1' || char(10) || 'unpriced 1' || char(10));
        INSERT INTO entries (kind, at_s, at_n, task, num) VALUES ('spend', 1797206402, 0, 3, 9)",
    )
    .expect("entries");
    drop(db);
    SqliteStore::migrate(&f.0).expect("it comes forward");
    let _ = fs::remove_file(backup_of(&f.0, 7));
    let s = open(&f);

    let entries = s.entries().expect("entries");
    let calls = s.calls(UNIX_EPOCH).expect("calls");

    let run = |run: &str, character: Option<&str>| Caller::Run {
        run: run.to_owned(),
        card: Some(id(3)),
        character: character.map(str::to_owned),
    };
    let at = UNIX_EPOCH + Duration::from_secs(1_797_206_400);
    assert_eq!(entries.len(), 1);
    assert_eq!(
        calls,
        [
            ModelCall {
                at: at + Duration::from_nanos(5),
                caller: run("card-3", Some("Zoë")),
                used: ModelUse {
                    model: String::from("openrouter/a/b c"),
                    served_by: Some(String::from("Particle AI")),
                    tier: None,
                    usage: Usage {
                        requests: 1,
                        ms: 50,
                        input_tokens: 10,
                        output_tokens: 20,
                        cached_input_tokens: 3,
                        reasoning_tokens: 4,
                        cost: MicroUsd::new(100),
                        estimated: MicroUsd::new(40),
                        unpriced: 0,
                    },
                },
                ended: CallEnd::Answered,
            },
            ModelCall {
                at: at + Duration::from_secs(1),
                caller: run("draft-3", None),
                used: ModelUse {
                    model: String::from("a/b"),
                    usage: Usage::one(Priced::Unknown),
                    ..ModelUse::default()
                },
                ended: CallEnd::Answered,
            },
        ]
    );
}

#[test]
fn shape_four_clears_the_kept_model_table_and_catalog() {
    let f = TempFile::new("shape-four");
    store_at(&f, 3);
    let db = rusqlite::Connection::open(&f.0).expect("db");
    db.execute_batch(
        "INSERT INTO settings VALUES ('model-table', x'7b7d'), ('model-catalog', x'7b7d'), ('other', x'01')",
    )
    .expect("settings");
    drop(db);
    SqliteStore::migrate(&f.0).expect("it comes forward");
    let _ = fs::remove_file(backup_of(&f.0, 3));
    let s = open(&f);
    let kept = (
        s.setting("model-table").expect("read"),
        s.setting("model-catalog").expect("read"),
        s.setting("other").expect("read"),
    );
    assert_eq!(kept, (None, None, Some(vec![1])));
}

#[test]
fn the_released_steps_read_as_kept() {
    insta::assert_snapshot!("migrations", MIGRATIONS.join("\n;\n"));
}

/// A store at `shape` whose step 4 fails: its `settings` is a view, which a
/// step cannot delete from.
fn broken_store_at(f: &TempFile, shape: u32) {
    store_at(f, shape);
    let db = rusqlite::Connection::open(&f.0).expect("db");
    db.execute_batch(
        "DROP TABLE IF EXISTS settings; CREATE VIEW settings AS SELECT 'x' AS name, x'00' AS body",
    )
    .expect("a broken store");
}

/// The shape the file at `f` holds, read past the store.
fn shape_on_disk(f: &TempFile) -> i64 {
    rusqlite::Connection::open(&f.0)
        .expect("db")
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("its shape")
}

/// Every copy beside the store, by name.
fn copies(f: &TempFile) -> Vec<String> {
    let name =
        f.0.file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
    let mut found: Vec<String> = fs::read_dir(f.0.parent().expect("a folder"))
        .expect("the folder reads")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|other| other.starts_with(&format!("{name}.shape-")))
        .collect();
    found.sort();
    found
}

fn remove_copies(f: &TempFile) {
    let folder = f.0.parent().expect("a folder");
    for copy in copies(f) {
        drop(fs::remove_file(folder.join(copy)));
    }
}

#[test]
fn a_migration_that_fails_leaves_the_store_as_it_was() {
    let f = TempFile::new("fails-whole");
    broken_store_at(&f, 3);
    let failed = SqliteStore::open(&f.0).is_err();
    let shape = shape_on_disk(&f);
    remove_copies(&f);
    assert_eq!((failed, shape), (true, 3));
}

#[test]
fn a_migration_of_several_steps_never_stops_at_a_shape_in_between() {
    let f = TempFile::new("fails-between");
    broken_store_at(&f, 2);
    let failed = SqliteStore::open(&f.0).is_err();
    let shape = shape_on_disk(&f);
    remove_copies(&f);
    assert_eq!((failed, shape), (true, 2), "step 3 rolled back with step 4");
}

#[test]
fn a_failed_migration_says_what_failed_that_the_store_is_as_it_was_and_where_its_copy_is() {
    let f = TempFile::new("fails-words");
    broken_store_at(&f, 3);
    let words = SqliteStore::open(&f.0)
        .err()
        .expect("the step fails")
        .to_string();
    let name = backup_of(&f.0, 3)
        .file_name()
        .expect("a name")
        .to_string_lossy()
        .into_owned();
    remove_copies(&f);
    assert!(
        words.starts_with(&format!(
            "the store could not come forward from shape 3 to shape {SHAPE}: step 4: "
        )) && words.ends_with(&format!(
            "it is as it was, and a copy of it is {name}, and the next start tries again"
        )),
        "{words}"
    );
}

#[test]
fn the_next_start_tries_again_and_keeps_a_copy_of_its_own() {
    let f = TempFile::new("fails-retry");
    broken_store_at(&f, 3);
    let first = SqliteStore::open(&f.0).is_err();
    // The cause is put right: settings is a table again.
    let db = rusqlite::Connection::open(&f.0).expect("db");
    db.execute_batch(
        "DROP VIEW settings; CREATE TABLE settings (name TEXT PRIMARY KEY, body BLOB NOT NULL)",
    )
    .expect("put right");
    drop(db);
    let again = SqliteStore::open(&f.0).map(|s| s.migrated().cloned());
    let kept = copies(&f);
    remove_copies(&f);
    let name =
        f.0.file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
    assert_eq!(
        (first, again.ok().flatten().map(|m| m.from), kept),
        (
            true,
            Some(3),
            vec![format!("{name}.shape-3"), format!("{name}.shape-3.1")]
        )
    );
}

#[test]
fn a_new_store_makes_no_copy_beside_it() {
    let f = TempFile::new("new-no-copy-file");
    let _s = open(&f);
    assert_eq!(copies(&f), Vec::<String>::new());
}

#[test]
fn a_store_with_every_copy_name_taken_says_so_and_stays_as_it_was() {
    let f = TempFile::new("copies-full");
    store_at(&f, 3);
    let first = backup_of(&f.0, 3);
    let names: Vec<PathBuf> = std::iter::once(first.clone())
        .chain((1..COPIES_MOST).map(|n| {
            let mut name = first.as_os_str().to_owned();
            name.push(format!(".{n}"));
            PathBuf::from(name)
        }))
        .collect();
    for name in &names {
        fs::write(name, b"").expect("a copy");
    }
    let words = SqliteStore::open(&f.0).err().map(|err| err.to_string());
    let shape = shape_on_disk(&f);
    remove_copies(&f);
    assert_eq!(
        (
            words.is_some_and(|words| words.contains("1000 copies of shape 3")),
            shape
        ),
        (true, 3)
    );
}

/// The newest shape keeps resources listable by kind, without walking every resource of
/// every kind (`KB-store`).
#[test]
fn kb_store_the_newest_shape_indexes_resources_by_kind() {
    let f = TempFile::new("shape-resources-kind");
    let _store = open(&f);
    let db = rusqlite::Connection::open(&f.0).expect("the file opens");
    let indexed: String = db
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'index' AND name = 'resources_kind'",
            [],
            |row| row.get(0),
        )
        .expect("the index is there");
    assert!(indexed.contains("(kind)"), "{indexed}");
}
