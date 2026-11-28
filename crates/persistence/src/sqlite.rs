// SPDX-License-Identifier: LicenseRef-Proprietary
//! The local store's adapter for SQLite: one database file for the person,
//! with the entries in one table that is only added to. It reaches SQLite through the `rusqlite` crate.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, params};

use thread_flow::commitment::{Move, Party, Terms, What};
use thread_flow::entry::{Change, Entry, Writer};
use thread_flow::graph::{Edge, TaskId};
use thread_flow::resource::{Kind, Resource, Source};
use thread_flow::scripts::Scripts;
use thread_flow::task::{Doer, DoneWhen, Needs, Sort};
use thread_flow::usage::ModelUse;
use thread_flow_ports::Store;

/// A store in one SQLite database file.
///
/// The table is named `entries`. It has a text column named `kind`, which
/// holds a name for the kind of the entry's change. The other columns are
/// this adapter's own choice.
///
/// Every entry comes back equal to the one appended: every kind of change,
/// every writer, text of any content, and every time exactly. A character with
/// an empty name is not the person.
///
/// No SQL text is built from an entry's values; each value goes in as a
/// parameter.
pub struct SqliteStore {
    db: Connection,
    migrated: Option<Migrated>,
}

/// A store an open or [`SqliteStore::migrate`] brought forward: the shape it held, the shape it holds
/// now, and the copy of the store as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Migrated {
    /// The shape the store held.
    pub from: u32,
    /// The shape it holds now, [`SHAPE`].
    pub to: u32,
    /// The copy of the store at shape `from`, beside it: the store's file
    /// name with `.shape-N` after it.
    pub backup: PathBuf,
}

/// One entry as the columns hold it. A null writer is the person and a null
/// doer is the person; `sub` and `sub2` hold the name of an edge, a party, a
/// sort or a done-when, and of a move.
#[derive(Default)]
struct Row {
    kind: String,
    writer: Option<String>,
    at: (i64, i64),
    task: Option<i64>,
    num: Option<i64>,
    text: Option<String>,
    by: Option<(i64, i64)>,
    sub: Option<String>,
    sub2: Option<String>,
    doer: Option<String>,
}

const MOVES: [(Move, &str); 9] = [
    (Move::Promise, "promise"),
    (Move::Decline, "decline"),
    (Move::Counter, "counter"),
    (Move::Withdraw, "withdraw"),
    (Move::Release, "release"),
    (Move::ReportDone, "report_done"),
    (Move::Accept, "accept"),
    (Move::Reject, "reject"),
    (Move::Ask, "ask"),
];

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg.to_owned())
}

fn corrupt<T>(msg: &str) -> io::Result<T> {
    Err(io::Error::new(io::ErrorKind::InvalidData, msg.to_owned()))
}

fn other(e: rusqlite::Error) -> io::Error {
    io::Error::other(e)
}

fn int(n: u64) -> io::Result<i64> {
    i64::try_from(n).map_err(|_| bad("a number over the largest i64"))
}

fn uint(n: i64) -> io::Result<u64> {
    u64::try_from(n).or_else(|_| corrupt("a negative number"))
}

fn time_to(t: SystemTime) -> io::Result<(i64, i64)> {
    let d = t
        .duration_since(UNIX_EPOCH)
        .map_err(|_| bad("before 1970"))?;
    Ok((int(d.as_secs())?, i64::from(d.subsec_nanos())))
}

fn time_from((s, n): (i64, i64)) -> io::Result<SystemTime> {
    let Ok(n) = u32::try_from(n) else {
        return corrupt("bad nanoseconds");
    };
    let d = Duration::new(uint(s)?, n);
    UNIX_EPOCH
        .checked_add(d)
        .map_or_else(|| corrupt("bad time"), Ok)
}

/// A resource time as the store keeps it: whole seconds since 1970.
fn secs_to(t: SystemTime) -> io::Result<i64> {
    let d = t
        .duration_since(UNIX_EPOCH)
        .map_err(|_| bad("before 1970"))?;
    int(d.as_secs())
}

