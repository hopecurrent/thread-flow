// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Answering the browser: reading a request's head, deciding the reply against a
//! store, and writing the reply's bytes.

use std::io;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use thread_flow_domain::commitment::{Move, Party, Terms, What};
use thread_flow_domain::entry::{Change, Entry, Writer, replay};
use thread_flow_domain::graph::{Edge, TaskId};
use thread_flow_domain::task::{Doer, DoneWhen};
use thread_flow_persistence::{MemoryStore, Request as StoreRequest};
use thread_flow_ports::Store;
use thread_flow_server::page::{SCRIPT, STYLE, notice, page};
use thread_flow_server::screen::{At, Decision, screen};
use thread_flow_server::serve::{CSS, HTML, JS, Reply, Request, TEXT, answer};

use thread_flow_domain::needs as work;

const HERE: &str = "127.0.0.1:4780";
const ORIGIN: &str = "http://127.0.0.1:4780";
const NO_LONGER: &str = "Not written: the task no longer waits on this answer.";
const CANNOT_READ: &str = "The store cannot be read.";
const CANNOT_WRITE: &str = "The store cannot be written.";

fn now() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_234_567)
}

fn id(n: u64) -> TaskId {
    TaskId::numbered(n)
}

fn what(text: &str) -> What {
    What::new(text).expect("a short what")
}

fn terms(text: &str) -> Terms {
    Terms {
        what: what(text),
        by: None,
    }
}

fn character() -> Writer {
    Writer::Character("haiku".to_string())
}

fn haiku() -> Doer {
    Doer::Character {
        model: "haiku".to_string(),
    }
}

fn entry(writer: Writer, change: Change) -> Entry {
    Entry {
        writer,
        at: UNIX_EPOCH,
        change,
    }
}

fn add(text: &str, doer: Doer) -> Change {
    Change::Add {
        terms: terms(text),
        done_when: DoneWhen::Person,
        doer,
    }
}

fn make(task: u64, by: Party, mv: Move) -> Change {
    Change::Make {
        task: id(task),
        by,
        mv,
    }
}

fn done(task: u64) -> Change {
    Change::ReportDone {
        task: id(task),
        result: what("the result"),
    }
}

fn store_of(entries: &[Entry]) -> MemoryStore {
    let mut store = MemoryStore::new();
    entries.iter().for_each(|e| {
        store.append(e).expect("the fake keeps it");
    });
    store
}

/// Task 0 is done by a character, reported done, and waits on the person's yes.
fn accept_entries() -> Vec<Entry> {
    vec![
        entry(Writer::Person, add("paint the fence", haiku())),
        entry(character(), make(0, Party::Performer, Move::Promise)),
        entry(character(), done(0)),
    ]
}

/// Task 0 was asked for by the person, and the character offered other terms.
fn counter_entries() -> Vec<Entry> {
    vec![
        entry(Writer::Person, add("paint the fence", haiku())),
        entry(
            character(),
            Change::Counter {
                task: id(0),
                offer: terms("paint half the fence"),
            },
        ),
    ]
}

/// Task 0 is the person's own, so the person owes its answer.
fn answer_entries() -> Vec<Entry> {
    vec![entry(Writer::Person, add("pick a colour", Doer::Person))]
}

/// Tasks 0 and 1 both wait on the person's yes.
fn two_accept_entries() -> Vec<Entry> {
    let mut entries = accept_entries();
    entries.extend([
        entry(Writer::Person, add("mend the gate", haiku())),
        entry(character(), make(1, Party::Performer, Move::Promise)),
        entry(character(), done(1)),
    ]);
    entries
}

/// A store that holds entries but cannot be read.
struct Unreadable(MemoryStore);

impl Store for Unreadable {
    fn append(&mut self, entry: &Entry) -> io::Result<()> {
        self.0.append(entry)
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        Err(io::Error::other("cannot read"))
    }
}

/// A store that can be read but takes no new entry.
struct Unwritable(MemoryStore);

impl Store for Unwritable {
    fn append(&mut self, _entry: &Entry) -> io::Result<()> {
        Err(io::Error::other("cannot write"))
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        self.0.entries()
    }
}

/// A store that takes `ok` entries and fails every append after them. It
/// counts the appends it was asked for, failed ones too.
struct FailsAfter {
    inner: MemoryStore,
    ok: usize,
    tried: usize,
}

impl Store for FailsAfter {
    fn append(&mut self, entry: &Entry) -> io::Result<()> {
        self.tried += 1;
        if self.tried > self.ok {
            return Err(io::Error::other("cannot write"));
        }
        self.inner.append(entry)
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        self.inner.entries()
    }
}

fn fails_after(entries: &[Entry], ok: usize) -> FailsAfter {
    FailsAfter {
        inner: store_of(entries),
        ok,
        tried: 0,
    }
}

fn unreadable(entries: &[Entry]) -> Unreadable {
    Unreadable(store_of(entries))
}

fn unwritable(entries: &[Entry]) -> Unwritable {
    Unwritable(store_of(entries))
}

fn request(method: &str, target: &str, host: Option<&str>, origin: Option<&str>) -> Request {
    Request {
        method: method.to_string(),
        target: target.to_string(),
        host: host.map(str::to_string),
        origin: origin.map(str::to_string),
        body: String::new(),
    }
}

fn with_body(mut req: Request, body: &str) -> Request {
    req.body = body.to_string();
    req
}

fn get(target: &str) -> Request {
    request("GET", target, Some(HERE), None)
}

fn post(target: &str) -> Request {
    request("POST", target, Some(HERE), Some(ORIGIN))
}

fn ask(req: &Request, store: &mut dyn Store) -> Reply {
    answer(req, HERE, now(), store)
}

fn reply(status: u16, content_type: &'static str, body: &str, location: Option<&str>) -> Reply {
    Reply {
        status,
        content_type,
        location: location.map(str::to_string),
        body: body.to_string(),
    }
}

fn forbidden() -> Reply {
    reply(403, TEXT, "forbidden", None)
}

fn not_found() -> Reply {
    reply(404, TEXT, "not found", None)
}

fn conflict() -> Reply {
    reply(409, HTML, &notice(NO_LONGER), None)
}

fn page_at(entries: &[Entry], at: At) -> String {
    let graph = replay(entries).expect("the entries build");
    page(&screen(&graph, &work::asked(entries), at))
}

fn pass(task: u64, pending: Option<Decision>) -> At {
    At::Pass {
        task: id(task),
        pending,
    }
}

fn appends(store: &MemoryStore) -> Vec<StoreRequest> {
    store
        .requests()
        .into_iter()
        .filter(|r| matches!(r, StoreRequest::Append(_)))
        .collect()
}

fn written(task: u64, mv: Move) -> StoreRequest {
    StoreRequest::Append(Entry {
        writer: Writer::Person,
        at: now(),
        change: make(task, Party::Requester, mv),
    })
}

