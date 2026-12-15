// SPDX-License-Identifier: LicenseRef-Proprietary
//! The local store's adapter for SQLite: one database file for the person,
//! with the entries in one table that is only added to. It reaches SQLite through the `rusqlite` crate.

use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::shape::{Migrated, migrate};
use rusqlite::types::{Type, Value};
use rusqlite::{Connection, params};

use thread_flow_domain::assignment::{ClaimTo, Role, Rule, WaitOn, WakeTo};
use thread_flow_domain::commitment::{Move, Party, Terms, What};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::{Edge, TaskId};
use thread_flow_domain::practice::{Practice, PracticeRef};
use thread_flow_domain::resource::{Kind, Resource, Source};
use thread_flow_domain::scripts::Scripts;
use thread_flow_domain::task::{Doer, DoerId, DoneWhen, Needs, Sort};
use thread_flow_domain::usage::{
    CallEnd, Caller, MicroUsd, ModelCall, ModelUse, Usage, fold, kept_from,
};
use thread_flow_ports::Store;

/// A store in one SQLite database file.
///
/// The entries' table is named `entries`. It has a text column named `kind`, which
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

fn millis_to(d: std::time::Duration) -> io::Result<i64> {
    let ms = u64::try_from(d.as_millis()).map_err(|_| bad("a next check over the largest u64"))?;
    int(ms)
}