/// A resource time as the store read it.
fn secs_from(secs: i64) -> io::Result<SystemTime> {
    UNIX_EPOCH
        .checked_add(Duration::from_secs(uint(secs)?))
        .map_or_else(|| corrupt("bad time"), Ok)
}

/// A doer in the `doer` column: none for the person, the character's name, or
/// an empty name for no doer, which no character has.
fn doer_to(d: &Doer) -> Option<String> {
    match d {
        Doer::Person => None,
        Doer::Character { model } => Some(model.clone()),
        Doer::Nobody => Some(String::new()),
    }
}

fn doer_from(d: Option<String>) -> Doer {
    match d {
        None => Doer::Person,
        Some(name) if name.is_empty() => Doer::Nobody,
        Some(model) => Doer::Character { model },
    }
}

fn done_when_to(d: DoneWhen) -> Option<String> {
    Some(String::from(match d {
        DoneWhen::Check => "check",
        DoneWhen::LargerTask => "larger_task",
        DoneWhen::Person => "person",
    }))
}

fn terms_to(r: &mut Row, t: &Terms) -> io::Result<()> {
    r.text = Some(t.what.as_str().to_owned());
    r.by = t.by.map(time_to).transpose()?;
    Ok(())
}

fn encode(e: &Entry) -> io::Result<Row> {
    let id = |t: &TaskId| int(t.number()).map(Some);
    let s = |name: &str| Some(name.to_owned());
    let writer = match &e.writer {
        Writer::Person => None,
        Writer::Character(name) => Some(name.clone()),
    };
    let mut r = Row {
        writer,
        at: time_to(e.at)?,
        ..Row::default()
    };
    let kind = match &e.change {
        // A finding is the core's own record about a task: the card it is
        // about in `task`, the part that failed in `sub`, and the note in
        // `text`, so the row comes back as it went in.
        Change::Finding { task, about, note } => {
            (r.task, r.sub, r.text) = (id(task)?, Some(about.clone()), Some(note.clone()));
            "finding"
        }
        Change::Add {
            terms,
            done_when,
            doer,
        } => {
            terms_to(&mut r, terms)?;
            r.doer = doer_to(doer);
            r.sub = done_when_to(*done_when);
            "add"
        }
        Change::Draft {
            terms,
            done_when,
            doer,
        } => {
            terms_to(&mut r, terms)?;
            r.doer = doer_to(doer);
            r.sub = done_when_to(*done_when);
            "draft"
        }
        Change::Brief { task, brief } => {
            (r.task, r.text) = (id(task)?, Some(brief.clone()));
            "brief"
        }
        Change::Needs { task, needs } => {
            (r.task, r.text) = (id(task)?, Some(needs.all().join("\n")));
            "needs"
        }
        Change::Drop { task } => {
            r.task = id(task)?;
            "drop"
        }
        Change::Retitle { task, what } => {
            (r.task, r.text) = (id(task)?, Some(what.as_str().to_owned()));
            "retitle"
        }
        Change::Link { from, kind, to } => {
            (r.task, r.num) = (id(from)?, id(to)?);
            r.sub = s(match kind {
                Edge::PartOf => "part_of",
                Edge::WaitsOn => "waits_on",
            });
            "link"
        }
        Change::Make { task, by, mv } => {
            r.task = id(task)?;
            r.sub2 = MOVES.iter().find(|p| p.0 == *mv).and_then(|p| s(p.1));
            r.sub = s(match by {
                Party::Requester => "requester",
                Party::Performer => "performer",
            });
            "make"
        }
        Change::Counter { task, offer } => {
            terms_to(&mut r, offer)?;
            r.task = id(task)?;
            "counter"
        }
        Change::ReportDone { task, result } => {
            r.task = id(task)?;
            r.text = s(result.as_str());
            "report_done"
        }
        Change::Lapse { task } => {
            r.task = id(task)?;
            "lapse"
        }
        Change::GiveTo { task, doer } => {
            (r.task, r.doer) = (id(task)?, doer_to(doer));
            "give_to"
        }
        Change::SortAs { task, sort } => {
            r.task = id(task)?;
            r.sub = s(match sort {
                Sort::NotSorted => "not_sorted",
                Sort::Concrete => "concrete",
                Sort::Abstract => "abstract",
            });
            "sort_as"
        }
        Change::OwnPriority { task, priority } => {
            (r.task, r.num) = (id(task)?, *priority);
            "own_priority"
        }
        Change::Spend { task, ms } => {
            (r.task, r.num) = (id(task)?, Some(int(*ms)?));
            "spend"
        }
        Change::Use { task, run, used } => {
            (r.task, r.sub, r.text) = (id(task)?, s(run), Some(used.to_text()));
            "use"
        }
        Change::Scripts { task, scripts } => {
            (r.task, r.text) = (id(task)?, Some(scripts.to_text()));
            "scripts"
        }
    };
    r.kind = kind.to_owned();
    Ok(r)
}