// Rule 1: the host.

#[test]
fn a_request_at_the_listening_address_is_let_in() {
    let mut store = MemoryStore::new();
    assert_eq!(ask(&get("/page.css"), &mut store).status, 200);
}

#[test]
fn a_request_at_localhost_with_the_same_port_is_let_in() {
    let mut store = MemoryStore::new();
    let req = request("GET", "/page.css", Some("localhost:4780"), None);
    assert_eq!(ask(&req, &mut store).status, 200);
}

#[test]
fn a_request_at_localhost_with_another_port_is_forbidden() {
    let mut store = MemoryStore::new();
    let req = request("GET", "/page.css", Some("localhost:4781"), None);
    assert_eq!(ask(&req, &mut store), forbidden());
}

#[test]
fn a_request_at_localhost_with_no_port_is_forbidden() {
    let mut store = MemoryStore::new();
    let req = request("GET", "/page.css", Some("localhost"), None);
    assert_eq!(ask(&req, &mut store), forbidden());
}

#[test]
fn a_request_at_the_address_with_another_port_is_forbidden() {
    let mut store = MemoryStore::new();
    let req = request("GET", "/page.css", Some("127.0.0.1:4781"), None);
    assert_eq!(ask(&req, &mut store), forbidden());
}

/// A request whose `Host` is not `127.0.0.1:PORT` or `localhost:PORT` is refused
/// (`PROG-guard`).
#[test]
fn a_request_at_another_name_is_forbidden() {
    let mut store = MemoryStore::new();
    let req = request("GET", "/page.css", Some("example.com:4780"), None);
    assert_eq!(ask(&req, &mut store), forbidden());
}

#[test]
fn a_request_with_no_host_is_forbidden() {
    let mut store = MemoryStore::new();
    let req = request("GET", "/page.css", None, None);
    assert_eq!(ask(&req, &mut store), forbidden());
}

#[test]
fn the_host_is_judged_against_the_address_the_program_listens_at() {
    let mut store = MemoryStore::new();
    let here = "127.0.0.1:9000";
    let req = request("GET", "/page.css", Some("127.0.0.1:9000"), None);
    assert_eq!(answer(&req, here, now(), &mut store).status, 200);
    let req = request("GET", "/page.css", Some("localhost:9000"), None);
    assert_eq!(answer(&req, here, now(), &mut store).status, 200);
    assert_eq!(
        answer(&get("/page.css"), here, now(), &mut store),
        forbidden()
    );
}

#[test]
fn a_forbidden_host_does_not_touch_the_store() {
    let mut store = store_of(&accept_entries());
    let before = store.requests();
    let req = request("GET", "/", Some("example.com"), None);
    ask(&req, &mut store);
    assert_eq!(store.requests(), before);
}

#[test]
fn a_wrong_host_wins_over_a_post_that_is_otherwise_good() {
    let mut store = store_of(&accept_entries());
    let before = store.requests();
    let req = request("POST", "/pass/0/yes", Some("example.com"), Some(ORIGIN));
    assert_eq!(ask(&req, &mut store), forbidden());
    assert_eq!(store.requests(), before);
}

#[test]
fn a_wrong_host_wins_over_any_other_method() {
    let mut store = MemoryStore::new();
    let req = request("DELETE", "/", Some("example.com"), None);
    assert_eq!(ask(&req, &mut store), forbidden());
}

#[test]
fn a_wrong_host_wins_over_a_path_that_is_not_found() {
    let mut store = MemoryStore::new();
    let req = request("GET", "/nowhere", None, None);
    assert_eq!(ask(&req, &mut store), forbidden());
}

// Rule 3: GET.

#[test]
fn the_style_sheet_is_served() {
    let mut store = MemoryStore::new();
    assert_eq!(
        ask(&get("/page.css"), &mut store),
        reply(200, CSS, STYLE, None)
    );
}

#[test]
fn the_script_is_served() {
    let mut store = MemoryStore::new();
    assert_eq!(
        ask(&get("/page.js"), &mut store),
        reply(200, JS, SCRIPT, None)
    );
}

#[test]
fn the_style_sheet_and_the_script_do_not_touch_the_store() {
    let mut store = store_of(&accept_entries());
    let before = store.requests();
    ask(&get("/page.css"), &mut store);
    ask(&get("/page.js"), &mut store);
    assert_eq!(store.requests(), before);
}

#[test]
fn the_style_sheet_and_the_script_are_served_when_the_store_fails() {
    let mut store = unreadable(&[]);
    assert_eq!(ask(&get("/page.css"), &mut store).status, 200);
    assert_eq!(ask(&get("/page.js"), &mut store).status, 200);
}

#[test]
fn a_query_on_the_style_sheet_and_the_script_is_not_looked_at() {
    let mut store = MemoryStore::new();
    assert_eq!(ask(&get("/page.css?v=2"), &mut store).body, STYLE);
    assert_eq!(ask(&get("/page.js?v=2"), &mut store).body, SCRIPT);
}

#[test]
fn the_start_gives_the_page_for_the_entries() {
    let entries = accept_entries();
    let mut store = store_of(&entries);
    assert_eq!(
        ask(&get("/"), &mut store),
        reply(200, HTML, &page_at(&entries, At::Start), None)
    );
}

#[test]
fn the_start_of_an_empty_store_gives_the_empty_page() {
    let mut store = MemoryStore::new();
    assert_eq!(
        ask(&get("/"), &mut store),
        reply(200, HTML, &page_at(&[], At::Start), None)
    );
}

#[test]
fn a_pass_path_gives_the_page_for_that_place() {
    let entries = two_accept_entries();
    let mut store = store_of(&entries);
    assert_eq!(
        ask(&get("/pass/1"), &mut store),
        reply(200, HTML, &page_at(&entries, pass(1, None)), None)
    );
}

#[test]
fn a_pass_path_with_a_pending_answer_gives_the_page_for_that_place() {
    let entries = accept_entries();
    let mut store = store_of(&entries);
    let yes = pass(0, Some(Decision::Yes));
    assert_eq!(
        ask(&get("/pass/0/yes"), &mut store).body,
        page_at(&entries, yes)
    );
    let no = pass(0, Some(Decision::No));
    assert_eq!(
        ask(&get("/pass/0/no"), &mut store).body,
        page_at(&entries, no)
    );
}

#[test]
fn a_levels_path_gives_the_page_for_that_place() {
    let entries = accept_entries();
    let mut store = store_of(&entries);
    let at = At::Levels { task: id(0) };
    assert_eq!(
        ask(&get("/levels/0"), &mut store),
        reply(200, HTML, &page_at(&entries, at), None)
    );
}

#[test]
fn a_page_names_the_text_of_a_task() {
    let mut store = store_of(&accept_entries());
    assert!(ask(&get("/"), &mut store).body.contains("paint the fence"));
}