fn millis_from(ms: i64) -> io::Result<std::time::Duration> {
    Ok(std::time::Duration::from_millis(uint(ms)?))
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

/// A draft's evidence and author in the `sub2` column the entry table already
/// has, so the sixteenth field costs no store shape step (`TASK-evidence`):
/// the evidence, a newline, and the author as JSON, or `none`.
fn encode_evidence(
    evidence: Option<&thread_flow_domain::evidence::Evidence>,
    author: Option<&DoerId>,
) -> String {
    let evidence = evidence.map_or("", thread_flow_domain::evidence::Evidence::as_str);
    let author = author.map_or_else(
        || String::from("none"),
        |one| {
            format!(
                "json:{}",
                serde_json::to_string(one).unwrap_or_else(|_| String::from("null"))
            )
        },
    );
    format!("{evidence}\n{author}")
}

/// The evidence and author the `sub2` column held. An older row wrote
/// `person` or `character:<name>`, and still reads.
fn decode_evidence(
    text: Option<&str>,
) -> (
    Option<thread_flow_domain::evidence::Evidence>,
    Option<DoerId>,
) {
    let Some(text) = text else {
        return (None, None);
    };
    let (evidence, author) = text.split_once('\n').unwrap_or((text, "none"));
    let evidence = (!evidence.is_empty())
        .then(|| thread_flow_domain::evidence::Evidence::new(evidence).ok())
        .flatten();
    let author = match author {
        "person" => Some(DoerId::Person),
        other if other.starts_with("json:") => {
            serde_json::from_str(other.trim_start_matches("json:")).ok()
        }
        other if other.starts_with("character:") => Some(DoerId::Character {
            name: other.trim_start_matches("character:").to_owned(),
            model: other.trim_start_matches("character:").to_owned(),
        }),
        _ => None,
    };
    (evidence, author)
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
            evidence,
            author,
        } => {
            terms_to(&mut r, terms)?;
            r.doer = doer_to(doer);
            r.sub = done_when_to(*done_when);
            r.sub2 = Some(encode_evidence(evidence.as_ref(), author.as_ref()));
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
        Change::Scripts { task, scripts } => {
            (r.task, r.text) = (id(task)?, Some(scripts.to_text()));
            "scripts"
        }
        Change::Practice { task, practice } => {
            (r.task, r.sub) = (id(task)?, Some(practice_to(practice)?));
            "practice"
        }
        // A gate result keeps its card, folder, sha, outcome, and the end of
        // its output apart, so a log with newlines comes back as it went in.
        Change::Gate {
            card,
            folder,
            sha,
            outcome,
            log_tail,
        } => {
            (r.task, r.sub, r.sub2) = (id(card)?, s(folder), s(sha));
            r.num = Some(if outcome.is_green() { 0 } else { 1 });
            r.text = s(log_tail);
            "gate"
        }
        Change::Merge {
            card,
            folder,
            branch,
            sha,
        } => {
            (r.task, r.sub, r.sub2, r.text) = (id(card)?, s(folder), s(branch), s(sha));
            "merge"
        }
        Change::Assign {
            card,
            doer,
            role,
            rule,
        } => {
            (r.task, r.doer) = (id(card)?, doer_to(doer));
            (r.sub, r.text) = (s(role.as_str()), s(rule.as_str()));
            "assign"
        }
        Change::Block { card, rule } => {
            (r.task, r.text) = (id(card)?, s(rule.as_str()));
            "block"
        }
        Change::Claim { card, to } => {
            (r.task, r.sub) = (id(card)?, s(to.as_str()));
            "claim"
        }
        Change::Wait {
            card,
            on,
            deadline,
            next_check,
        } => {
            r.task = id(card)?;
            let (kind, name) = match on {
                WaitOn::Work { run } => ("work", run),
                WaitOn::Person { who } => ("person", who),
                WaitOn::World { what } => ("world", what),
            };
            (r.sub, r.text) = (s(kind), s(name));
            r.by = deadline.map(time_to).transpose()?;
            r.num = next_check.map(millis_to).transpose()?;
            "wait"
        }
        Change::Wake { card, to } => {
            (r.task, r.sub) = (id(card)?, s(to.as_str()));
            "wake"
        }
        Change::Finish { card } => {
            r.task = id(card)?;
            "finish"
        }
        Change::Fail { card } => {
            r.task = id(card)?;
            "fail"
        }
        Change::Release { card } => {
            r.task = id(card)?;
            "release"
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
        "draft" => {
            let (evidence, author) = decode_evidence(r.sub2.as_deref());
            Change::Draft {
                terms: terms()?,
                done_when: match sub {
                    "check" => DoneWhen::Check,
                    "larger_task" => DoneWhen::LargerTask,
                    "person" => DoneWhen::Person,
                    _ => return corrupt("an unknown done-when"),
                },
                doer: doer_from(r.doer.clone()),
                evidence,
                author,
            }
        }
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
        "scripts" => Change::Scripts {
            task: task()?,
            scripts: Scripts::from_text(&need(r.text.clone())?)
                .or_else(|_| corrupt("bad scripts"))?,
        },
        "practice" => Change::Practice {
            task: task()?,
            practice: practice_from(&need(r.sub.clone())?)?,
        },
        "gate" => Change::Gate {
            card: task()?,
            folder: need(r.sub.clone())?,
            sha: need(r.sub2.clone())?,
            outcome: match num()? {
                0 => thread_flow_domain::entry::GateOutcome::Green,
                1 => thread_flow_domain::entry::GateOutcome::Red,
                _ => return corrupt("an unknown gate outcome"),
            },
            log_tail: r.text.clone().unwrap_or_default(),
        },
        "merge" => Change::Merge {
            card: task()?,
            folder: need(r.sub.clone())?,
            branch: need(r.sub2.clone())?,
            sha: need(r.text.clone())?,
        },
        "assign" => Change::Assign {
            card: task()?,
            doer: doer_from(r.doer.clone()),
            role: Role::named(sub)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "an unknown role"))?,
            rule: Rule::new(need(r.text.clone())?)
                .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err.to_string()))?,
        },
        "block" => Change::Block {
            card: task()?,
            rule: need(r.text.clone()).and_then(|text| {
                Rule::new(text).map_err(|_| io::Error::other("a bad blocked rule"))
            })?,
        },
        "claim" => Change::Claim {
            card: task()?,
            to: ClaimTo::named(sub).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "an unknown claim step")
            })?,
        },
        "wait" => Change::Wait {
            card: task()?,
            on: match sub {
                "work" => WaitOn::Work {
                    run: need(r.text.clone())?,
                },
                "person" => WaitOn::Person {
                    who: need(r.text.clone())?,
                },
                "world" => WaitOn::World {
                    what: need(r.text.clone())?,
                },
                _ => return corrupt("an unknown wait"),
            },
            deadline: r.by.map(time_from).transpose()?,
            next_check: r.num.map(millis_from).transpose()?,
        },
        "wake" => Change::Wake {
            card: task()?,
            to: WakeTo::named(sub)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "an unknown waking"))?,
        },
        "finish" => Change::Finish { card: task()? },
        "fail" => Change::Fail { card: task()? },
        "release" => Change::Release { card: task()? },
        _ => return corrupt("an unknown kind"),
    };
    let writer = r.writer.clone().map_or(Writer::Person, Writer::Character);
    Ok(Entry {
        writer,
        at: time_from(r.at)?,
        change,
    })
}