fn need<T>(v: Option<T>) -> io::Result<T> {
    v.map_or_else(|| corrupt("a column is missing"), Ok)
}

fn what(text: &str) -> io::Result<What> {
    What::new(text).or_else(|_| corrupt("a bad what"))
}

fn decode(r: Row) -> io::Result<Entry> {
    let task = || need(r.task).and_then(uint).map(TaskId::numbered);
    let num = || need(r.num);
    let terms = || -> io::Result<Terms> {
        let by = r.by.map(time_from).transpose()?;
        Ok(Terms {
            what: what(&need(r.text.clone())?)?,
            by,
        })
    };
    let sub = need(r.sub.as_deref()).unwrap_or("");
    let change = match r.kind.as_str() {
        "add" => Change::Add {
            terms: terms()?,
            done_when: match sub {
                "check" => DoneWhen::Check,
                "larger_task" => DoneWhen::LargerTask,
                "person" => DoneWhen::Person,
                _ => return corrupt("an unknown done-when"),
            },
            doer: doer_from(r.doer.clone()),
        },
        "draft" => Change::Draft {
            terms: terms()?,
            done_when: match sub {
                "check" => DoneWhen::Check,
                "larger_task" => DoneWhen::LargerTask,
                "person" => DoneWhen::Person,
                _ => return corrupt("an unknown done-when"),
            },
            doer: doer_from(r.doer.clone()),
        },
        "brief" => Change::Brief {
            task: task()?,
            brief: need(r.text.clone())?,
        },
        "needs" => Change::Needs {
            task: task()?,
            needs: {
                let text = need(r.text.clone())?;
                let lines = if text.is_empty() {
                    Vec::new()
                } else {
                    text.split('\n').map(str::to_owned).collect()
                };
                Needs::new(lines).or_else(|_| corrupt("bad needs"))?
            },
        },
        "drop" => Change::Drop { task: task()? },
        "retitle" => Change::Retitle {
            task: task()?,
            what: what(&need(r.text.clone())?)?,
        },
        "link" => Change::Link {
            from: task()?,
            kind: match sub {
                "part_of" => Edge::PartOf,
                "waits_on" => Edge::WaitsOn,
                _ => return corrupt("an unknown edge"),
            },
            to: TaskId::numbered(uint(num()?)?),
        },
        "make" => Change::Make {
            task: task()?,
            by: match sub {
                "requester" => Party::Requester,
                "performer" => Party::Performer,
                _ => return corrupt("an unknown party"),
            },
            mv: match MOVES.iter().find(|p| Some(p.1) == r.sub2.as_deref()) {
                Some(p) => p.0,
                None => return corrupt("an unknown move"),
            },
        },
        "counter" => Change::Counter {
            task: task()?,
            offer: terms()?,
        },
        "report_done" => Change::ReportDone {
            task: task()?,
            result: what(&need(r.text.clone())?)?,
        },
        "lapse" => Change::Lapse { task: task()? },
        "give_to" => Change::GiveTo {
            task: task()?,
            doer: doer_from(r.doer.clone()),
        },
        "sort_as" => Change::SortAs {
            task: task()?,
            sort: match sub {
                "not_sorted" => Sort::NotSorted,
                "concrete" => Sort::Concrete,
                "abstract" => Sort::Abstract,
                _ => return corrupt("an unknown sort"),
            },
        },
        "own_priority" => Change::OwnPriority {
            task: task()?,
            priority: r.num,
        },
        "spend" => Change::Spend {
            task: task()?,
            ms: uint(num()?)?,
        },
        "use" => Change::Use {
            task: task()?,
            run: need(r.sub.clone())?,
            used: ModelUse::from_text(&need(r.text.clone())?)
                .or_else(|_| corrupt("a bad usage"))?,
        },
        "scripts" => Change::Scripts {
            task: task()?,
            scripts: Scripts::from_text(&need(r.text.clone())?)
                .or_else(|_| corrupt("bad scripts"))?,
        },
        "finding" => Change::Finding {
            task: task()?,
            about: need(r.sub.clone())?,
            note: need(r.text.clone())?,
        },
        _ => return corrupt("an unknown kind"),
    };
    let writer = r.writer.clone().map_or(Writer::Person, Writer::Character);
    Ok(Entry {
        writer,
        at: time_from(r.at)?,
        change,
    })
}