#[test]
fn the_query_on_a_page_is_not_looked_at() {
    let entries = accept_entries();
    let mut store = store_of(&entries);
    let plain = ask(&get("/pass/0"), &mut store);
    assert_eq!(ask(&get("/pass/0?then=/pass/7"), &mut store), plain);
    assert_eq!(ask(&get("/pass/0?"), &mut store), plain);
    assert_eq!(ask(&get("/pass/0?x=1?y=2"), &mut store), plain);
}

#[test]
fn a_page_reads_the_entries_once_and_appends_nothing() {
    let mut store = store_of(&accept_entries());
    let before = store.requests().len();
    ask(&get("/pass/0"), &mut store);
    assert_eq!(store.requests()[before..], [StoreRequest::Entries]);
}

#[test]
fn a_get_never_appends_whatever_the_path() {
    let mut store = store_of(&accept_entries());
    let before = appends(&store);
    let paths = [
        "/",
        "/pass/0",
        "/pass/0/yes",
        "/pass/0/no",
        "/levels/0",
        "/page.css",
        "/page.js",
        "/nowhere",
        "/pass/0/yes?then=/pass/0",
    ];
    paths.into_iter().for_each(|path| {
        ask(&get(path), &mut store);
    });
    assert_eq!(appends(&store), before);
}

#[test]
fn a_path_that_is_not_a_place_is_not_found() {
    let paths = [
        "/nowhere",
        "/pass/05",
        "/pass/+5",
        "/pass/5/",
        "/page.css/",
        "/pass",
        "",
        "/Page.css",
    ];
    paths.into_iter().for_each(|path| {
        let mut store = MemoryStore::new();
        assert_eq!(ask(&get(path), &mut store), not_found(), "{path}");
    });
}

#[test]
fn a_path_that_is_not_found_does_not_touch_the_store() {
    let mut store = store_of(&accept_entries());
    let before = store.requests();
    ask(&get("/nowhere"), &mut store);
    assert_eq!(store.requests(), before);
}

#[test]
fn a_page_for_a_store_that_fails_is_a_500_notice() {
    let mut store = unreadable(&[]);
    assert_eq!(
        ask(&get("/"), &mut store),
        reply(500, HTML, &notice(CANNOT_READ), None)
    );
}

#[test]
fn a_page_for_entries_that_do_not_build_names_the_entry_that_fails() {
    let entries = vec![
        entry(Writer::Person, add("fine", Doer::Person)),
        entry(Writer::Person, Change::Lapse { task: id(9) }),
    ];
    let mut store = store_of(&entries);
    let text = "The store's entries do not build the tasks: entry 1 does not apply.";
    assert_eq!(
        ask(&get("/"), &mut store),
        reply(500, HTML, &notice(text), None)
    );
}

#[test]
fn the_entry_that_does_not_apply_is_counted_from_zero() {
    let entries = vec![entry(Writer::Person, Change::Lapse { task: id(0) })];
    let mut store = store_of(&entries);
    let text = "The store's entries do not build the tasks: entry 0 does not apply.";
    assert_eq!(
        ask(&get("/pass/0"), &mut store),
        reply(500, HTML, &notice(text), None)
    );
}

// Rule 4: POST.

#[test]
fn a_yes_on_a_reported_task_reads_then_appends_an_accept_by_the_requester() {
    let mut store = store_of(&accept_entries());
    let before = store.requests().len();
    ask(&post("/pass/0/yes"), &mut store);
    assert_eq!(
        store.requests()[before..],
        [StoreRequest::Entries, written(0, Move::Accept)]
    );
}

#[test]
fn a_no_on_a_reported_task_appends_a_reject_by_the_requester() {
    let mut store = store_of(&accept_entries());
    let before = store.requests().len();
    ask(&post("/pass/0/no"), &mut store);
    assert_eq!(
        store.requests()[before..],
        [StoreRequest::Entries, written(0, Move::Reject)]
    );
}

#[test]
fn a_yes_on_a_countered_task_appends_an_accept() {
    let mut store = store_of(&counter_entries());
    let before = store.requests().len();
    ask(&post("/pass/0/yes"), &mut store);
    assert_eq!(
        store.requests()[before..],
        [StoreRequest::Entries, written(0, Move::Accept)]
    );
}

#[test]
fn the_entry_names_the_task_in_the_path() {
    let mut store = store_of(&two_accept_entries());
    let before = store.requests().len();
    ask(&post("/pass/1/yes"), &mut store);
    assert_eq!(
        store.requests()[before..],
        [StoreRequest::Entries, written(1, Move::Accept)]
    );
}

#[test]
fn a_written_yes_answers_with_a_303_to_the_start() {
    let mut store = store_of(&accept_entries());
    assert_eq!(
        ask(&post("/pass/0/yes"), &mut store),
        reply(303, TEXT, "", Some("/"))
    );
}

#[test]
fn a_written_no_answers_with_a_303_to_the_start() {
    let mut store = store_of(&accept_entries());
    assert_eq!(
        ask(&post("/pass/0/no"), &mut store),
        reply(303, TEXT, "", Some("/"))
    );
}

#[test]
fn the_then_query_names_where_the_303_goes() {
    let mut store = store_of(&accept_entries());
    let r = ask(&post("/pass/0/yes?then=/pass/7"), &mut store);
    assert_eq!(r, reply(303, TEXT, "", Some("/pass/7")));
}

#[test]
fn the_then_query_may_name_a_pass_with_a_pending_answer() {
    let mut store = store_of(&accept_entries());
    let r = ask(&post("/pass/0/yes?then=/pass/7/no"), &mut store);
    assert_eq!(r.location.as_deref(), Some("/pass/7/no"));
}

#[test]
fn the_then_query_may_name_the_levels() {
    let mut store = store_of(&accept_entries());
    let r = ask(&post("/pass/0/yes?then=/levels/3"), &mut store);
    assert_eq!(r.location.as_deref(), Some("/levels/3"));
}

#[test]
fn the_then_query_may_name_the_start() {
    let mut store = store_of(&accept_entries());
    let r = ask(&post("/pass/0/no?then=/"), &mut store);
    assert_eq!(r.location.as_deref(), Some("/"));
}

/// Every target in `targets` sends its answer to the start.
fn assert_goes_to_start(targets: &[&str]) {
    targets.iter().for_each(|target| {
        let mut store = store_of(&accept_entries());
        let r = ask(&post(target), &mut store);
        assert_eq!(r, reply(303, TEXT, "", Some("/")), "{target}");
    });
}

#[test]
fn a_then_query_that_is_not_a_place_goes_to_the_start() {
    assert_goes_to_start(&[
        "/pass/0/yes?then=/pass/007",
        "/pass/0/yes?then=/nowhere",
        "/pass/0/yes?then=http://example.com/",
        "/pass/0/yes?then=//example.com",
        "/pass/0/yes?then=",
        "/pass/0/yes?then=/pass/7&x=1",
        "/pass/0/yes?then=/pass/7/",
        "/pass/0/yes?then=%2Fpass%2F7",
        "/pass/0/yes?then=/pass/7?a",
    ]);
}

