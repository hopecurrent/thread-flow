// SPDX-License-Identifier: LicenseRef-Proprietary
//! Answering the page: one request in, one reply out, against a store. The app
//! shell (`shell/`) hands each request of its window to [`answer`].

use std::time::SystemTime;

use crate::page::{self, SCRIPT, STYLE};
use crate::screen::{At, Decision, screen};
use thread_flow_domain::commitment::{BadWhat, Move, Party, State, Terms, What};
use thread_flow_domain::entry::{Change, Entry, Writer, apply, replay};
use thread_flow_domain::graph::{Edge, Graph, TaskId};
use thread_flow_domain::needs::asked;
use thread_flow_domain::task::{Doer, DoneWhen};
use thread_flow_ports::Store;

const CANNOT_READ: &str = "The store cannot be read.";
const CANNOT_WRITE: &str = "The store cannot be written.";
const NO_LONGER: &str = "Not written: the task no longer waits on this answer.";
const TOO_LONG: &str = "Not written: the words are over 1000 bytes.";
const NO_WORDS: &str = "Not written: the answer has no words.";

/// The content type of a page.
pub const HTML: &str = "text/html; charset=utf-8";
/// The content type of the style sheet.
pub const CSS: &str = "text/css; charset=utf-8";
/// The content type of the script.
pub const JS: &str = "text/javascript; charset=utf-8";
/// The content type of a plain line.
pub const TEXT: &str = "text/plain; charset=utf-8";

/// One request, as much of it as the screen uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// The method, such as `GET`, as sent.
    pub method: String,
    /// The target, such as `/pass/5/yes?then=/pass/7`, as sent.
    pub target: String,
    /// The value of the `Host` header, if the request has one.
    pub host: Option<String>,
    /// The value of the `Origin` header, if the request has one.
    pub origin: Option<String>,
    /// The body, as text; empty when the request has none.
    pub body: String,
}

/// One reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// The status, such as 200.
    pub status: u16,
    /// The content type: [`HTML`], [`CSS`], [`JS`], or [`TEXT`].
    pub content_type: &'static str,
    /// Where the browser goes next, on a 303.
    pub location: Option<String>,
    /// The body.
    pub body: String,
}

/// Decides the reply to one request. `here` is the page's own host, as
/// `thread-flow.localhost` or `127.0.0.1:4780`, and `now` is the time for
/// an entry.
/// The rules hold in this order, and the first that fits gives the reply.
/// A host, an origin, and a method each match as text, exactly: `get` is
/// not `GET`, and `LOCALHOST:4780` is not `localhost:4780`.
///
/// 1. **The host.** The request's host is `here`, or `localhost:` and the
///    port of `here`. Any other host, or none, gives 403, [`TEXT`],
///    `forbidden`. The store is not touched.
/// 2. **The target** splits at its first `?` into a path and a query; a
///    target with no `?` has no query.
/// 3. **`GET`** appends nothing, ever.
///    - `/page.css` gives 200, [`CSS`], [`crate::page::STYLE`].
///    - `/page.js` gives 200, [`JS`], [`crate::page::SCRIPT`].
///    - A path that [`crate::page::at`] reads as a place gives the page for
///      it: the store's entries, the graph they build
///      ([`thread_flow_domain::entry::replay`]), who asked ([`thread_flow_domain::needs::asked`]),
///      the screen ([`crate::screen::screen`]), and 200, [`HTML`],
///      [`crate::page::page`]. The query is not looked at.
///    - When the store fails: 500, [`HTML`], [`crate::page::notice`] of
///      `The store cannot be read.`
///    - When the entries do not build a graph: 500, [`HTML`], the notice
///      `The store's entries do not build the tasks: entry N does not apply.`
///      with the entry's place, counted from 0, as `N`.
///    - Any other path gives 404, [`TEXT`], `not found`. The store is not
///      touched.
/// 4. **`POST`** writes the person's answer.
///    - The request's origin is `http://` and the request's host. Any
///      other origin, or none, gives 403, [`TEXT`], `forbidden`, and the
///      store is not touched.
///    - The path names the pass on a task with an answer pending. Any
///      other path gives 404, [`TEXT`], `not found`, and the store is not
///      touched.
///    - The store's entries are read and the screen built as for `GET`,
///      with the same two 500 replies.
///    - The screen's place ([`crate::screen::Screen::at`]) is the place
///      the path names: the task still needs the person, and its need
///      still takes this answer. If not: 409, [`HTML`], the notice
///      `Not written: the task no longer waits on this answer.`, and
///      nothing is appended.
///    - *The words* are the request's body with the white space at its
///      two ends taken off ([`str::trim`]). They count for `No` and for
///      `Answer`; for `Yes` the body is not looked at. For `No` and for
///      `Answer`, words of more than
///      [`thread_flow_domain::commitment::WHAT_MAX_BYTES`] bytes give 400, [`HTML`], the
///      notice `Not written: the words are over 1000 bytes.`, and nothing
///      is appended. For `Answer`, words that are empty give 400,
///      [`HTML`], the notice `Not written: the answer has no words.`, and
///      nothing is appended.
///    - For `Answer` the changes are these, in this order. When the task's
///      commitment stands at [`thread_flow_domain::commitment::State::Requested`], a
///      [`thread_flow_domain::entry::Change::Make`] on the task by
///      [`thread_flow_domain::commitment::Party::Performer`] with
///      [`thread_flow_domain::commitment::Move::Promise`]. Then a
///      [`thread_flow_domain::entry::Change::ReportDone`] on the task, with the words
///      as its result.
///    - For `Yes` and for `No`, the first change is
///      [`thread_flow_domain::entry::Change::Make`] on the task by
///      [`thread_flow_domain::commitment::Party::Requester`]:
///      [`thread_flow_domain::commitment::Move::Accept`] for `Yes`, and
///      [`thread_flow_domain::commitment::Move::Reject`] for `No`.
///    - For `No` with words that are not empty, two more changes follow,
///      in this order. They make the words a new part of the task, asked
///      by the person of the task's doer. A [`thread_flow_domain::entry::Change::Add`]: its terms have the
///      words as their what and no time by which, the person's yes checks
///      it ([`thread_flow_domain::task::DoneWhen::Person`]), and its doer is the doer
///      of the task refined. Then a [`thread_flow_domain::entry::Change::Link`] from
///      the new task, as [`thread_flow_domain::graph::Edge::PartOf`], to the task
///      refined. The new task's name is the one the graph gives it: the
///      count of the tasks before it.
///    - Each change is applied to the graph first
///      ([`thread_flow_domain::entry::apply`]) and then appended as one entry: the
///      person as its writer, `now` as its time, and the change. The
///      changes go one after the other, in their order. A change the graph
///      refuses gives the same 409, and neither it nor a later change is
///      appended. No test can reach that refusal through the rules here;
///      it guards the store all the same. When the store fails to append:
///      500, [`HTML`], the notice `The store cannot be written.`, and no
///      later change is tried.
///    - The reply is 303, [`TEXT`], with an empty body. Its location is
///      the query's place when the query is `then=` followed by a path
///      that [`crate::page::at`] reads as a place, and `/` for any other
///      query or none.
/// 5. **Any other method** gives 405, [`TEXT`], `method not allowed`, and
///    the store is not touched.
///
/// Every reply but the 303 has no location.
pub fn answer(request: &Request, here: &str, now: SystemTime, store: &mut dyn Store) -> Reply {
    if !allowed_host(request.host.as_deref(), here) {
        return plain(403, "forbidden");
    }
    let (path, query) = request
        .target
        .split_once('?')
        .unwrap_or((request.target.as_str(), ""));
    match request.method.as_str() {
        "GET" => get(path, store),
        "POST" => post(request, path, query, now, store),
        _ => plain(405, "method not allowed"),
    }
}