/// A resource as the store read it, refused when a column does not fit.
fn decode_resource(
    kind: String,
    id: String,
    name: String,
    source: String,
    body: Vec<u8>,
    created_at: i64,
    updated_at: i64,
) -> io::Result<Resource> {
    let bad = |err: String| io::Error::new(io::ErrorKind::InvalidData, err);
    let kind = Kind::named(&kind).map_err(|err| bad(err.to_string()))?;
    let source = Source::named(&source).map_err(|err| bad(err.to_string()))?;
    Resource::restore(
        kind,
        &id,
        &name,
        source,
        body,
        secs_from(created_at)?,
        secs_from(updated_at)?,
    )
    .map_err(|err| bad(err.to_string()))
}

/// The newest shape the store has: the count of [`MIGRATIONS`].
pub const SHAPE: u32 = MIGRATIONS.len() as u32;

/// The shape's migrations, oldest first: the step from version `i` to
/// version `i + 1`. A new shape adds one step to the end, and an old step
/// never changes. Opening a store runs each step after the version the
/// store holds, in order, so an older store comes forward to [`SHAPE`]
/// without losing a row.
///
/// Shape 2 holds entries of the kind `use`, one for each model request, and
/// indexes the kind, since the spend views read those entries alone; a build
/// that knows only shape 1 refuses it
/// rather than meet a kind it cannot read.
///
/// Shape 3 adds the person's settings beside the entries, the model table
/// among them; a setting holds now, where an entry
/// keeps its history.
///
/// Shape 4, version 0.0.1, clears the model table and the price catalog the
/// settings keep, so each fills again from the person's settings as they
/// are: a table kept from an older build named models thread-flow no longer
/// ships.
///
/// Shape 5 adds the resources table: provider profiles and characters, each
/// with its kind, id, name, source, body, and two times. Settings stay for
/// settings; resources are records.
pub const MIGRATIONS: [&str; 5] = [
    "CREATE TABLE IF NOT EXISTS entries (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        kind TEXT NOT NULL, writer TEXT, at_s INTEGER NOT NULL, at_n INTEGER NOT NULL,
        task INTEGER, num INTEGER, text TEXT, by_s INTEGER, by_n INTEGER,
        sub TEXT, sub2 TEXT, doer TEXT)",
    "CREATE INDEX IF NOT EXISTS entries_kind ON entries (kind)",
    "CREATE TABLE IF NOT EXISTS settings (name TEXT PRIMARY KEY, body BLOB NOT NULL)",
    "DELETE FROM settings WHERE name IN ('model-table', 'model-catalog')",
    "CREATE TABLE IF NOT EXISTS resources (
        kind TEXT NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL, source TEXT NOT NULL,
        body BLOB NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL,
        PRIMARY KEY (kind, id), UNIQUE (kind, name))",
];