#[test]
fn another_query_goes_to_the_start() {
    assert_goes_to_start(&[
        "/pass/0/yes?",
        "/pass/0/yes?x=/pass/7",
        "/pass/0/yes?x=1&then=/pass/7",
        "/pass/0/yes?Then=/pass/7",
        "/pass/0/yes?then",
    ]);
}

#[test]
fn a_post_from_another_origin_is_forbidden_and_the_store_is_not_touched() {
    let mut store = store_of(&accept_entries());
    let before = store.requests();
    let req = request(
        "POST",
        "/pass/0/yes",
        Some(HERE),
        Some("http://example.com"),
    );
    assert_eq!(ask(&req, &mut store), forbidden());
    assert_eq!(store.requests(), before);
}

#[test]
fn a_post_with_no_origin_is_forbidden_and_the_store_is_not_touched() {
    let mut store = store_of(&accept_entries());
    let before = store.requests();
    let req = request("POST", "/pass/0/yes", Some(HERE), None);
    assert_eq!(ask(&req, &mut store), forbidden());
    assert_eq!(store.requests(), before);
}

#[test]
fn a_post_from_an_https_origin_is_forbidden() {
    let mut store = store_of(&accept_entries());
    let origin = Some("https://127.0.0.1:4780");
    let req = request("POST", "/pass/0/yes", Some(HERE), origin);
    assert_eq!(ask(&req, &mut store), forbidden());
}

#[test]
fn a_post_from_an_origin_with_another_port_is_forbidden() {
    let mut store = store_of(&accept_entries());
    let origin = Some("http://127.0.0.1:4781");
    let req = request("POST", "/pass/0/yes", Some(HERE), origin);
    assert_eq!(ask(&req, &mut store), forbidden());
}

#[test]
fn the_origin_must_match_the_requests_own_host() {
    let mut store = store_of(&accept_entries());
    let req = request("POST", "/pass/0/yes", Some("localhost:4780"), Some(ORIGIN));
    assert_eq!(ask(&req, &mut store), forbidden());
    let origin = Some("http://localhost:4780");
    let req = request("POST", "/pass/0/yes", Some("localhost:4780"), origin);
    assert_eq!(ask(&req, &mut store).status, 303);
}

#[test]
fn a_wrong_origin_wins_over_a_path_that_is_not_found() {
    let mut store = store_of(&accept_entries());
    let before = store.requests();
    let req = request("POST", "/nowhere", Some(HERE), Some("http://example.com"));
    assert_eq!(ask(&req, &mut store), forbidden());
    assert_eq!(store.requests(), before);
}

#[test]
fn a_path_that_is_not_a_pending_pass_is_not_found_and_the_store_is_not_touched() {
    let paths = [
        "/",
        "/pass/0",
        "/levels/0",
        "/nowhere",
        "/pass/0/maybe",
        "/pass/00/yes",
        "/pass/0/yes/",
        "/page.css",
    ];
    paths.into_iter().for_each(|path| {
        let mut store = store_of(&accept_entries());
        let before = store.requests();
        assert_eq!(ask(&post(path), &mut store), not_found(), "{path}");
        assert_eq!(store.requests(), before, "{path}");
    });
}

#[test]
fn a_post_to_a_path_that_is_not_found_does_not_read_a_failing_store() {
    let mut store = unreadable(&[]);
    assert_eq!(ask(&post("/pass/0"), &mut store), not_found());
}

#[test]
fn a_post_with_a_store_that_fails_to_read_is_a_500_notice() {
    let mut store = unreadable(&accept_entries());
    assert_eq!(
        ask(&post("/pass/0/yes"), &mut store),
        reply(500, HTML, &notice(CANNOT_READ), None)
    );
}

#[test]
fn a_post_over_entries_that_do_not_build_is_a_500_notice_and_appends_nothing() {
    let entries = vec![
        entry(Writer::Person, add("fine", haiku())),
        entry(Writer::Person, Change::Lapse { task: id(4) }),
    ];
    let mut store = store_of(&entries);
    let before = appends(&store);
    let text = "The store's entries do not build the tasks: entry 1 does not apply.";
    assert_eq!(
        ask(&post("/pass/0/yes"), &mut store),
        reply(500, HTML, &notice(text), None)
    );
    assert_eq!(appends(&store), before);
}

#[test]
fn a_post_whose_append_fails_is_a_500_notice() {
    let mut store = unwritable(&accept_entries());
    assert_eq!(
        ask(&post("/pass/0/yes"), &mut store),
        reply(500, HTML, &notice(CANNOT_WRITE), None)
    );
}

#[test]
fn a_post_whose_append_fails_has_no_location() {
    let mut store = unwritable(&accept_entries());
    let r = ask(&post("/pass/0/yes?then=/pass/7"), &mut store);
    assert_eq!(r.location, None);
}

#[test]
fn a_yes_or_a_no_on_a_task_that_wants_an_answer_is_a_409_and_appends_nothing() {
    let mut store = store_of(&answer_entries());
    let before = appends(&store);
    assert_eq!(ask(&post("/pass/0/yes"), &mut store), conflict());
    assert_eq!(ask(&post("/pass/0/no"), &mut store), conflict());
    assert_eq!(appends(&store), before);
}

#[test]
fn a_no_on_a_countered_task_is_a_409_and_appends_nothing() {
    let mut store = store_of(&counter_entries());
    let before = appends(&store);
    assert_eq!(ask(&post("/pass/0/no"), &mut store), conflict());
    assert_eq!(appends(&store), before);
}

#[test]
fn a_yes_on_a_task_an_character_asked_for_and_countered_is_a_409() {
    let mut entries = counter_entries();
    entries[0] = entry(character(), add("paint the fence", haiku()));
    let mut store = store_of(&entries);
    let before = appends(&store);
    assert_eq!(ask(&post("/pass/0/yes"), &mut store), conflict());
    assert_eq!(appends(&store), before);
}

#[test]
fn a_yes_on_a_task_that_has_ended_is_a_409() {
    let mut entries = accept_entries();
    entries.push(entry(
        Writer::Person,
        make(0, Party::Requester, Move::Accept),
    ));
    let mut store = store_of(&entries);
    let before = appends(&store);
    assert_eq!(ask(&post("/pass/0/yes"), &mut store), conflict());
    assert_eq!(appends(&store), before);
}

#[test]
fn a_yes_on_a_task_that_is_not_yet_reported_is_a_409() {
    let entries = accept_entries()[..2].to_vec();
    let mut store = store_of(&entries);
    let before = appends(&store);
    assert_eq!(ask(&post("/pass/0/yes"), &mut store), conflict());
    assert_eq!(appends(&store), before);
}

