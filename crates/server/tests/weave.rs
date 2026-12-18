// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The weave port's HTTP adapter (`specs/11-weaves.md`, `WEAVE-adapter`,
//! `WEAVE-timeout`, `WEAVE-error`), and the one contract suite over it
//! (`WEAVE-contract`).
//!
//! No test here uses the network or a real `stol`. Each starts the stand-in
//! of `common::far` on the loopback address.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::far::{Canned, Far, Seen, TOKEN, VARIABLE, locked};
use rstest::rstest;
use serde_json::{Value, json};
use thread_flow_ports::weave::{
    ANSWER_BYTES, BODY_BYTES, Fields, Health, ID_BYTES, LONGEST_WAIT, Post, Reason, Record,
    Running, STATE_BYTES, Weave, WeaveError,
};
use thread_flow_server::registry::Env;
use thread_flow_server::weave::{HttpWeave, client, free_port};
use thread_flow_testkit::weave_contract::{Bench, WRITTEN, reason, words};

/// A variable that is set and empty, and one that is not set.
const EMPTY: &str = "WEAVE_TOKEN_EMPTY";
const MISSING: &str = "WEAVE_TOKEN_MISSING";

fn seen(method: &str, target: &str, token: bool, key: Option<&str>) -> Seen {
    Seen {
        method: method.to_owned(),
        target: target.to_owned(),
        authorization: token.then(|| format!("Bearer {TOKEN}")),
        key: key.map(str::to_owned),
    }
}

/// The adapter with a stand-in started for it on the loopback address.
struct Stood {
    adapter: HttpWeave,
    far: Arc<Far>,
    address: String,
    /// A loopback address nothing listens on.
    nowhere: String,
    _runtime: tokio::runtime::Runtime,
}

fn env() -> Env {
    Arc::new(|name: &str| match name {
        VARIABLE => Some(String::from(TOKEN)),
        EMPTY => Some(String::new()),
        _ => None,
    })
}

impl Stood {
    /// A stand-in, and the adapter over a client that follows no redirect.
    fn up() -> Stood {
        Stood::over(client().expect("a client"))
    }

    /// A stand-in, and the adapter over `client`.
    fn over(client: reqwest::Client) -> Stood {
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let (far, address) = Far::stand(&runtime, true);
        let closed = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let nowhere = format!("http://{}", closed.local_addr().expect("its address"));
        drop(closed);
        let adapter = HttpWeave::new(client, runtime.handle().clone(), env())
            .waiting_at_most(Duration::from_secs(2));
        Stood {
            adapter,
            far,
            address,
            nowhere,
            _runtime: runtime,
        }
    }

    /// The stand-in, answering every request with `canned`.
    fn answering(canned: Canned) -> Stood {
        let stood = Stood::up();
        *locked(&stood.far.canned) = Some(canned);
        stood
    }

    fn here(&self) -> Running {
        Running::at(&self.address, Some(VARIABLE))
    }

    fn seen(&self) -> Vec<Seen> {
        locked(&self.far.seen).clone()
    }
}

impl Bench for Stood {
    fn port(&self) -> &dyn Weave {
        &self.adapter
    }

    fn at(&self) -> Running {
        let trouble = *locked(&self.far.trouble);
        match trouble {
            Some(Reason::NoToken) => Running::at(&self.address, Some(MISSING)),
            Some(Reason::Unreachable) => Running::at(&self.nowhere, Some(VARIABLE)),
            _ => self.here(),
        }
    }

    fn trouble(&self, reason: Reason) {
        *locked(&self.far.trouble) = Some(reason);
    }

    fn calm(&self) {
        *locked(&self.far.trouble) = None;
    }
}

/// `WEAVE-contract`: the one suite, over the HTTP adapter.
mod contract {
    thread_flow_testkit::weave_contract!(super::Stood::up());
}

/// `WEAVE-adapter`: each call is the one request the specification names,
/// a post carries its key in `Idempotency-Key`, and every request but `GET
/// /health` carries the token as a bearer.
#[test]
fn weave_adapter_each_call_is_its_one_request() {
    let stood = Stood::up();
    let port = stood.port();
    let at = stood.here();

    let answered = [
        port.health(&at).is_ok(),
        port.weave(&at).is_ok(),
        port.post(&at, &Post::to_start(words("one"), "k1")).is_ok(),
        port.post(&at, &Post::to_state(words("two"), "k2", "beta"))
            .is_ok(),
        port.record(&at, "1").is_ok(),
        port.patch(&at, "1", &words("again")).is_ok(),
        port.records(&at, "alpha").is_ok(),
    ];

    assert_eq!(
        (answered, stood.seen()),
        (
            [true; 7],
            vec![
                seen("GET", "/health", false, None),
                seen("GET", "/weave", true, None),
                seen("POST", "/records", true, Some("\"k1\"")),
                seen("POST", "/records?state=beta", true, Some("\"k2\"")),
                seen("GET", "/records/1", true, None),
                seen("PATCH", "/records/1", true, None),
                seen("GET", "/records?state=alpha", true, None),
            ]
        )
    );
}

