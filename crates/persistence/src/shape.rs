// SPDX-License-Identifier: LicenseRef-Proprietary
//! The store's shape: the schema, the migrations that bring an older store
//! forward, and the copy kept before one runs. A new shape adds one step to
//! the end of [`MIGRATIONS`]; a released step never changes
//! (`specs/01-domain.md`, `TASK-store-shape`).

use std::io;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

/// A store an open or [`crate::sqlite::SqliteStore::migrate`] brought forward: the shape it held, the shape it holds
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
///
/// Shape 6 indexes the resources by kind. A knowledge base is a resource kind
/// beside the folders it covers, and listing one kind must not walk every
/// record as bases and folders grow.
///
/// Shape 7 adds the practices table: a practice's workspace, id, name, version,
/// source, and JSON body, with the two times. A practice carries definitions,
/// not data, so the table has no task, session, artifact, or entry column.
///
/// Shape 8 takes the tool `tell` out of each character that holds it. The
/// tool wrote a file and sent nothing, and it is gone; every character cloned
/// from a template held it, and a character whose tools do not read stops the
/// start (`CHAR-migration`).
pub const MIGRATIONS: [&str; 8] = [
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
    "CREATE INDEX IF NOT EXISTS resources_kind ON resources (kind)",
    "CREATE TABLE IF NOT EXISTS practices (
        workspace TEXT NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL,
        version INTEGER NOT NULL, source TEXT NOT NULL, body BLOB NOT NULL,
        created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL,
        PRIMARY KEY (workspace, id), UNIQUE (workspace, name))",
    "UPDATE resources SET body = CAST(json_set(CAST(body AS TEXT), '$.tools', json((
            SELECT json_group_array(value) FROM json_each(CAST(resources.body AS TEXT), '$.tools')
            WHERE value <> 'tell'))) AS BLOB)
        WHERE kind = 'character' AND EXISTS (
            SELECT 1 FROM json_each(CAST(resources.body AS TEXT), '$.tools') WHERE value = 'tell')",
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
        .map_err(io::Error::other)?;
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
        .map_err(io::Error::other)?;
    Ok((held, tables))
}

/// Brings the store at `db` to [`SHAPE`]: it reads the version SQLite keeps
/// in `user_version`, runs each migration after it in one transaction with
/// the version it reaches, and refuses a store newer than this program. A
/// store that held a table at an older shape is copied to `backup_of(path)`
/// first, whole and consistent, so a person can go back.
pub(crate) fn migrate(db: &mut Connection, path: &Path) -> io::Result<Option<Migrated>> {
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