#[test]
fn a_yes_on_a_task_that_does_not_exist_is_a_409() {
    let mut store = store_of(&accept_entries());
    let before = appends(&store);
    assert_eq!(ask(&post("/pass/9/yes"), &mut store), conflict());
    assert_eq!(appends(&store), before);
}

#[test]
fn a_yes_on_an_empty_store_is_a_409_that_only_reads() {
    let mut store = MemoryStore::new();
    assert_eq!(ask(&post("/pass/0/yes"), &mut store), conflict());
    assert_eq!(store.requests(), [StoreRequest::Entries]);
}

#[test]
fn the_same_yes_sent_twice_is_written_once() {
    let mut store = store_of(&accept_entries());
    let before = appends(&store).len();
    assert_eq!(ask(&post("/pass/0/yes"), &mut store).status, 303);
    assert_eq!(ask(&post("/pass/0/yes"), &mut store), conflict());
    assert_eq!(appends(&store).len(), before + 1);
}

#[test]
fn a_no_then_a_yes_on_the_same_task_writes_only_the_first() {
    let mut store = store_of(&accept_entries());
    assert_eq!(ask(&post("/pass/0/no"), &mut store).status, 303);
    assert_eq!(ask(&post("/pass/0/yes"), &mut store), conflict());
}

#[test]
fn a_409_has_no_location_even_with_a_then_query() {
    let mut store = store_of(&answer_entries());
    let r = ask(&post("/pass/0/yes?then=/pass/7"), &mut store);
    assert_eq!(r, conflict());
}

// Rule 5: any other method.

#[test]
fn any_other_method_is_a_405_and_the_store_is_not_touched() {
    ["PUT", "DELETE", "HEAD", "OPTIONS", "PATCH"]
        .into_iter()
        .for_each(|method| {
            let mut store = store_of(&accept_entries());
            let before = store.requests();
            let req = request(method, "/", Some(HERE), Some(ORIGIN));
            assert_eq!(
                ask(&req, &mut store),
                reply(405, TEXT, "method not allowed", None),
                "{method}"
            );
            assert_eq!(store.requests(), before, "{method}");
        });
}

#[test]
fn a_405_comes_whatever_the_path() {
    let mut store = MemoryStore::new();
    let req = request("PUT", "/pass/0/yes", Some(HERE), Some(ORIGIN));
    assert_eq!(ask(&req, &mut store).status, 405);
}

// Replies and their locations.

#[test]
fn only_the_303_has_a_location() {
    let mut store = store_of(&answer_entries());
    let others = [
        ask(&get("/"), &mut store),
        ask(&get("/page.css?then=/pass/1"), &mut store),
        ask(&get("/nowhere"), &mut store),
        ask(&post("/pass/0/yes?then=/pass/1"), &mut store),
        ask(&post("/nowhere?then=/pass/1"), &mut store),
        ask(
            &request("PUT", "/?then=/pass/1", Some(HERE), None),
            &mut store,
        ),
        ask(&request("GET", "/", None, None), &mut store),
        ask(&get("/"), &mut unreadable(&[])),
    ];
    others.into_iter().for_each(|r| {
        assert_eq!(r.location, None, "status {}", r.status);
    });
}

// The words of a no.

fn opus() -> Doer {
    Doer::Character {
        model: "opus".to_string(),
    }
}

fn reported_by(doer: Doer) -> Vec<Entry> {
    let mut entries = accept_entries();
    entries[0] = entry(Writer::Person, add("paint the fence", doer));
    entries
}

fn no_with(body: &str) -> Request {
    with_body(post("/pass/0/no"), body)
}

fn too_long() -> Reply {
    let text = "Not written: the words are over 1000 bytes.";
    reply(400, HTML, &notice(text), None)
}

fn by_person(change: Change) -> Entry {
    Entry {
        writer: Writer::Person,
        at: now(),
        change,
    }
}

/// What the store holds after the entries it began with.
fn added(store: &dyn Store, began_with: &[Entry]) -> Vec<Entry> {
    store.entries().expect("the store reads")[began_with.len()..].to_vec()
}

/// The three entries of a no on `task` with these words: the reject, the
/// new task, and the new task as a part of the task refined.
fn refined(task: u64, new: u64, words: &str, doer: Doer) -> Vec<Entry> {
    vec![
        by_person(make(task, Party::Requester, Move::Reject)),
        by_person(add(words, doer)),
        by_person(Change::Link {
            from: id(new),
            kind: Edge::PartOf,
            to: id(task),
        }),
    ]
}

/// A no with this body is taken: 303, and the three entries of these words.
fn assert_taken(body: &str, words: &str) {
    let began = accept_entries();
    let mut store = store_of(&began);
    assert_eq!(ask(&no_with(body), &mut store).status, 303);
    assert_eq!(added(&store, &began), refined(0, 1, words, haiku()));
}

/// A no with this body is refused as too long, and nothing is appended.
fn assert_refused(body: &str) {
    let mut store = store_of(&accept_entries());
    let before = appends(&store);
    assert_eq!(ask(&no_with(body), &mut store), too_long());
    assert_eq!(appends(&store), before);
}

/// The one entry of a no or a yes with no words.
fn only(mv: Move) -> Vec<Entry> {
    vec![by_person(make(0, Party::Requester, mv))]
}

#[test]
fn a_no_with_an_empty_body_appends_only_the_reject() {
    let began = accept_entries();
    let mut store = store_of(&began);
    ask(&no_with(""), &mut store);
    assert_eq!(added(&store, &began), only(Move::Reject));
}

#[test]
fn a_no_with_a_body_of_only_white_space_appends_only_the_reject() {
    [" ", "\n", "\t \r\n  ", "\u{a0}\u{2003}\u{3000}"]
        .into_iter()
        .for_each(|body| {
            let began = accept_entries();
            let mut store = store_of(&began);
            let r = ask(&no_with(body), &mut store);
            assert_eq!(r, reply(303, TEXT, "", Some("/")), "{body:?}");
            assert_eq!(added(&store, &began), only(Move::Reject), "{body:?}");
        });
}

#[test]
fn a_no_with_words_appends_the_reject_the_add_and_the_link_in_order() {
    assert_taken("it is still red", "it is still red");
}

#[test]
fn a_no_with_words_reads_once_then_appends_three_entries() {
    let mut store = store_of(&accept_entries());
    let before = store.requests().len();
    ask(&no_with("it is still red"), &mut store);
    let wrote = refined(0, 1, "it is still red", haiku());
    let mut expected = vec![StoreRequest::Entries];
    expected.extend(wrote.into_iter().map(StoreRequest::Append));
    assert_eq!(store.requests()[before..], expected[..]);
}

#[test]
fn a_no_with_words_answers_with_a_303_to_the_start() {
    let mut store = store_of(&accept_entries());
    assert_eq!(
        ask(&no_with("it is still red"), &mut store),
        reply(303, TEXT, "", Some("/"))
    );
}