/// Whether the host is the address the program listens at, or the same
/// port at `localhost`.
fn allowed_host(host: Option<&str>, here: &str) -> bool {
    let Some(host) = host else {
        return false;
    };
    if host == here {
        return true;
    }
    here.rsplit_once(':')
        .is_some_and(|(_, port)| host == format!("localhost:{port}"))
}

/// A reply in plain text.
fn plain(status: u16, body: &str) -> Reply {
    reply(status, TEXT, body, None)
}

/// A reply that shows a notice as a page.
fn notice_reply(status: u16, text: &str) -> Reply {
    reply(status, HTML, &page::notice(text), None)
}

/// The answer to a `GET`: the style sheet, the script, or a page.
fn get(path: &str, store: &dyn Store) -> Reply {
    match path {
        "/page.css" => reply(200, CSS, STYLE, None),
        "/page.js" => reply(200, JS, SCRIPT, None),
        _ => match page::at(path) {
            Some(place) => page_reply(store, place),
            None => plain(404, "not found"),
        },
    }
}

/// The page for a place, built from the store's entries.
fn page_reply(store: &dyn Store, place: At) -> Reply {
    match read(store) {
        Ok((graph, who)) => reply(200, HTML, &page::page(&screen(&graph, &who, place)), None),
        Err(failed) => failed,
    }
}

/// The graph the store's entries build, and who asked for each task. A
/// store that fails, or entries that do not build, give the 500 reply.
fn read(store: &dyn Store) -> Result<(Graph, Vec<Writer>), Reply> {
    let entries = store
        .entries()
        .map_err(|_| notice_reply(500, CANNOT_READ))?;
    let graph = replay(&entries).map_err(|(place, _)| {
        notice_reply(
            500,
            &format!("The store's entries do not build the tasks: entry {place} does not apply."),
        )
    })?;
    Ok((graph, asked(&entries)))
}