/// The first copy a migration keeps of the store at `path` while it holds
/// `shape`; a later copy of the same shape takes `.1`, `.2`, and so on after
/// it, so no copy is written over.
#[must_use]
pub fn backup_of(path: &Path, shape: u32) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".shape-{shape}"));
    PathBuf::from(name)
}

/// The most copies of one shape a store keeps beside it.
pub const COPIES_MOST: u32 = 1000;

/// The first name for a copy of the store at `path`, at `shape`, that no
/// file holds yet; none when [`COPIES_MOST`] copies of it are there.
fn free_copy(path: &Path, shape: u32) -> Option<PathBuf> {
    let first = backup_of(path, shape);
    std::iter::once(first.clone())
        .chain((1..COPIES_MOST).map(|n| {
            let mut name = first.as_os_str().to_owned();
            name.push(format!(".{n}"));
            PathBuf::from(name)
        }))
        .find(|candidate| !candidate.exists())
}

/// The shape the store at `db` holds, refused when it is newer than this
/// program, and how many tables it has: none for a new store.
fn held(db: &Connection) -> io::Result<(u32, i64)> {
    let held: i64 = db
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(other)?;
    let held = u32::try_from(held)
        .ok()
        .filter(|held| *held <= SHAPE)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "the store holds a shape newer than this program",
            )
        })?;
    let tables: i64 = db
        .query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get(0))
        .map_err(other)?;
    Ok((held, tables))
}

/// Brings the store at `db` to [`SHAPE`]: it reads the version SQLite keeps
/// in `user_version`, runs each migration after it in one transaction with
/// the version it reaches, and refuses a store newer than this program. A
/// store that held a table at an older shape is copied to `backup_of(path)`
/// first, whole and consistent, so a person can go back.
fn migrate(db: &mut Connection, path: &Path) -> io::Result<Option<Migrated>> {
    let (held, tables) = held(db)?;
    if held == SHAPE {
        return Ok(None);
    }
    let failed = |copy: Option<&Path>, why: String| {
        let kept = copy
            .and_then(Path::file_name)
            .map_or_else(String::new, |name| {
                format!(", and a copy of it is {}", name.to_string_lossy())
            });
        io::Error::other(format!(
            "the store could not come forward from shape {held} to shape {SHAPE}: {why}; \
it is as it was{kept}, and the next start tries again"
        ))
    };
    // A new store has no table yet, and nothing to keep a copy of.
    let backup = if tables > 0 {
        let backup = free_copy(path, held).ok_or_else(|| {
            failed(
                None,
                format!("{COPIES_MOST} copies of shape {held} are there already"),
            )
        })?;
        let target = backup
            .to_str()
            .ok_or_else(|| failed(None, String::from("its path is not text")))?;
        db.execute("VACUUM INTO ?1", [target])
            .map_err(|err| failed(None, format!("no copy could be made: {err}")))?;
        Some(backup)
    } else {
        None
    };
    let copy = backup.as_deref();
    // Every step in one transaction: the store comes forward whole, or
    // stays as it was, never at a shape in between.
    let steps = db
        .transaction()
        .map_err(|err| failed(copy, err.to_string()))?;
    for (at, step) in MIGRATIONS.iter().enumerate().skip(held as usize) {
        steps
            .execute_batch(step)
            .map_err(|err| failed(copy, format!("step {}: {err}", at + 1)))?;
    }
    steps
        .pragma_update(None, "user_version", SHAPE)
        .map_err(|err| failed(copy, err.to_string()))?;
    steps
        .commit()
        .map_err(|err| failed(copy, err.to_string()))?;
    Ok(backup.map(|backup| Migrated {
        from: held,
        to: SHAPE,
        backup,
    }))
}