/// `WEAVE-calls`: the adapter reads a health answer as a running weave
/// writes it, the weavecode version a number or a text.
#[rstest]
#[case::a_number(json!(0.1))]
#[case::a_text(json!("0.1"))]
fn weave_calls_the_adapter_reads_a_health_answer(#[case] version: Value) {
    let said = json!({
        "status": "pass",
        "releaseId": "0.1.0+1a2b3c4d5e6f",
        "version": version,
        "weave": { "name": "loop", "sha256": "a".repeat(64) },
    });
    let stood = Stood::answering(Canned::Whole(200, said.to_string().into_bytes()));

    let health = stood.port().health(&stood.here());

    assert_eq!(
        health,
        Ok(Health {
            build: String::from("0.1.0+1a2b3c4d5e6f"),
            weavecode: String::from("0.1"),
            name: String::from("loop"),
            sha256: "a".repeat(64),
        })
    );
}

/// `WEAVE-calls`: a record's time is the time the running weave wrote, and
/// its log is not carried.
#[test]
fn weave_calls_the_adapter_reads_the_time_a_record_entered_its_state() {
    let said = json!({
        "id": "7",
        "state": "beta",
        "since": "2026-12-10T09:30:00.250Z",
        "log": [{ "at": "2026-12-10T09:30:00.250Z", "to": "beta", "reason": "Placed" }],
        "record": { "words": "hello" },
    });
    let stood = Stood::answering(Canned::Whole(200, said.to_string().into_bytes()));

    let record = stood.port().record(&stood.here(), "7");

    assert_eq!(
        record,
        Ok(Record {
            id: String::from("7"),
            state: String::from("beta"),
            since: humantime::parse_rfc3339("2026-12-10T09:30:00.250Z").expect("a time"),
            fields: words("hello"),
        })
    );
}

/// `WEAVE-adapter`: an address with a path of its own, or a slash at its
/// end, is asked under that path.
#[rstest]
#[case::a_slash("/", "/weave")]
#[case::a_path("/base", "/base/weave")]
#[case::a_path_and_a_slash("/base/", "/base/weave")]
#[case::a_query("/base?x=1", "/base/weave")]
fn weave_adapter_a_request_goes_under_the_addresss_own_path(
    #[case] tail: &str,
    #[case] target: &str,
) {
    let stood = Stood::answering(Canned::Whole(200, WRITTEN.to_vec()));
    let at = Running::at(&format!("{}{tail}", stood.address), Some(VARIABLE));

    let written = stood.port().weave(&at);

    assert_eq!(
        (written, stood.seen()),
        (Ok(WRITTEN.to_vec()), vec![seen("GET", target, true, None)])
    );
}

/// `WEAVE-adapter`: a record id, a state's name, and a key are escaped, so
/// each stays one path segment, one query value, and one quoted string.
#[test]
fn weave_adapter_an_id_a_state_and_a_key_are_escaped() {
    let stood = Stood::answering(Canned::Whole(404, Vec::new()));
    let port = stood.port();
    let at = stood.here();

    let failed = [
        reason(port.record(&at, "a/b c?")),
        reason(port.records(&at, "a b&c=d")),
        reason(port.post(&at, &Post::to_start(Fields::new(), "k\"1\\"))),
    ];

    assert_eq!(
        (failed, stood.seen()),
        (
            [
                Some(Reason::NotHeld),
                Some(Reason::Refused),
                Some(Reason::Refused)
            ],
            vec![
                seen("GET", "/records/a%2Fb%20c%3F", true, None),
                seen("GET", "/records?state=a+b%26c%3Dd", true, None),
                seen("POST", "/records", true, Some("\"k\\\"1\\\\\"")),
            ]
        )
    );
}

/// `WEAVE-adapter`, `WEAVE-error`: an id of dots alone names no path
/// segment, so it is `NotHeld` and nothing is sent.
#[rstest]
#[case::one_dot(".")]
#[case::two_dots("..")]
fn weave_adapter_an_id_of_dots_is_not_held_and_nothing_is_sent(#[case] id: &str) {
    let stood = Stood::up();
    let at = stood.here();

    let failed = (
        reason(stood.port().record(&at, id)),
        reason(stood.port().patch(&at, id, &words("again"))),
    );

    assert_eq!(
        (failed, stood.seen()),
        ((Some(Reason::NotHeld), Some(Reason::NotHeld)), Vec::new())
    );
}