/// The answer to a `POST`: the person's yes or no, written as an entry.
fn post(
    request: &Request,
    path: &str,
    query: &str,
    now: SystemTime,
    store: &mut dyn Store,
) -> Reply {
    let host = request.host.as_deref().unwrap_or_default();
    if request.origin.as_deref() != Some(format!("http://{host}").as_str()) {
        return plain(403, "forbidden");
    }
    let Some(At::Pass {
        task,
        pending: Some(decision),
    }) = page::at(path)
    else {
        return plain(404, "not found");
    };
    let (mut graph, who) = match read(store) {
        Ok(built) => built,
        Err(failed) => return failed,
    };
    let at = At::Pass {
        task,
        pending: Some(decision),
    };
    if screen(&graph, &who, at).at != at {
        return notice_reply(409, NO_LONGER);
    }
    let changes = match changes_of(&graph, task, decision, request) {
        Ok(changes) => changes,
        Err(failed) => return failed,
    };
    match record_all(&mut graph, &changes, now, store) {
        Ok(()) => reply(303, TEXT, "", Some(location(query).as_str())),
        Err(failed) => failed,
    }
}

/// The changes the person's answer writes, in order, or the 400 reply for
/// words that do not fit.
fn changes_of(
    graph: &Graph,
    task: TaskId,
    decision: Decision,
    request: &Request,
) -> Result<Vec<Change>, Reply> {
    match decision {
        Decision::Yes => Ok(vec![make(task, Party::Requester, Move::Accept)]),
        Decision::No => no_changes(graph, task, request),
        Decision::Answer => answer_changes(graph, task, request),
    }
}

/// The changes of a no: the reject, and with words the refinement.
fn no_changes(graph: &Graph, task: TaskId, request: &Request) -> Result<Vec<Change>, Reply> {
    let mut changes = vec![make(task, Party::Requester, Move::Reject)];
    if let Some(what) = words_of(request)? {
        changes.extend(refinement(graph, task, what));
    }
    Ok(changes)
}

/// The changes of an answer to a question: the promise when the question
/// stands at requested, then the report with the words as its result.
fn answer_changes(graph: &Graph, task: TaskId, request: &Request) -> Result<Vec<Change>, Reply> {
    let result = words_of(request)?.ok_or_else(|| notice_reply(400, NO_WORDS))?;
    let requested = graph
        .task(task)
        .is_some_and(|t| t.commitment().state() == State::Requested);
    let mut changes = Vec::new();
    if requested {
        changes.push(make(task, Party::Performer, Move::Promise));
    }
    changes.push(Change::ReportDone { task, result });
    Ok(changes)
}

/// The person's words, trimmed: `None` when there are none, and the 400
/// reply when they are over the limit.
fn words_of(request: &Request) -> Result<Option<What>, Reply> {
    match What::new(request.body.trim()) {
        Ok(what) => Ok(Some(what)),
        Err(BadWhat::Empty) => Ok(None),
        Err(BadWhat::TooLong { .. }) => Err(notice_reply(400, TOO_LONG)),
    }
}

/// The change that makes a move on a task by one party.
fn make(task: TaskId, by: Party, mv: Move) -> Change {
    Change::Make { task, by, mv }
}

/// The two changes that make the words a new part of the task refined: a new
/// task for the words, asked of the doer of the task refined and checked by
/// the person's yes, then a link from it to that task as a part of it.
fn refinement(graph: &Graph, task: TaskId, what: What) -> Vec<Change> {
    let doer = graph.task(task).map_or(Doer::Person, |t| t.doer().clone());
    vec![
        Change::Add {
            terms: Terms { what, by: None },
            done_when: DoneWhen::Person,
            doer,
        },
        Change::Link {
            from: next_name(graph),
            kind: Edge::PartOf,
            to: task,
        },
    ]
}

/// The name the graph gives its next task: the count of the tasks before it.
fn next_name(graph: &Graph) -> TaskId {
    TaskId::numbered(u64::try_from(graph.ids().len()).unwrap_or(u64::MAX))
}

/// Applies each change to the graph and appends it as the person's entry, one
/// after the other. The first change that is refused or not stored gives its
/// reply, and no later change is tried.
fn record_all(
    graph: &mut Graph,
    changes: &[Change],
    now: SystemTime,
    store: &mut dyn Store,
) -> Result<(), Reply> {
    changes
        .iter()
        .try_for_each(|change| record(graph, change, now, store))
}

/// Applies the change to the graph, then appends it as the person's entry.
/// A refused change appends nothing.
fn record(
    graph: &mut Graph,
    change: &Change,
    now: SystemTime,
    store: &mut dyn Store,
) -> Result<(), Reply> {
    apply(graph, change).map_err(|_| notice_reply(409, NO_LONGER))?;
    let entry = Entry {
        writer: Writer::Person,
        at: now,
        change: change.clone(),
    };
    store
        .append(&entry)
        .map_err(|_| notice_reply(500, CANNOT_WRITE))
}

/// Where a 303 goes: the place named by `then=`, or the start.
fn location(query: &str) -> String {
    match query.strip_prefix("then=").and_then(page::at) {
        Some(place) => page::path(place),
        None => "/".to_string(),
    }
}

/// A reply with the given fields.
fn reply(status: u16, content_type: &'static str, body: &str, location: Option<&str>) -> Reply {
    Reply {
        status,
        content_type,
        location: location.map(str::to_string),
        body: body.to_string(),
    }
}