impl SqliteStore {
    /// Opens the database file at `path`, and makes the file when it is
    /// absent, at [`SHAPE`]. The entries kept there before are there again,
    /// in their order. A store an older build wrote comes forward to
    /// [`SHAPE`] as it opens, after a copy of it as it was; a person who
    /// gets a new build has a store that works with no step of their own
    /// (the owner, Nov 25, 2026). [`SqliteStore::migrated`] says what the
    /// open brought forward. An error of SQLite's own comes back as an error
    /// of kind [`io::ErrorKind::Other`].
    ///
    /// # Errors
    ///
    /// When the file is not a database, the copy or a step fails, or the
    /// store holds a shape newer than this program
    /// ([`io::ErrorKind::InvalidData`]), which no step can bring back.
    pub fn open(path: &Path) -> io::Result<SqliteStore> {
        let mut db = Connection::open(path).map_err(other)?;
        let migrated = migrate(&mut db, path)?;
        Ok(SqliteStore { db, migrated })
    }

    /// What this open brought forward, when the store held an older shape
    /// with a table in it; none for a new store or one at [`SHAPE`].
    #[must_use]
    pub fn migrated(&self) -> Option<&Migrated> {
        self.migrated.as_ref()
    }

    /// Brings the store at `path` forward to [`SHAPE`], keeping a copy of it
    /// as it was first, and says what it did: none for a store already at
    /// [`SHAPE`] or a new one.
    ///
    /// # Errors
    ///
    /// When the file is not a database, the copy cannot be made, a step
    /// fails, or the store holds a shape newer than this program.
    pub fn migrate(path: &Path) -> io::Result<Option<Migrated>> {
        let mut db = Connection::open(path).map_err(other)?;
        migrate(&mut db, path)
    }

    /// The shape the store holds now, as [`SHAPE`] after [`SqliteStore::open`].
    ///
    /// # Errors
    ///
    /// When the device refuses.
    pub fn shape(&self) -> io::Result<u32> {
        self.db
            .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .map_err(other)
            .and_then(|held| {
                u32::try_from(held)
                    .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "a bad shape number"))
            })
    }
}