/// `WEAVE-adapter`: a weave that names no token variable is sent no
/// `Authorization`; the stand-in asks a token, so it refuses, which is
/// `Unauthorized`.
#[test]
fn weave_adapter_a_weave_with_no_token_variable_is_sent_no_token() {
    let stood = Stood::up();
    let at = Running::at(&stood.address, None);

    let failed = reason(stood.port().weave(&at));

    assert_eq!(
        (failed, stood.seen()),
        (
            Some(Reason::Unauthorized),
            vec![seen("GET", "/weave", false, None)]
        )
    );
}

/// `WEAVE-error`: a token variable that is not set, or is empty, is
/// `NoToken`, and nothing is sent.
#[rstest]
#[case::not_set(MISSING)]
#[case::empty(EMPTY)]
fn weave_error_a_missing_or_empty_token_is_no_token_and_nothing_is_sent(#[case] variable: &str) {
    let stood = Stood::up();
    let at = Running::at(&stood.address, Some(variable));

    let failed = reason(stood.port().weave(&at));

    assert_eq!((failed, stood.seen()), (Some(Reason::NoToken), Vec::new()));
}

/// A call over the adapter, for its error.
type Call = fn(&dyn Weave, &Running) -> Option<WeaveError>;

/// `WEAVE-bounds`: a message over its largest size on the way out is
/// `TooLarge`, and nothing is sent.
#[rstest]
#[case::a_record(|port: &dyn Weave, at: &Running| port.post(at, &Post::to_start(words(&"x".repeat(BODY_BYTES)), "k1")).err())]
#[case::a_patch(|port: &dyn Weave, at: &Running| port.patch(at, "1", &words(&"x".repeat(BODY_BYTES))).err())]
#[case::a_record_id(|port: &dyn Weave, at: &Running| port.record(at, &"i".repeat(ID_BYTES + 1)).err())]
#[case::a_patched_id(|port: &dyn Weave, at: &Running| port.patch(at, &"i".repeat(ID_BYTES + 1), &Fields::new()).err())]
#[case::a_states_name(|port: &dyn Weave, at: &Running| port.records(at, &"s".repeat(STATE_BYTES + 1)).err())]
fn weave_bounds_a_message_over_its_size_is_not_sent(#[case] call: Call) {
    let stood = Stood::up();

    let failed = call(stood.port(), &stood.here()).map(|error| error.reason());

    assert_eq!((failed, stood.seen()), (Some(Reason::TooLarge), Vec::new()));
}

fn said(value: &Value) -> Vec<u8> {
    value.to_string().into_bytes()
}

fn a_record_said(state: &str, since: &str) -> Value {
    json!({ "id": "1", "state": state, "since": since, "record": {} })
}

fn get_health(port: &dyn Weave, at: &Running) -> Option<WeaveError> {
    port.health(at).err()
}

fn get_weave(port: &dyn Weave, at: &Running) -> Option<WeaveError> {
    port.weave(at).err()
}

fn post_to_start(port: &dyn Weave, at: &Running) -> Option<WeaveError> {
    port.post(at, &Post::to_start(Fields::new(), "k1")).err()
}

fn post_to_state(port: &dyn Weave, at: &Running) -> Option<WeaveError> {
    port.post(at, &Post::to_state(Fields::new(), "k1", "beta"))
        .err()
}

fn get_record(port: &dyn Weave, at: &Running) -> Option<WeaveError> {
    port.record(at, "1").err()
}

fn patch_record(port: &dyn Weave, at: &Running) -> Option<WeaveError> {
    port.patch(at, "1", &Fields::new()).err()
}

fn get_records(port: &dyn Weave, at: &Running) -> Option<WeaveError> {
    port.records(at, "alpha").err()
}