#[test]
fn a_no_with_words_goes_where_the_then_query_says() {
    let mut store = store_of(&accept_entries());
    let req = with_body(post("/pass/0/no?then=/pass/7"), "more paint");
    assert_eq!(ask(&req, &mut store).location.as_deref(), Some("/pass/7"));
}

#[test]
fn every_entry_of_the_words_has_the_person_as_writer_and_now_as_time() {
    let began = accept_entries();
    let mut store = store_of(&began);
    ask(&no_with("it is still red"), &mut store);
    let wrote = added(&store, &began);
    assert_eq!(wrote.len(), 3);
    wrote.into_iter().for_each(|e| {
        assert_eq!(e.writer, Writer::Person);
        assert_eq!(e.at, now());
    });
}

#[test]
fn the_new_task_has_the_words_as_its_what_and_no_time_by_which() {
    let began = accept_entries();
    let mut store = store_of(&began);
    ask(&no_with("it is still red"), &mut store);
    let Change::Add { terms, .. } = &added(&store, &began)[1].change else {
        panic!("the second entry is not an add");
    };
    assert_eq!(terms.what.as_str(), "it is still red");
    assert_eq!(terms.by, None);
}

#[test]
fn the_new_task_is_checked_by_the_persons_yes() {
    let began = accept_entries();
    let mut store = store_of(&began);
    ask(&no_with("it is still red"), &mut store);
    let Change::Add { done_when, .. } = &added(&store, &began)[1].change else {
        panic!("the second entry is not an add");
    };
    assert_eq!(*done_when, DoneWhen::Person);
}

#[test]
fn the_new_task_has_the_doer_of_the_task_refined() {
    let began = reported_by(opus());
    let mut store = store_of(&began);
    ask(&no_with("it is still red"), &mut store);
    assert_eq!(
        added(&store, &began),
        refined(0, 1, "it is still red", opus())
    );
}

#[test]
fn the_new_task_is_named_by_the_count_of_the_tasks_before_it() {
    let began = two_accept_entries();
    let mut store = store_of(&began);
    ask(&with_body(post("/pass/1/no"), "again"), &mut store);
    assert_eq!(added(&store, &began), refined(1, 2, "again", haiku()));
}

#[test]
fn the_link_runs_from_the_new_task_as_a_part_of_the_task_refined() {
    let began = accept_entries();
    let mut store = store_of(&began);
    ask(&no_with("it is still red"), &mut store);
    assert_eq!(
        added(&store, &began)[2].change,
        Change::Link {
            from: id(1),
            kind: Edge::PartOf,
            to: id(0),
        }
    );
}

#[test]
fn white_space_at_the_two_ends_of_the_words_is_taken_off() {
    assert_taken("  \n\t it is still red \r\n ", "it is still red");
}

#[test]
fn white_space_inside_the_words_is_kept() {
    assert_taken(" a  b\n c\t\td ", "a  b\n c\t\td");
}

#[test]
fn words_of_exactly_1000_bytes_are_taken() {
    let words = "a".repeat(1000);
    assert_taken(&words, &words);
}

#[test]
fn words_of_1001_bytes_give_the_400_notice_and_nothing_is_appended() {
    assert_refused(&"a".repeat(1001));
}

#[test]
fn the_400_has_no_location_even_with_a_then_query() {
    let mut store = store_of(&accept_entries());
    let req = with_body(post("/pass/0/no?then=/pass/7"), &"a".repeat(1001));
    assert_eq!(ask(&req, &mut store), too_long());
}

#[test]
fn a_refused_no_only_reads_the_store() {
    let mut store = store_of(&accept_entries());
    let before = store.requests().len();
    ask(&no_with(&"a".repeat(1001)), &mut store);
    assert_eq!(store.requests()[before..], [StoreRequest::Entries]);
}

#[test]
fn the_limit_counts_bytes_not_characters() {
    let two = "é".repeat(500);
    let three = "€".repeat(333);
    assert_taken(&two, &two);
    assert_taken(&three, &three);
    assert_refused(&"é".repeat(501));
    assert_refused(&"€".repeat(334));
    assert_refused(&"😀".repeat(251));
}

#[test]
fn a_thousand_characters_of_two_bytes_each_are_too_long() {
    assert_refused(&"é".repeat(1000));
}

#[test]
fn words_of_1000_bytes_with_a_multi_byte_character_at_the_edge_are_taken() {
    let words = format!("{}é", "a".repeat(998));
    assert_eq!(words.len(), 1000);
    assert_taken(&words, &words);
}

#[test]
fn white_space_at_the_ends_does_not_count_toward_the_limit() {
    let words = "a".repeat(1000);
    assert_taken(&format!("  \n{words}\t \r\n"), &words);
}

#[test]
fn white_space_inside_the_words_counts_toward_the_limit() {
    let words = format!("{} {}", "a".repeat(500), "b".repeat(500));
    assert_eq!(words.len(), 1001);
    assert_refused(&words);
}

#[test]
fn a_yes_does_not_look_at_its_body() {
    let began = accept_entries();
    ["", "it is fine", "  ", &"a".repeat(1001), &"a".repeat(5000)]
        .into_iter()
        .for_each(|body| {
            let mut store = store_of(&began);
            let req = with_body(post("/pass/0/yes"), body);
            assert_eq!(ask(&req, &mut store), reply(303, TEXT, "", Some("/")));
            assert_eq!(added(&store, &began), only(Move::Accept));
        });
}

#[test]
fn the_409_comes_before_the_words_rule() {
    [answer_entries(), counter_entries()]
        .into_iter()
        .for_each(|entries| {
            let mut store = store_of(&entries);
            let before = appends(&store);
            assert_eq!(ask(&no_with(&"a".repeat(1001)), &mut store), conflict());
            assert_eq!(ask(&no_with("some words"), &mut store), conflict());
            assert_eq!(appends(&store), before);
        });
}

#[test]
fn the_same_no_with_words_sent_twice_is_written_once() {
    let began = accept_entries();
    let mut store = store_of(&began);
    assert_eq!(ask(&no_with("again"), &mut store).status, 303);
    assert_eq!(ask(&no_with("again"), &mut store), conflict());
    assert_eq!(added(&store, &began).len(), 3);
}

fn cannot_write() -> Reply {
    reply(500, HTML, &notice(CANNOT_WRITE), None)
}

#[test]
fn a_store_that_fails_at_the_first_append_gives_the_500_notice_and_no_more_is_tried() {
    let mut store = fails_after(&accept_entries(), 0);
    assert_eq!(ask(&no_with("it is still red"), &mut store), cannot_write());
    assert_eq!(store.tried, 1);
}

#[test]
fn a_store_that_fails_at_the_add_gives_the_500_notice_and_the_link_is_not_tried() {
    let began = accept_entries();
    let mut store = fails_after(&began, 1);
    assert_eq!(ask(&no_with("it is still red"), &mut store), cannot_write());
    assert_eq!(store.tried, 2);
    assert_eq!(added(&store, &began), only(Move::Reject));
}