/// A practice and routine version as the `sub` column holds it.
fn practice_to(practice: &PracticeRef) -> io::Result<String> {
    serde_json::to_string(practice)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err.to_string()))
}

/// A practice and routine version as the store read it.
fn practice_from(text: &str) -> io::Result<PracticeRef> {
    serde_json::from_str(text)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err.to_string()))
}

/// The columns of one row, read as values so a decoder can name the column
/// that does not fit.
fn row_values(row: &rusqlite::Row<'_>, count: usize) -> rusqlite::Result<Vec<Value>> {
    let mut values = Vec::with_capacity(count);
    for at in 0..count {
        values.push(row.get(at)?);
    }
    Ok(values)
}

fn text(value: Value, what: &str) -> io::Result<String> {
    match value {
        Value::Text(text) => Ok(text),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{what} is not text"),
        )),
    }
}

fn integer(value: Value, what: &str) -> io::Result<i64> {
    match value {
        Value::Integer(number) => Ok(number),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{what} is not an integer"),
        )),
    }
}

fn blob(value: Value, what: &str) -> io::Result<Vec<u8>> {
    match value {
        Value::Blob(bytes) => Ok(bytes),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{what} is not bytes"),
        )),
    }
}

fn conversion(err: io::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, Type::Blob, Box::new(err))
}

/// A practice as one row holds it, refused when a column does not fit.
fn decode_practice_row(row: &rusqlite::Row<'_>) -> io::Result<Practice> {
    let values: [Value; 8] = row_values(row, 8).map_err(other)?.try_into().map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "a practice row has the wrong number of columns",
        )
    })?;
    let [
        workspace,
        id,
        name,
        version,
        source,
        body,
        created_at,
        updated_at,
    ] = values;
    let bad = |err: String| io::Error::new(io::ErrorKind::InvalidData, err);
    let workspace = text(workspace, "a practice workspace")?;
    let id = text(id, "a practice id")?;
    let name = text(name, "a practice name")?;
    let version = u32::try_from(integer(version, "a practice version")?)
        .map_err(|_| bad(String::from("a bad practice version")))?;
    let source =
        Source::named(&text(source, "a practice source")?).map_err(|err| bad(err.to_string()))?;
    let body = String::from_utf8(blob(body, "a practice body")?)
        .map_err(|_| bad(String::from("a practice body is not text")))?;
    let mut practice = Practice::from_json(&body).map_err(|err| bad(err.to_string()))?;
    if practice.workspace != workspace
        || practice.id != id
        || practice.name != name
        || practice.version != version
        || practice.source != source
    {
        return Err(bad(String::from("a practice row does not match its body")));
    }
    practice.created_at = secs_from(integer(created_at, "a practice creation time")?)?;
    practice.updated_at = secs_from(integer(updated_at, "a practice update time")?)?;
    practice.check().map_err(|err| bad(err.to_string()))?;
    Ok(practice)
}

/// A resource as one row holds it, refused when a column does not fit.
fn decode_resource_row(row: &rusqlite::Row<'_>) -> io::Result<Resource> {
    let values: [Value; 7] = row_values(row, 7).map_err(other)?.try_into().map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "a resource row has the wrong number of columns",
        )
    })?;
    let [kind, id, name, source, body, created_at, updated_at] = values;
    decode_resource(
        text(kind, "a resource kind")?,
        text(id, "a resource id")?,
        text(name, "a resource name")?,
        text(source, "a resource source")?,
        blob(body, "a resource body")?,
        integer(created_at, "a resource creation time")?,
        integer(updated_at, "a resource update time")?,
    )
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

/// The columns of `model_calls`, in the order [`insert_call`] writes and
/// [`decode_call`] reads them.
const CALL_COLUMNS: &str = "at_s, at_n, caller, name, card, character, record, model, \
     served_by, tier, requests, ms, input_tokens, output_tokens, cached_input_tokens, \
     reasoning_tokens, cost_micro_usd, estimated_micro_usd, unpriced, ended";