impl Store for SqliteStore {
    /// As [`Store::append`]. An entry this adapter cannot keep is refused
    /// with [`io::ErrorKind::InvalidInput`], and nothing is kept: one with a
    /// time before 1970, or one with a number over the largest `i64`.
    fn append(&mut self, entry: &Entry) -> io::Result<()> {
        let r = encode(entry)?;
        let (by_s, by_n) = r.by.unzip();
        self.db
            .execute(
                "INSERT INTO entries (kind, writer, at_s, at_n, task, num, text, by_s, by_n, \
                 sub, sub2, doer) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                params![
                    r.kind, r.writer, r.at.0, r.at.1, r.task, r.num, r.text, by_s, by_n, r.sub,
                    r.sub2, r.doer
                ],
            )
            .map_err(other)?;
        Ok(())
    }

    /// As [`Store::keep_setting`]. The setting replaces whatever the name
    /// held, and a name the store never held gains it.
    fn keep_setting(&mut self, name: &str, setting: &[u8]) -> io::Result<()> {
        self.db
            .execute(
                "INSERT INTO settings (name, body) VALUES (?1, ?2) \
                 ON CONFLICT(name) DO UPDATE SET body = excluded.body",
                params![name, setting],
            )
            .map_err(other)?;
        Ok(())
    }

    /// As [`Store::setting`].
    fn setting(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        let mut ask = self
            .db
            .prepare("SELECT body FROM settings WHERE name = ?1")
            .map_err(other)?;
        let mut rows = ask.query(params![name]).map_err(other)?;
        let Some(row) = rows.next().map_err(other)? else {
            return Ok(None);
        };
        let body: Vec<u8> = row.get(0).map_err(other)?;
        Ok(Some(body))
    }

    /// As [`Store::keep_resource`]. A resource this adapter cannot keep is
    /// refused with [`io::ErrorKind::InvalidInput`], and a name another
    /// resource of the same kind holds is refused.
    fn keep_resource(&mut self, resource: &Resource) -> io::Result<()> {
        resource.check()?;
        self.db
            .execute(
                "INSERT INTO resources (kind, id, name, source, body, created_at, updated_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7) \
                 ON CONFLICT(kind, id) DO UPDATE SET name = excluded.name, \
                 source = excluded.source, body = excluded.body, updated_at = excluded.updated_at",
                params![
                    resource.kind.word(),
                    resource.id,
                    resource.name,
                    resource.source.word(),
                    resource.body,
                    secs_to(resource.created_at)?,
                    secs_to(resource.updated_at)?,
                ],
            )
            .map_err(other)?;
        Ok(())
    }

    /// As [`Store::resource`].
    fn resource(&self, kind: Kind, id: &str) -> io::Result<Option<Resource>> {
        let mut ask = self
            .db
            .prepare(
                "SELECT kind, id, name, source, body, created_at, updated_at \
                 FROM resources WHERE kind = ?1 AND id = ?2",
            )
            .map_err(other)?;
        let mut rows = ask.query(params![kind.word(), id]).map_err(other)?;
        let Some(row) = rows.next().map_err(other)? else {
            return Ok(None);
        };
        decode_resource(
            row.get(0).map_err(other)?,
            row.get(1).map_err(other)?,
            row.get(2).map_err(other)?,
            row.get(3).map_err(other)?,
            row.get(4).map_err(other)?,
            row.get(5).map_err(other)?,
            row.get(6).map_err(other)?,
        )
        .map(Some)
    }

    /// As [`Store::resources`].
    fn resources(&self, kind: Kind) -> io::Result<Vec<Resource>> {
        let mut ask = self
            .db
            .prepare(
                "SELECT kind, id, name, source, body, created_at, updated_at \
                 FROM resources WHERE kind = ?1 ORDER BY name, id",
            )
            .map_err(other)?;
        let rows = ask
            .query_map(params![kind.word()], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            })
            .map_err(other)?;
        let mut all = Vec::new();
        for row in rows {
            let (kind, id, name, source, body, created_at, updated_at) = row.map_err(other)?;
            all.push(decode_resource(
                kind, id, name, source, body, created_at, updated_at,
            )?);
        }
        Ok(all)
    }

    /// As [`Store::remove_resource`].
    fn remove_resource(&mut self, kind: Kind, id: &str) -> io::Result<()> {
        self.db
            .execute(
                "DELETE FROM resources WHERE kind = ?1 AND id = ?2",
                params![kind.word(), id],
            )
            .map_err(other)?;
        Ok(())
    }

    /// As [`Store::entries`]. A row this adapter could not have written,
    /// such as one whose `kind` it does not know, fails the whole call with
    /// [`io::ErrorKind::InvalidData`].
    fn entries(&self) -> io::Result<Vec<Entry>> {
        let mut q = self
            .db
            .prepare(
                "SELECT kind, writer, at_s, at_n, task, num, text, by_s, by_n, sub, sub2, doer \
                 FROM entries ORDER BY id",
            )
            .map_err(other)?;
        let rows = q
            .query_map([], |x| {
                let by = match (x.get(7)?, x.get(8)?) {
                    (Some(s), Some(n)) => Some((s, n)),
                    _ => None,
                };
                Ok(Row {
                    kind: x.get(0)?,
                    writer: x.get(1)?,
                    at: (x.get(2)?, x.get(3)?),
                    task: x.get(4)?,
                    num: x.get(5)?,
                    text: x.get(6)?,
                    by,
                    sub: x.get(9)?,
                    sub2: x.get(10)?,
                    doer: x.get(11)?,
                })
            })
            .map_err(other)?;
        let mut all = Vec::new();
        for row in rows {
            all.push(decode(row.map_err(other)?)?);
        }
        Ok(all)
    }
}