#[test]
fn a_store_that_fails_at_the_link_gives_the_500_notice_with_the_first_two_kept() {
    let began = accept_entries();
    let mut store = fails_after(&began, 2);
    assert_eq!(ask(&no_with("it is still red"), &mut store), cannot_write());
    assert_eq!(store.tried, 3);
    let wrote = refined(0, 1, "it is still red", haiku());
    assert_eq!(added(&store, &began), wrote[..2]);
}

#[test]
fn a_store_that_takes_every_append_is_asked_three_times_for_a_no_with_words() {
    let mut store = fails_after(&accept_entries(), 3);
    assert_eq!(ask(&no_with("it is still red"), &mut store).status, 303);
    assert_eq!(store.tried, 3);
}

#[test]
fn a_failed_append_of_the_words_has_no_location() {
    let mut store = fails_after(&accept_entries(), 1);
    let req = with_body(post("/pass/0/no?then=/pass/7"), "it is still red");
    assert_eq!(ask(&req, &mut store).location, None);
}

// The answer to a question.

/// Task 0 is the person's own and the person promised it already.
fn promised_entries() -> Vec<Entry> {
    let mut entries = answer_entries();
    entries.push(by_person(make(0, Party::Performer, Move::Promise)));
    entries
}

fn answer_with(body: &str) -> Request {
    with_body(post("/pass/0/answer"), body)
}

fn report(words: &str) -> Entry {
    by_person(Change::ReportDone {
        task: id(0),
        result: what(words),
    })
}

/// The entries of an answer of these words to task 0: the promise when the
/// question stood at requested, then the report.
fn answered(words: &str, requested: bool) -> Vec<Entry> {
    let mut wrote = Vec::new();
    if requested {
        wrote.push(by_person(make(0, Party::Performer, Move::Promise)));
    }
    wrote.push(report(words));
    wrote
}

fn no_words() -> Reply {
    let text = "Not written: the answer has no words.";
    reply(400, HTML, &notice(text), None)
}

/// An answer with this body is taken from a question at requested and at
/// promised: 303, and the entries of these words.
fn assert_answered(body: &str, words: &str) {
    [(answer_entries(), true), (promised_entries(), false)]
        .into_iter()
        .for_each(|(began, requested)| {
            let mut store = store_of(&began);
            assert_eq!(ask(&answer_with(body), &mut store).status, 303);
            assert_eq!(added(&store, &began), answered(words, requested));
        });
}

/// An answer with this body is refused with this reply, from a question at
/// requested and at promised, and nothing is appended.
fn assert_unanswered(body: &str, refusal: &Reply) {
    [answer_entries(), promised_entries()]
        .into_iter()
        .for_each(|began| {
            let mut store = store_of(&began);
            let before = appends(&store);
            assert_eq!(&ask(&answer_with(body), &mut store), refusal);
            assert_eq!(appends(&store), before);
        });
}

#[test]
fn an_answer_to_a_question_at_requested_appends_the_promise_then_the_report() {
    assert_answered("blue", "blue");
}

#[test]
fn an_answer_to_a_question_at_requested_has_the_person_promise_as_the_performer() {
    let began = answer_entries();
    let mut store = store_of(&began);
    ask(&answer_with("blue"), &mut store);
    assert_eq!(
        added(&store, &began)[0].change,
        make(0, Party::Performer, Move::Promise)
    );
}

#[test]
fn an_answer_to_a_question_at_promised_appends_only_the_report() {
    let began = promised_entries();
    let mut store = store_of(&began);
    ask(&answer_with("blue"), &mut store);
    assert_eq!(added(&store, &began), vec![report("blue")]);
}

#[test]
fn the_report_has_the_words_as_its_result() {
    let began = answer_entries();
    let mut store = store_of(&began);
    ask(&answer_with("a long answer"), &mut store);
    let Change::ReportDone { task, result } = &added(&store, &began)[1].change else {
        panic!("the second entry is not a report");
    };
    assert_eq!((*task, result.as_str()), (id(0), "a long answer"));
}

#[test]
fn every_entry_of_an_answer_has_the_person_as_writer_and_now_as_time() {
    [(answer_entries(), 2), (promised_entries(), 1)]
        .into_iter()
        .for_each(|(began, count)| {
            let mut store = store_of(&began);
            ask(&answer_with("blue"), &mut store);
            let wrote = added(&store, &began);
            assert_eq!(wrote.len(), count);
            wrote.into_iter().for_each(|e| {
                assert_eq!((e.writer, e.at), (Writer::Person, now()));
            });
        });
}

#[test]
fn an_answer_reads_once_then_appends_the_promise_and_the_report() {
    let mut store = store_of(&answer_entries());
    let before = store.requests().len();
    ask(&answer_with("blue"), &mut store);
    let mut expected = vec![StoreRequest::Entries];
    expected.extend(answered("blue", true).into_iter().map(StoreRequest::Append));
    assert_eq!(store.requests()[before..], expected[..]);
}

#[test]
fn an_answer_at_promised_reads_once_then_appends_the_report() {
    let mut store = store_of(&promised_entries());
    let before = store.requests().len();
    ask(&answer_with("blue"), &mut store);
    let expected = [StoreRequest::Entries, StoreRequest::Append(report("blue"))];
    assert_eq!(store.requests()[before..], expected[..]);
}

#[test]
fn an_answer_answers_with_a_303_to_the_start() {
    let mut store = store_of(&answer_entries());
    assert_eq!(
        ask(&answer_with("blue"), &mut store),
        reply(303, TEXT, "", Some("/"))
    );
}

#[test]
fn an_answer_goes_where_the_then_query_says() {
    let mut store = store_of(&answer_entries());
    let req = with_body(post("/pass/0/answer?then=/pass/7"), "blue");
    assert_eq!(ask(&req, &mut store).location.as_deref(), Some("/pass/7"));
}

#[test]
fn an_answer_names_the_task_in_the_path() {
    let mut entries = answer_entries();
    entries.push(entry(Writer::Person, add("pick a size", Doer::Person)));
    let mut store = store_of(&entries);
    ask(&with_body(post("/pass/1/answer"), "big"), &mut store);
    let wrote = added(&store, &entries);
    assert_eq!(wrote.len(), 2);
    assert_eq!(wrote[0].change, make(1, Party::Performer, Move::Promise));
    assert_eq!(
        wrote[1].change,
        Change::ReportDone {
            task: id(1),
            result: what("big"),
        }
    );
}

#[test]
fn white_space_at_the_two_ends_of_an_answer_is_taken_off() {
    assert_answered("  \n\t blue \r\n ", "blue");
}

#[test]
fn white_space_inside_an_answer_is_kept() {
    assert_answered(" a  b\n c\t\td ", "a  b\n c\t\td");
}