fn insert_call(db: &Connection, call: &ModelCall) -> io::Result<()> {
    let (s, n) = time_to(call.at)?;
    let (caller, name, card, character, record) = match &call.caller {
        Caller::Run {
            run,
            card,
            character,
        } => {
            let card = card.map(|card| int(card.number())).transpose()?;
            ("run", Some(run), card, character.as_ref(), None)
        }
        Caller::Weave { weave, record } => ("weave", Some(weave), None, None, Some(record)),
        Caller::Day => ("day", None, None, None, None),
    };
    let used = &call.used;
    let u = &used.usage;
    db.execute(
        &format!(
            "INSERT INTO model_calls ({CALL_COLUMNS}) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20)"
        ),
        params![
            s,
            n,
            caller,
            name,
            card,
            character,
            record,
            used.model,
            used.served_by,
            used.tier,
            int(u.requests)?,
            int(u.ms)?,
            int(u.input_tokens)?,
            int(u.output_tokens)?,
            int(u.cached_input_tokens)?,
            int(u.reasoning_tokens)?,
            int(u.cost.micros())?,
            int(u.estimated.micros())?,
            int(u.unpriced)?,
            call.ended.word(),
        ],
    )
    .map_err(other)?;
    Ok(())
}

/// The calls the condition `chosen` picks by the number `secs`, in the order
/// of their times.
fn select_calls(db: &Connection, chosen: &str, secs: i64) -> io::Result<Vec<ModelCall>> {
    let mut ask = db
        .prepare(&format!(
            "SELECT {CALL_COLUMNS} FROM model_calls WHERE {chosen} ORDER BY at_s, at_n, id"
        ))
        .map_err(other)?;
    let mut rows = ask.query([secs]).map_err(other)?;
    let mut all = Vec::new();
    while let Some(row) = rows.next().map_err(other)? {
        all.push(decode_call(row)?);
    }
    Ok(all)
}