/// `WEAVE-error`, `WEAVE-bounds`: what a running weave answers becomes
/// exactly one reason: a status by what the call asked about, an answer
/// that is not what the call answers `Unreadable`, and an answer over a
/// size `TooLarge`.
#[rstest]
#[case::health_with_no_build(get_health as Call, 200, said(&json!({ "status": "pass" })), Reason::Unreadable)]
#[case::health_with_a_long_build(get_health as Call, 200, said(&json!({ "releaseId": "b".repeat(201), "version": 0.1, "weave": { "name": "n", "sha256": "" } })), Reason::TooLarge)]
#[case::health_refused(get_health as Call, 503, Vec::new(), Reason::Refused)]
#[case::no_weave_to_serve(get_weave as Call, 404, said(&json!({ "error": "this stol was handed its parts, and no weave" })), Reason::Refused)]
#[case::a_post_with_no_id(post_to_start as Call, 201, said(&json!({})), Reason::Unreadable)]
#[case::a_post_with_a_long_id(post_to_start as Call, 201, said(&json!({ "id": "i".repeat(129) })), Reason::TooLarge)]
#[case::a_post_the_gate_refused(post_to_start as Call, 422, said(&json!({ "error": "the gate refused it" })), Reason::Refused)]
#[case::a_post_to_no_such_state(post_to_state as Call, 422, said(&json!({ "error": "no such state" })), Reason::NoSuchState)]
#[case::a_post_too_large_there(post_to_start as Call, 413, b"length limit exceeded".to_vec(), Reason::TooLarge)]
#[case::a_post_not_found(post_to_start as Call, 404, Vec::new(), Reason::Refused)]
#[case::a_record_with_no_time(get_record as Call, 200, said(&a_record_said("alpha", "yesterday")), Reason::Unreadable)]
#[case::a_record_in_a_long_state(get_record as Call, 200, said(&a_record_said(&"s".repeat(201), "2026-12-10T09:30:00.000Z")), Reason::TooLarge)]
#[case::a_record_that_is_a_list(get_record as Call, 200, said(&json!([])), Reason::Unreadable)]
#[case::a_record_not_held(get_record as Call, 404, Vec::new(), Reason::NotHeld)]
#[case::a_get_is_never_busy(get_record as Call, 409, Vec::new(), Reason::Refused)]
#[case::a_patch_not_held(patch_record as Call, 404, Vec::new(), Reason::NotHeld)]
#[case::a_patch_while_busy(patch_record as Call, 409, Vec::new(), Reason::Busy)]
#[case::a_patch_unreadable_there(patch_record as Call, 400, b"not a JSON object".to_vec(), Reason::Refused)]
#[case::records_that_are_no_list(get_records as Call, 200, said(&json!({})), Reason::Unreadable)]
#[case::records_with_no_time(get_records as Call, 200, said(&json!([a_record_said("alpha", "")])), Reason::Unreadable)]
#[case::records_of_no_such_state(get_records as Call, 422, Vec::new(), Reason::NoSuchState)]
#[case::the_store_failed(get_records as Call, 500, said(&json!({ "error": "record store: locked" })), Reason::Refused)]
#[case::the_token_refused(get_records as Call, 401, Vec::new(), Reason::Unauthorized)]
fn weave_error_an_answer_becomes_exactly_one_reason(
    #[case] call: Call,
    #[case] status: u16,
    #[case] body: Vec<u8>,
    #[case] want: Reason,
) {
    let stood = Stood::answering(Canned::Whole(status, body));

    let failed = call(stood.port(), &stood.here()).map(|error| error.reason());

    assert_eq!(failed, Some(want));
}

/// `WEAVE-error`: a refusal's text holds the status and the running weave's
/// own words, from its JSON error or from its line of text.
#[rstest]
#[case::a_json_error(said(&json!({ "error": "the gate refused it" })), "the running weave answered 422: the gate refused it")]
#[case::a_line_of_text(b"Failed to parse\nthe body".to_vec(), "the running weave answered 422: Failed to parse the body")]
fn weave_error_a_refusals_text_holds_the_weaves_words(#[case] body: Vec<u8>, #[case] want: &str) {
    let stood = Stood::answering(Canned::Whole(422, body));

    let error = post_to_start(stood.port(), &stood.here()).expect("a refusal");

    assert_eq!(error.text(), want);
}

/// `WEAVE-bounds`: an answer that says no length and runs past 2 MiB is
/// `TooLarge`, and the adapter reads no further.
#[test]
fn weave_bounds_an_answer_with_no_length_said_is_read_no_further_than_its_size() {
    let stood = Stood::answering(Canned::Streamed(vec![b' '; ANSWER_BYTES + 1]));

    let failed = get_weave(stood.port(), &stood.here()).map(|error| error.reason());

    assert_eq!(failed, Some(Reason::TooLarge));
}

/// `WEAVE-bounds`: an answer of exactly 2 MiB with no length said is read
/// whole.
#[test]
fn weave_bounds_an_answer_at_its_size_is_read_whole() {
    let stood = Stood::answering(Canned::Streamed(vec![b' '; ANSWER_BYTES]));

    let written = stood.port().weave(&stood.here());

    assert_eq!(written.map(|written| written.len()), Ok(ANSWER_BYTES));
}