#[test]
fn an_answer_with_an_empty_body_is_a_400_and_nothing_is_appended() {
    assert_unanswered("", &no_words());
}

#[test]
fn an_answer_of_only_white_space_is_a_400_and_nothing_is_appended() {
    [" ", "\n", "\t \r\n  ", "\u{a0}\u{2003}\u{3000}"]
        .into_iter()
        .for_each(|body| {
            assert_unanswered(body, &no_words());
        });
}

#[test]
fn the_empty_answer_400_has_no_location_even_with_a_then_query() {
    let mut store = store_of(&answer_entries());
    let req = with_body(post("/pass/0/answer?then=/pass/7"), "  ");
    assert_eq!(ask(&req, &mut store), no_words());
}

#[test]
fn a_refused_empty_answer_only_reads_the_store() {
    let mut store = store_of(&answer_entries());
    let before = store.requests().len();
    ask(&answer_with(" "), &mut store);
    assert_eq!(store.requests()[before..], [StoreRequest::Entries]);
}

#[test]
fn an_answer_of_exactly_1000_bytes_is_taken() {
    let words = "a".repeat(1000);
    assert_answered(&words, &words);
}

#[test]
fn an_answer_of_1001_bytes_gives_the_400_notice_and_nothing_is_appended() {
    assert_unanswered(&"a".repeat(1001), &too_long());
}

#[test]
fn the_answer_limit_counts_bytes_not_characters() {
    let two = "é".repeat(500);
    let three = "€".repeat(333);
    assert_answered(&two, &two);
    assert_answered(&three, &three);
    assert_unanswered(&"é".repeat(501), &too_long());
    assert_unanswered(&"€".repeat(334), &too_long());
    assert_unanswered(&"😀".repeat(251), &too_long());
}

#[test]
fn white_space_at_the_ends_of_an_answer_does_not_count_toward_the_limit() {
    let words = "a".repeat(1000);
    assert_answered(&format!("  \n{words}\t \r\n"), &words);
}

#[test]
fn white_space_inside_an_answer_counts_toward_the_limit() {
    let words = format!("{} {}", "a".repeat(500), "b".repeat(500));
    assert_unanswered(&words, &too_long());
}

#[test]
fn the_too_long_answer_400_has_no_location_even_with_a_then_query() {
    let mut store = store_of(&answer_entries());
    let req = with_body(post("/pass/0/answer?then=/pass/7"), &"a".repeat(1001));
    assert_eq!(ask(&req, &mut store), too_long());
}

#[test]
fn an_answer_to_a_task_that_does_not_want_one_is_a_409_before_any_words_rule() {
    let mut ended = accept_entries();
    ended.push(by_person(make(0, Party::Requester, Move::Accept)));
    [accept_entries(), counter_entries(), ended, Vec::new()]
        .into_iter()
        .for_each(|entries| {
            ["blue", "", &"a".repeat(1001)]
                .into_iter()
                .for_each(|body| {
                    let mut store = store_of(&entries);
                    let before = appends(&store);
                    assert_eq!(ask(&answer_with(body), &mut store), conflict());
                    assert_eq!(appends(&store), before);
                });
        });
}

#[test]
fn the_same_answer_sent_twice_is_written_once() {
    let began = answer_entries();
    let mut store = store_of(&began);
    assert_eq!(ask(&answer_with("blue"), &mut store).status, 303);
    assert_eq!(ask(&answer_with("blue"), &mut store), conflict());
    assert_eq!(added(&store, &began).len(), 2);
}

#[test]
fn a_post_to_an_answer_path_that_is_not_one_is_not_found_and_the_store_is_not_touched() {
    ["/pass/0/answers", "/pass/0/answer/", "/levels/0/answer"]
        .into_iter()
        .for_each(|path| {
            let mut store = store_of(&answer_entries());
            let before = store.requests();
            assert_eq!(ask(&with_body(post(path), "blue"), &mut store), not_found());
            assert_eq!(store.requests(), before, "{path}");
        });
}

#[test]
fn a_post_of_an_answer_from_another_origin_is_forbidden_and_the_store_is_not_touched() {
    let mut store = store_of(&answer_entries());
    let before = store.requests();
    let other = Some("http://evil.test");
    let req = with_body(request("POST", "/pass/0/answer", Some(HERE), other), "blue");
    assert_eq!(ask(&req, &mut store), forbidden());
    assert_eq!(store.requests(), before);
}

#[test]
fn a_get_of_a_pass_with_an_answer_pending_gives_the_page_for_that_place() {
    let entries = answer_entries();
    let mut store = store_of(&entries);
    let before = appends(&store);
    let place = pass(0, Some(Decision::Answer));
    assert_eq!(
        ask(&get("/pass/0/answer"), &mut store).body,
        page_at(&entries, place)
    );
    assert_eq!(appends(&store), before);
}

#[test]
fn an_answer_with_a_store_that_fails_to_read_is_a_500_notice() {
    let mut store = unreadable(&answer_entries());
    assert_eq!(
        ask(&answer_with("blue"), &mut store),
        reply(500, HTML, &notice(CANNOT_READ), None)
    );
}

/// An answer sent to a store that takes `ok` appends gives the 500 notice,
/// the store is asked `tried` times, and `kept` is what it holds after.
fn assert_answer_fails(began: &[Entry], ok: usize, tried: usize, kept: &[Entry]) {
    let mut store = fails_after(began, ok);
    assert_eq!(ask(&answer_with("blue"), &mut store), cannot_write());
    assert_eq!(store.tried, tried);
    assert_eq!(added(&store, began), kept);
}

#[test]
fn a_store_that_fails_at_the_promise_gives_the_500_notice_and_the_report_is_not_tried() {
    assert_answer_fails(&answer_entries(), 0, 1, &[]);
}

#[test]
fn a_store_that_fails_at_the_report_gives_the_500_notice_with_the_promise_kept() {
    assert_answer_fails(&answer_entries(), 1, 2, &answered("blue", true)[..1]);
}

#[test]
fn a_store_that_fails_at_the_only_append_of_an_answer_at_promised_gives_the_500_notice() {
    assert_answer_fails(&promised_entries(), 0, 1, &[]);
}

#[test]
fn a_store_that_takes_every_append_is_asked_twice_at_requested_and_once_at_promised() {
    [(answer_entries(), 2), (promised_entries(), 1)]
        .into_iter()
        .for_each(|(began, tried)| {
            let mut store = fails_after(&began, 2);
            assert_eq!(ask(&answer_with("blue"), &mut store).status, 303);
            assert_eq!(store.tried, tried);
        });
}

#[test]
fn a_failed_append_of_an_answer_has_no_location() {
    [0, 1].into_iter().for_each(|ok| {
        let mut store = fails_after(&answer_entries(), ok);
        let req = with_body(post("/pass/0/answer?then=/pass/7"), "blue");
        assert_eq!(ask(&req, &mut store).location, None);
    });
}