/// A call as one row holds it, refused when a column does not fit.
fn decode_call(row: &rusqlite::Row<'_>) -> io::Result<ModelCall> {
    let words = |at: usize| row.get::<_, Option<String>>(at).map_err(other);
    let count = |at: usize| row.get::<_, i64>(at).map_err(other).and_then(uint);
    let caller = match need(words(2)?)?.as_str() {
        "run" => Caller::Run {
            run: need(words(3)?)?,
            card: row
                .get::<_, Option<i64>>(4)
                .map_err(other)?
                .map(|card| uint(card).map(TaskId::numbered))
                .transpose()?,
            character: words(5)?,
        },
        "weave" => Caller::Weave {
            weave: need(words(3)?)?,
            record: need(words(6)?)?,
        },
        "day" => Caller::Day,
        _ => return corrupt("an unknown caller"),
    };
    let ended = need(words(19)?)?;
    let Some(ended) = CallEnd::ALL.into_iter().find(|end| end.word() == ended) else {
        return corrupt("an unknown end of a call");
    };
    Ok(ModelCall {
        at: time_from((row.get(0).map_err(other)?, row.get(1).map_err(other)?))?,
        caller,
        used: ModelUse {
            model: need(words(7)?)?,
            served_by: words(8)?,
            tier: words(9)?,
            usage: Usage {
                requests: count(10)?,
                ms: count(11)?,
                input_tokens: count(12)?,
                output_tokens: count(13)?,
                cached_input_tokens: count(14)?,
                reasoning_tokens: count(15)?,
                cost: MicroUsd::new(count(16)?),
                estimated: MicroUsd::new(count(17)?),
                unpriced: count(18)?,
            },
        },
        ended,
    })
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

    /// As [`Store::keep_call`]. A call this adapter cannot keep is refused as
    /// an entry is.
    fn keep_call(&mut self, call: &ModelCall) -> io::Result<()> {
        let (from, _) = time_to(kept_from(call.at))?;
        let write = self.db.transaction().map_err(other)?;
        insert_call(&write, call)?;
        // The days already folded are read again only when a day is to fold,
        // which is once a day: a late call then joins its day's total.
        let unfolded: bool = write
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM model_calls WHERE at_s < ?1 AND caller <> 'day')",
                [from],
                |row| row.get(0),
            )
            .map_err(other)?;
        if unfolded {
            let old = select_calls(&write, "at_s < ?1", from)?;
            write
                .execute("DELETE FROM model_calls WHERE at_s < ?1", [from])
                .map_err(other)?;
            for total in fold(&old) {
                insert_call(&write, &total)?;
            }
        }
        write.commit().map_err(other)
    }

    /// As [`Store::calls`].
    fn calls(&self, since: SystemTime) -> io::Result<Vec<ModelCall>> {
        // The column holds whole seconds, so the first second is read whole.
        let (secs, _) = time_to(since)?;
        let mut all = select_calls(&self.db, "at_s >= ?1", secs)?;
        all.retain(|call| call.at >= since);
        Ok(all)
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
        decode_resource_row(row).map(Some)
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
                decode_resource_row(row).map_err(conversion)
            })
            .map_err(other)?;
        let mut all = Vec::new();
        for row in rows {
            all.push(row.map_err(other)?);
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

    /// As [`Store::keep_practice`]. A practice this adapter cannot keep is
    /// refused with [`io::ErrorKind::InvalidInput`], and a name another
    /// practice in the workspace holds is refused.
    fn keep_practice(&mut self, practice: &Practice) -> io::Result<()> {
        practice.check()?;
        let mut kept = practice.clone();
        if let Some((created_at, _)) = self
            .db
            .query_row(
                "SELECT created_at, updated_at FROM practices WHERE workspace = ?1 AND id = ?2",
                params![practice.workspace, practice.id],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            )
            .map(Some)
            .or_else(|err| match err {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                other => Err(other),
            })
            .map_err(other)?
        {
            kept.created_at = secs_from(created_at)?;
        }
        let taken: bool = self
            .db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM practices WHERE workspace = ?1 AND name = ?2 AND id <> ?3)",
                params![kept.workspace, kept.name, kept.id],
                |row| row.get(0),
            )
            .map_err(other)?;
        if taken {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "a practice in this workspace already has that name",
            ));
        }
        let body = kept.to_json()?;
        self.db
            .execute(
                "INSERT INTO practices (workspace, id, name, version, source, body, created_at, updated_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8) \
                 ON CONFLICT(workspace, id) DO UPDATE SET name = excluded.name, \
                 version = excluded.version, source = excluded.source, body = excluded.body, \
                 updated_at = excluded.updated_at",
                params![
                    kept.workspace,
                    kept.id,
                    kept.name,
                    kept.version,
                    kept.source.word(),
                    body.into_bytes(),
                    secs_to(kept.created_at)?,
                    secs_to(kept.updated_at)?,
                ],
            )
            .map_err(other)?;
        Ok(())
    }

    /// As [`Store::practice`].
    fn practice(&self, workspace: &str, id: &str) -> io::Result<Option<Practice>> {
        let mut ask = self
            .db
            .prepare(
                "SELECT workspace, id, name, version, source, body, created_at, updated_at \
                 FROM practices WHERE workspace = ?1 AND id = ?2",
            )
            .map_err(other)?;
        let mut rows = ask.query(params![workspace, id]).map_err(other)?;
        let Some(row) = rows.next().map_err(other)? else {
            return Ok(None);
        };
        decode_practice_row(row).map(Some)
    }

    /// As [`Store::practices`].
    fn practices(&self, workspace: &str) -> io::Result<Vec<Practice>> {
        let mut ask = self
            .db
            .prepare(
                "SELECT workspace, id, name, version, source, body, created_at, updated_at \
                 FROM practices WHERE workspace = ?1 ORDER BY name, id",
            )
            .map_err(other)?;
        let rows = ask
            .query_map(params![workspace], |row| {
                decode_practice_row(row).map_err(conversion)
            })
            .map_err(other)?;
        let mut all = Vec::new();
        for row in rows {
            all.push(row.map_err(other)?);
        }
        Ok(all)
    }

    /// As [`Store::remove_practice`].
    fn remove_practice(&mut self, workspace: &str, id: &str) -> io::Result<()> {
        self.db
            .execute(
                "DELETE FROM practices WHERE workspace = ?1 AND id = ?2",
                params![workspace, id],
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