/// `WEAVE-error`: an answer whose body ends before it is whole is
/// `Unreadable`.
#[test]
fn weave_error_an_answer_that_ends_early_is_unreadable() {
    let stood = Stood::answering(Canned::Broken);

    let failed = post_to_start(stood.port(), &stood.here()).map(|error| error.reason());

    assert_eq!(failed, Some(Reason::Unreadable));
}

/// `WEAVE-error`: an address that is no `http` or `https` URL is
/// `Unreachable`, and nothing is sent.
#[rstest]
#[case::no_url("not an address")]
#[case::another_scheme("ftp://127.0.0.1/weave")]
#[case::no_host("mailto:someone")]
fn weave_error_an_address_that_is_no_http_url_is_unreachable(#[case] address: &str) {
    let stood = Stood::up();

    let failed = get_weave(stood.port(), &Running::at(address, None)).map(|error| error.reason());

    assert_eq!(
        (failed, stood.seen()),
        (Some(Reason::Unreachable), Vec::new())
    );
}

/// `WEAVE-adapter`: a request goes only to the weave's address. A redirect
/// is `Refused` and is not followed: the other address gets no request.
#[test]
fn weave_adapter_a_redirect_is_refused_and_not_followed() {
    let other = Stood::up();
    let stood = Stood::answering(Canned::Redirect(format!("{}/weave", other.address)));

    let failed = get_weave(stood.port(), &stood.here()).map(|error| error.reason());

    assert_eq!((failed, other.seen()), (Some(Reason::Refused), Vec::new()));
}

/// `WEAVE-adapter`: over a client that does follow a redirect, which the
/// composition root must not hand it, the adapter still refuses the answer
/// of another address.
#[test]
fn weave_adapter_an_answer_from_another_address_is_refused() {
    let other = Stood::answering(Canned::Whole(200, WRITTEN.to_vec()));
    let stood = Stood::over(reqwest::Client::new());
    *locked(&stood.far.canned) = Some(Canned::Redirect(format!("{}/weave", other.address)));

    let failed = get_weave(stood.port(), &stood.here()).map(|error| error.reason());

    assert_eq!(failed, Some(Reason::Refused));
}

/// `WEAVE-timeout`: the adapter's longest wait is ten seconds, and is only
/// ever made shorter.
#[rstest]
#[case::shorter(Duration::from_secs(2), Duration::from_secs(2))]
#[case::longer(Duration::from_secs(60), LONGEST_WAIT)]
fn weave_timeout_the_longest_wait_is_ten_seconds_or_less(
    #[case] asked: Duration,
    #[case] want: Duration,
) {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let adapter = HttpWeave::new(client().expect("a client"), runtime.handle().clone(), env());

    let waits = (
        adapter.longest_wait(),
        adapter.waiting_at_most(asked).longest_wait(),
    );

    assert_eq!(waits, (LONGEST_WAIT, want));
}

/// `WEAVE-timeout`: a client with a shorter wait of its own still fails as
/// `TimedOut`.
#[test]
fn weave_timeout_a_clients_own_shorter_wait_is_timed_out() {
    let hasty = reqwest::Client::builder()
        .timeout(Duration::from_millis(200))
        .build()
        .expect("a client");
    let stood = Stood::over(hasty);
    stood.trouble(Reason::TimedOut);

    let failed = get_weave(stood.port(), &stood.here()).map(|error| error.reason());

    assert_eq!(failed, Some(Reason::TimedOut));
}

/// `WEAVE-error`, `WEAVE-token`: an error holds no token, whatever the
/// trouble.
#[rstest]
#[case::unauthorized(Reason::Unauthorized)]
#[case::unreachable(Reason::Unreachable)]
#[case::timed_out(Reason::TimedOut)]
#[case::refused(Reason::Refused)]
fn weave_error_an_error_holds_no_token(#[case] trouble: Reason) {
    let stood = Stood::up();
    stood.trouble(trouble);

    let error = get_weave(stood.port(), &stood.at()).expect("a call in trouble fails");

    assert_eq!(
        (error.reason(), error.to_string().contains(TOKEN)),
        (trouble, false)
    );
}

/// The server finds a port free on loopback for an approved weave the call
/// gave no port, and lets it go (`WEAVE-propose-apply`).
#[test]
fn a_free_port_is_one_the_program_may_bind() {
    let port = free_port().expect("a free port");
    assert_ne!(port, 0);
    drop(std::net::TcpListener::bind(("127.0.0.1", port)).expect("the port is free"));
}
