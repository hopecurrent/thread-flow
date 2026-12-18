// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The protocol (`src/protocol.rs`): `parse_intent` and its bounds, the text
//! check, the one error shape, `cut`, and the JSON every intent and view
//! takes, tag by tag as `app/generated/*.ts` shows it.

mod common;

use common::{Seeded, round_trip};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::fmt::Debug;
use thread_flow_protocol::{
    Action, ActionKind, AttentionView, CardLink, CardRow, CardView, Decision, DoerChoice,
    ErrorKind, Failed, HelpView, HistoryKind, HistoryLine, Intent, LIMITS, LineWriter, ListView,
    LogLine, NewView, Owed, Permission, PermissionRow, Proposal, Readiness, Reporting, RunState,
    StateName, VERSION, View, ViewRef, Who, check_text, cut, failed, parse_intent,
};
use thread_flow_service::permissions::NAME_BYTES;

fn parse(value: &Value) -> Result<Intent, Failed> {
    parse_intent(value.to_string().as_bytes())
}

fn kind_of_error(value: &Value) -> ErrorKind {
    parse(value).expect_err("the intent is refused").error
}

fn new_card(what: &str, waits_on: usize, request: &str) -> Value {
    json!({
        "kind": "new-card",
        "what": what,
        "doer": "person",
        "waits_on": (0..waits_on).collect::<Vec<_>>(),
        "request": request,
    })
}

fn card_view() -> CardView {
    CardView {
        number: 3,
        what: String::from("write the notes"),
        state: StateName::ReportedDone,
        doer: Who::Character {
            name: String::from("helper"),
        },
        requester: Who::Person,
        result: Some(String::from("written")),
        offer: Some(String::from("by friday")),
        added: String::from("2026-11-21T12:00:00Z"),
        lineage: vec![String::from("the meeting")],
        waits_on: vec![CardLink {
            number: 1,
            what: String::from("book the room"),
            state: StateName::Accepted,
        }],
        waited_by: Vec::new(),
        owed: Some(Owed::YesToWork),
        ready: Readiness::Ready,
        actions: vec![Action::Accept, Action::Reject],
        reporting: Reporting::None,
        run: RunState::Idle,
        proposals: vec![Proposal {
            ask: String::from("7"),
            action: ActionKind::Send,
            tool: String::from("email"),
            summary: String::from("email bob: Hello"),
        }],
        scripts: Vec::new(),
        log: vec![LogLine {
            writer: LineWriter::Character,
            text: String::from("done"),
        }],
        log_more: 2,
        explaining: false,
        history: vec![HistoryLine {
            at: String::from("2026-11-21T12:00:00Z"),
            who: Who::Person,
            event: HistoryKind::Added,
            doer_event: false,
        }],
        history_more: 0,
        brief: String::from("the brief"),
        needs: vec![String::from("writes text")],
        branch: None,
        head: None,
        gate: None,
        change: None,
        merge: None,
        wait: None,
        last_event: None,
        event: None,
        weave: None,
        first: None,
        weaves: Vec::new(),
        evidence: Some(String::from("folder/a.rs@abc:1-2")),
        draft: None,
        cost: None,
        attention: AttentionView::default(),
        parts: Vec::new(),
        asked: None,
        partial: None,
        waiting: false,
    }
}

#[test]
fn the_protocol_is_version_one() {
    assert_eq!(VERSION, 1);
}

/// The service checks an intent's shape and sizes at the door, and these are the
/// documented bounds (`CORE-check`).
#[test]
fn the_limits_in_force_are_the_documented_sizes() {
    assert_eq!(LIMITS.intent_bytes, 16_384);
    assert_eq!(LIMITS.text_bytes, 1000);
    assert_eq!(LIMITS.rows, 200);
    assert_eq!(LIMITS.log_lines, 200);
    assert_eq!(LIMITS.waits_on, 16);
    assert_eq!(LIMITS.request_bytes, 64);
}

#[test]
fn parse_intent_reads_show_for_each_screen() {
    [
        ("list", ViewRef::List),
        ("new", ViewRef::New),
        ("help", ViewRef::Help),
    ]
    .into_iter()
    .for_each(|(name, view)| {
        let intent = parse(&json!({ "kind": "show", "view": { "kind": name } }));
        assert_eq!(intent, Ok(Intent::Show { view }));
    });
    let card = parse(&json!({ "kind": "show", "view": { "kind": "card", "number": 4 } }));
    assert_eq!(
        card,
        Ok(Intent::Show {
            view: ViewRef::Card { number: 4 }
        })
    );
}

#[test]
fn parse_intent_reads_a_new_card() {
    let intent = parse(&json!({
        "kind": "new-card", "what": "call bob", "doer": "character", "waits_on": [1, 2], "request": "k1",
    }));
    assert_eq!(
        intent,
        Ok(Intent::NewCard {
            what: String::from("call bob"),
            doer: DoerChoice::Character,
            waits_on: vec![1, 2],
            request: String::from("k1"),
        })
    );
}

#[test]
fn parse_intent_reads_a_move() {
    let intent = parse(&json!({ "kind": "move", "card": 2, "action": "withdraw" }));
    assert_eq!(
        intent,
        Ok(Intent::Move {
            card: 2,
            action: Action::Withdraw
        })
    );
}

#[test]
fn parse_intent_reads_a_report() {
    let intent = parse(&json!({ "kind": "report", "card": 2, "result": "sent" }));
    assert_eq!(
        intent,
        Ok(Intent::Report {
            card: 2,
            result: String::from("sent")
        })
    );
}

#[test]
fn parse_intent_reads_a_decide() {
    let intent = parse(&json!({ "kind": "decide", "card": 2, "ask": "9", "decision": "refuse" }));
    assert_eq!(
        intent,
        Ok(Intent::Decide {
            card: 2,
            ask: String::from("9"),
            decision: Decision::Refuse
        })
    );
}

#[test]
fn parse_intent_reads_a_stop() {
    let intent = parse(&json!({ "kind": "stop", "card": 2 }));
    assert_eq!(intent, Ok(Intent::Stop { card: 2 }));
    assert_eq!(
        parse(&json!({ "kind": "explain", "card": 2 })),
        Ok(Intent::Explain { card: 2 })
    );
    [
        json!({ "kind": "explain" }),
        json!({ "kind": "explain", "card": -1 }),
        json!({ "kind": "explain", "card": "1" }),
    ]
    .into_iter()
    .for_each(|bad| {
        assert!(parse(&bad).is_err(), "{bad}");
    });
}

#[test]
fn parse_intent_reads_a_thread_into_a_card() {
    let intent = parse(&json!({
        "kind": "from-thread", "account": "work", "id": "bridge", "request": "k1",
    }));
    assert_eq!(
        intent,
        Ok(Intent::FromThread {
            account: String::from("work"),
            id: String::from("bridge"),
            request: String::from("k1"),
        })
    );
    [
        json!({ "kind": "from-thread", "id": "bridge", "request": "k1" }),
        json!({ "kind": "from-thread", "account": "", "id": "bridge", "request": "k1" }),
        json!({ "kind": "from-thread", "account": "work", "id": "", "request": "k1" }),
        json!({ "kind": "from-thread", "account": "work", "id": "bridge" }),
        json!({ "kind": "from-thread", "account": "work", "id": "bridge", "request": "" }),
    ]
    .into_iter()
    .for_each(|value| {
        assert_eq!(kind_of_error(&value), ErrorKind::BadIntent, "{value}");
    });
}

#[test]
fn parse_intent_refuses_bytes_that_are_not_json() {
    [
        &b""[..],
        b"{",
        b"not json",
        b"\xff\xfe",
        b"[]",
        b"null",
        b"3",
    ]
    .into_iter()
    .for_each(|bytes| {
        let refused = parse_intent(bytes).expect_err("not an intent");
        assert_eq!(refused.error, ErrorKind::BadIntent, "{bytes:?}");
    });
}

#[test]
fn parse_intent_refuses_a_kind_it_does_not_know() {
    assert_eq!(
        kind_of_error(&json!({ "kind": "erase-everything" })),
        ErrorKind::BadIntent
    );
    assert_eq!(
        kind_of_error(&json!({ "kind": "Show", "view": { "kind": "list" } })),
        ErrorKind::BadIntent
    );
    assert_eq!(kind_of_error(&json!({})), ErrorKind::BadIntent);
}

#[test]
fn parse_intent_refuses_a_missing_field() {
    [
        json!({ "kind": "show" }),
        json!({ "kind": "show", "view": { "kind": "card" } }),
        json!({ "kind": "new-card", "what": "x", "doer": "person", "waits_on": [] }),
        json!({ "kind": "new-card", "what": "x", "doer": "person", "request": "k" }),
        json!({ "kind": "new-card", "doer": "person", "waits_on": [], "request": "k" }),
        json!({ "kind": "move", "card": 1 }),
        json!({ "kind": "move", "action": "accept" }),
        json!({ "kind": "report", "card": 1 }),
        json!({ "kind": "decide", "card": 1, "ask": "1" }),
        json!({ "kind": "stop" }),
    ]
    .into_iter()
    .for_each(|value| {
        assert_eq!(kind_of_error(&value), ErrorKind::BadIntent, "{value}");
    });
}

#[test]
fn parse_intent_refuses_a_field_of_the_wrong_type() {
    [
        json!({ "kind": "stop", "card": -1 }),
        json!({ "kind": "stop", "card": "1" }),
        json!({ "kind": "stop", "card": 1.5 }),
        json!({ "kind": "move", "card": 1, "action": "counter" }),
        json!({ "kind": "decide", "card": 1, "ask": 1, "decision": "allow" }),
        json!({ "kind": "decide", "card": 1, "ask": "1", "decision": "maybe" }),
        json!({ "kind": "new-card", "what": 5, "doer": "person", "waits_on": [], "request": "k" }),
        json!({ "kind": "new-card", "what": "x", "doer": "nobody", "waits_on": [], "request": "k" }),
        json!({ "kind": "new-card", "what": "x", "doer": "person", "waits_on": [-1], "request": "k" }),
    ]
    .into_iter()
    .for_each(|value| {
        assert_eq!(kind_of_error(&value), ErrorKind::BadIntent, "{value}");
    });
}

/// An intent of exactly the largest size fits the door, and one byte more does not
/// (`CORE-check`).
#[test]
fn parse_intent_takes_an_intent_of_exactly_intent_bytes() {
    let mut bytes = json!({ "kind": "stop", "card": 1 })
        .to_string()
        .into_bytes();
    bytes.resize(LIMITS.intent_bytes, b' ');
    assert_eq!(parse_intent(&bytes), Ok(Intent::Stop { card: 1 }));
}

#[test]
fn parse_intent_refuses_an_intent_one_byte_over_intent_bytes() {
    let mut bytes = json!({ "kind": "stop", "card": 1 })
        .to_string()
        .into_bytes();
    bytes.resize(LIMITS.intent_bytes + 1, b' ');
    let refused = parse_intent(&bytes).expect_err("too large");
    assert_eq!(refused.error, ErrorKind::BadIntent);
    assert_eq!(refused.text, "the intent is too large");
}

#[test]
fn task_terms_parse_intent_takes_a_new_cards_text_of_one_byte_and_of_text_bytes() {
    assert!(parse(&new_card("x", 0, "k")).is_ok());
    assert!(parse(&new_card(&"x".repeat(LIMITS.text_bytes), 0, "k")).is_ok());
}

#[test]
fn task_terms_parse_intent_refuses_a_new_cards_text_one_byte_over_text_bytes() {
    let value = new_card(&"x".repeat(LIMITS.text_bytes + 1), 0, "k");
    assert_eq!(kind_of_error(&value), ErrorKind::BadText);
}

#[test]
fn task_terms_parse_intent_refuses_a_new_cards_empty_text() {
    assert_eq!(kind_of_error(&new_card("", 0, "k")), ErrorKind::BadText);
}

#[test]
fn task_terms_parse_intent_counts_a_text_in_bytes_not_characters() {
    // 501 two-byte characters are 1,002 bytes.
    let value = new_card(&"é".repeat(501), 0, "k");
    assert_eq!(kind_of_error(&value), ErrorKind::BadText);
    assert!(parse(&new_card(&"é".repeat(500), 0, "k")).is_ok());
}

#[test]
fn parse_intent_takes_a_new_card_that_waits_on_the_most_cards() {
    assert!(parse(&new_card("x", LIMITS.waits_on, "k")).is_ok());
}

#[test]
fn parse_intent_refuses_a_new_card_that_waits_on_one_card_too_many() {
    let value = new_card("x", LIMITS.waits_on + 1, "k");
    assert_eq!(kind_of_error(&value), ErrorKind::BadIntent);
}

#[test]
fn parse_intent_takes_a_request_key_of_one_byte_and_of_request_bytes() {
    assert!(parse(&new_card("x", 0, "k")).is_ok());
    assert!(parse(&new_card("x", 0, &"k".repeat(LIMITS.request_bytes))).is_ok());
}

#[test]
fn parse_intent_refuses_a_request_key_one_byte_over_request_bytes() {
    let value = new_card("x", 0, &"k".repeat(LIMITS.request_bytes + 1));
    assert_eq!(kind_of_error(&value), ErrorKind::BadIntent);
}

#[test]
fn parse_intent_refuses_an_empty_request_key() {
    assert_eq!(kind_of_error(&new_card("x", 0, "")), ErrorKind::BadIntent);
}

#[test]
fn parse_intent_bounds_a_pick_doers_character_name() {
    let pick = |name: &str| {
        json!({
            "kind": "pick-doer",
            "card": 1,
            "doer": { "kind": "character", "name": name },
        })
    };
    assert!(parse(&pick("x")).is_ok());
    assert!(parse(&pick(&"x".repeat(NAME_BYTES))).is_ok());
    assert_eq!(kind_of_error(&pick("")), ErrorKind::BadIntent);
    assert_eq!(
        kind_of_error(&pick(&"x".repeat(NAME_BYTES + 1))),
        ErrorKind::BadIntent
    );
}

#[test]
fn task_terms_parse_intent_bounds_a_reports_result() {
    let report = |result: &str| json!({ "kind": "report", "card": 1, "result": result });
    assert!(parse(&report("x")).is_ok());
    assert!(parse(&report(&"x".repeat(LIMITS.text_bytes))).is_ok());
    assert_eq!(kind_of_error(&report("")), ErrorKind::BadText);
    assert_eq!(
        kind_of_error(&report(&"x".repeat(LIMITS.text_bytes + 1))),
        ErrorKind::BadText
    );
}

#[test]
fn parse_intent_bounds_a_decides_question_id() {
    let decide =
        |ask: &str| json!({ "kind": "decide", "card": 1, "ask": ask, "decision": "allow" });
    assert!(parse(&decide("1")).is_ok());
    assert!(parse(&decide(&"1".repeat(LIMITS.request_bytes))).is_ok());
    assert_eq!(kind_of_error(&decide("")), ErrorKind::BadIntent);
    assert_eq!(
        kind_of_error(&decide(&"1".repeat(LIMITS.request_bytes + 1))),
        ErrorKind::BadIntent
    );
}

#[test]
fn parse_intent_cuts_the_text_of_a_failure_to_text_bytes() {
    // A long unknown kind makes serde's message long.
    let value = json!({ "kind": "x".repeat(4000) });
    let refused = parse(&value).expect_err("unknown kind");
    assert!(refused.text.len() <= LIMITS.text_bytes);
}

#[test]
fn task_terms_check_text_takes_one_byte_and_text_bytes() {
    assert_eq!(check_text("x"), Ok(()));
    assert_eq!(check_text(&"x".repeat(LIMITS.text_bytes)), Ok(()));
}

#[test]
fn task_terms_check_text_refuses_an_empty_text() {
    let refused = check_text("").expect_err("empty");
    assert_eq!(refused.error, ErrorKind::BadText);
}

#[test]
fn task_terms_check_text_refuses_one_byte_over_text_bytes() {
    let refused = check_text(&"x".repeat(LIMITS.text_bytes + 1)).expect_err("too long");
    assert_eq!(refused.error, ErrorKind::BadText);
}

#[test]
fn failed_keeps_its_kind_and_a_short_text() {
    assert_eq!(
        failed(ErrorKind::NoSuchCard, "7"),
        Failed {
            error: ErrorKind::NoSuchCard,
            text: String::from("7")
        }
    );
}

#[test]
fn failed_cuts_a_long_text_to_text_bytes() {
    let long = "é".repeat(LIMITS.text_bytes);
    let it = failed(ErrorKind::Refused, &long);
    assert_eq!(it.text.len(), LIMITS.text_bytes);
    assert!(long.starts_with(&it.text));
}

#[test]
fn cut_leaves_a_text_that_fits_as_it_is() {
    assert_eq!(cut("", 0), "");
    assert_eq!(cut("abc", 3), "abc");
    assert_eq!(cut("abc", 100), "abc");
}

#[test]
fn cut_cuts_a_plain_text_to_exactly_the_bound() {
    assert_eq!(cut("abcdef", 4), "abcd");
    assert_eq!(cut("abcdef", 0), "");
}

#[test]
fn cut_steps_back_to_a_character_boundary() {
    // "é" is two bytes, "€" three, "🙂" four.
    assert_eq!(cut("éé", 3), "é");
    assert_eq!(cut("€", 2), "");
    assert_eq!(cut("a🙂", 4), "a");
    assert_eq!(cut("a🙂", 5), "a🙂");
}

#[test]
fn cut_never_splits_a_character_and_never_exceeds_its_bound() {
    let alphabet = ["a", "é", "€", "🙂", "\u{301}", " ", "\n", "日"];
    let mut seeded = Seeded::new(7);
    (0..300).for_each(|_| {
        let text: String = (0..seeded.below(24))
            .map(|_| alphabet[seeded.below(alphabet.len())])
            .collect();
        (0..=text.len() + 2).for_each(|most| {
            let short = cut(&text, most);
            assert!(short.len() <= most, "{text:?} cut to {most}");
            assert!(text.starts_with(&short), "{text:?} cut to {most}");
            // The cut keeps every whole character that fits.
            let next = text[short.len()..].chars().next();
            assert!(
                next.is_none_or(|c| short.len() + c.len_utf8() > most),
                "{text:?} cut to {most} could keep one more character"
            );
        });
    });
}

/// The service knows these seventeen intents, and each keeps its tag
/// (`CORE-intents`).
#[test]
fn c_generated_types_every_intent_keeps_its_value_and_its_kebab_case_tag() {
    round_trip(
        &Intent::Show {
            view: ViewRef::List,
        },
        &json!({ "kind": "show", "view": { "kind": "list" } }),
    );
    round_trip(
        &Intent::NewCard {
            what: String::from("x"),
            doer: DoerChoice::Character,
            waits_on: vec![0, 5],
            request: String::from("k"),
        },
        &json!({ "kind": "new-card", "what": "x", "doer": "character", "waits_on": [0, 5], "request": "k" }),
    );
    round_trip(
        &Intent::Move {
            card: 1,
            action: Action::Promise,
        },
        &json!({ "kind": "move", "card": 1, "action": "promise" }),
    );
    round_trip(
        &Intent::Report {
            card: 1,
            result: String::from("r"),
        },
        &json!({ "kind": "report", "card": 1, "result": "r" }),
    );
    round_trip(
        &Intent::Decide {
            card: 1,
            ask: String::from("9"),
            decision: Decision::Allow,
        },
        &json!({ "kind": "decide", "card": 1, "ask": "9", "decision": "allow" }),
    );
    round_trip(
        &Intent::Stop { card: 1 },
        &json!({ "kind": "stop", "card": 1 }),
    );
    round_trip(
        &Intent::FromThread {
            account: String::from("work"),
            id: String::from("bridge"),
            request: String::from("k"),
        },
        &json!({ "kind": "from-thread", "account": "work", "id": "bridge", "request": "k" }),
    );
}

/// The service sends these fourteen views, and each keeps its tag (`CORE-views`).
#[test]
fn c_generated_types_every_view_ref_keeps_its_tag() {
    round_trip(&ViewRef::List, &json!({ "kind": "list" }));
    round_trip(
        &ViewRef::Card { number: 2 },
        &json!({ "kind": "card", "number": 2 }),
    );
    round_trip(&ViewRef::New, &json!({ "kind": "new" }));
    round_trip(&ViewRef::Help, &json!({ "kind": "help" }));
}

#[test]
fn c_generated_types_the_list_view_keeps_its_value_and_its_tag() {
    let row = CardRow {
        number: 0,
        what: String::from("x"),
        state: StateName::Requested,
        doer: Who::Person,
        owed: Some(Owed::Answer),
        ready: Readiness::Ready,
        waiting: 2,
        run: RunState::Idle,
        queued_ahead: None,
    };
    let view = View::List(ListView {
        cards: vec![row],
        more: 1,
        ended: 3,
        advice: thread_flow_protocol::AdviceView::default(),
        attention: AttentionView::default(),
    });
    round_trip(
        &view,
        &json!({
            "kind": "list",
            "cards": [{
                "number": 0, "what": "x", "state": "requested", "doer": { "kind": "person" },
                "owed": "answer", "ready": "ready", "waiting": 2, "run": "idle",
            }],
            "more": 1,
            "ended": 3,
            "advice": { "rows": [] },
            "attention": { "rows": [], "working": 0, "more": 0 },
        }),
    );
}

#[test]
fn c_generated_types_a_row_that_owes_nothing_has_no_owed_field() {
    let row = CardRow {
        number: 0,
        what: String::from("x"),
        state: StateName::Promised,
        doer: Who::Character {
            name: String::from("helper"),
        },
        owed: None,
        ready: Readiness::Waits,
        waiting: 0,
        run: RunState::Working,
        queued_ahead: None,
    };
    round_trip(
        &row,
        &json!({
            "number": 0, "what": "x", "state": "promised",
            "doer": { "kind": "character", "name": "helper" },
            "ready": "waits", "waiting": 0, "run": "working",
        }),
    );
}

#[test]
fn c_generated_types_the_card_view_keeps_its_value_and_its_tag() {
    let view = View::Card(Box::new(card_view()));
    round_trip(
        &view,
        &json!({
            "kind": "card",
            "number": 3,
            "what": "write the notes",
            "state": "reported-done",
            "doer": { "kind": "character", "name": "helper" },
            "requester": { "kind": "person" },
            "result": "written",
            "offer": "by friday",
            "added": "2026-11-21T12:00:00Z",
            "lineage": ["the meeting"],
            "waits_on": [{ "number": 1, "what": "book the room", "state": "accepted" }],
            "waited_by": [],
            "owed": "yes-to-work",
            "ready": "ready",
            "actions": ["accept", "reject"],
            "reporting": "none",
            "run": "idle",
            "proposals": [{ "ask": "7", "action": "send", "tool": "email", "summary": "email bob: Hello" }],
            "scripts": [],
            "log": [{ "writer": "character", "text": "done" }],
            "log_more": 2,
            "explaining": false,
            "history": [{
                "at": "2026-11-21T12:00:00Z",
                "who": { "kind": "person" },
                "event": { "kind": "added" },
                "doer_event": false,
            }],
            "history_more": 0,
            "brief": "the brief",
            "needs": ["writes text"],
            "evidence": "folder/a.rs@abc:1-2",
            "attention": { "rows": [], "working": 0, "more": 0 },
            "parts": [],
        }),
    );
}

#[test]
fn c_generated_types_a_card_view_leaves_out_what_it_does_not_have() {
    let card = CardView {
        result: None,
        offer: None,
        owed: None,
        ..card_view()
    };
    let json = serde_json::to_value(View::Card(Box::new(card.clone()))).expect("it serializes");
    ["result", "offer", "owed"].into_iter().for_each(|absent| {
        assert!(json.get(absent).is_none(), "{absent} is left out");
    });
    let back: View = serde_json::from_value(json).expect("it deserializes");
    assert_eq!(back, View::Card(Box::new(card)));
}

#[test]
fn c_generated_types_the_new_view_keeps_its_value_and_its_tag() {
    let view = View::New(NewView {
        text_bytes: 1000,
        candidates: vec![CardLink {
            number: 0,
            what: String::from("x"),
            state: StateName::Countered,
        }],
        waits_on_most: 16,
        character: RunState::NoModel,
        attention: AttentionView::default(),
    });
    round_trip(
        &view,
        &json!({
            "kind": "new", "text_bytes": 1000,
            "candidates": [{ "number": 0, "what": "x", "state": "countered" }],
            "waits_on_most": 16, "character": "no-model",
            "attention": { "rows": [], "working": 0, "more": 0 },
        }),
    );
}

/// A help view with one permission and a model, for the two tests below.
fn help_view() -> View {
    View::Help(HelpView {
        version: String::from("0.1.0"),
        text_bytes: 1000,
        characters_most: 2,
        permissions: vec![PermissionRow {
            action: ActionKind::CallAi,
            permission: Permission::Alone,
        }],
        model: Some(String::from("anthropic/claude-x")),
    })
}

#[test]
fn c_generated_types_the_help_view_keeps_its_value_and_its_tag() {
    let view = help_view();
    round_trip(
        &view,
        &json!({
            "kind": "help", "version": "0.1.0", "text_bytes": 1000, "characters_most": 2,
            "permissions": [{ "action": "call-ai", "permission": "alone" }],
            "model": "anthropic/claude-x",
        }),
    );
}

#[test]
fn c_generated_types_the_help_view_as_a_snapshot() {
    insta::assert_json_snapshot!(help_view());
}

#[test]
fn c_generated_types_a_help_view_with_no_model_has_no_model_field() {
    let view = View::Help(HelpView {
        version: String::from("0.1.0"),
        text_bytes: 1000,
        characters_most: 2,
        permissions: Vec::new(),
        model: None,
    });
    round_trip(
        &view,
        &json!({
            "kind": "help", "version": "0.1.0", "text_bytes": 1000, "characters_most": 2,
            "permissions": [],
        }),
    );
}

#[test]
fn c_generated_types_go_changed_and_failed_keep_their_values_and_tags() {
    round_trip(
        &View::Go {
            view: ViewRef::Card { number: 1 },
        },
        &json!({ "kind": "go", "view": { "kind": "card", "number": 1 } }),
    );
    round_trip(&View::Changed, &json!({ "kind": "changed" }));
    round_trip(
        &View::Failed(failed(ErrorKind::BrokenStore, "why")),
        &json!({ "kind": "failed", "error": "broken-store", "text": "why" }),
    );
}

#[test]
fn c_generated_types_every_plain_name_is_kebab_case() {
    fn names<T: Serialize + DeserializeOwned + PartialEq + Debug>(pairs: &[(T, &str)]) {
        pairs.iter().for_each(|(value, name)| {
            round_trip(value, &json!(name));
        });
    }
    names(&[
        (Action::Promise, "promise"),
        (Action::Decline, "decline"),
        (Action::Release, "release"),
        (Action::Withdraw, "withdraw"),
        (Action::Accept, "accept"),
        (Action::Reject, "reject"),
    ]);
    names(&[
        (ActionKind::CallAi, "call-ai"),
        (ActionKind::Send, "send"),
        (ActionKind::WriteEntry, "write-entry"),
        (ActionKind::ChangeDefinition, "change-definition"),
        (ActionKind::Erase, "erase"),
        (ActionKind::ReadSource, "read-source"),
        (ActionKind::ChangeFile, "change-file"),
        (ActionKind::Publish, "publish"),
        (ActionKind::Schedule, "schedule"),
        (ActionKind::AccountOrMoney, "account-or-money"),
    ]);
    names(&[(Decision::Allow, "allow"), (Decision::Refuse, "refuse")]);
    names(&[
        (DoerChoice::Person, "person"),
        (DoerChoice::Character, "character"),
    ]);
    names(&[
        (ErrorKind::BadIntent, "bad-intent"),
        (ErrorKind::BadText, "bad-text"),
        (ErrorKind::NoSuchCard, "no-such-card"),
        (ErrorKind::Refused, "refused"),
        (ErrorKind::BrokenStore, "broken-store"),
        (ErrorKind::NoSuchAsk, "no-such-ask"),
    ]);
    names(&[
        (LineWriter::Person, "person"),
        (LineWriter::Character, "character"),
        (LineWriter::Tool, "tool"),
        (LineWriter::Check, "check"),
    ]);
    names(&[
        (Owed::Answer, "answer"),
        (Owed::YesToWork, "yes-to-work"),
        (Owed::YesToTerms, "yes-to-terms"),
        (Owed::YesToAction, "yes-to-action"),
    ]);
    names(&[
        (Permission::Alone, "alone"),
        (Permission::Propose, "propose"),
        (Permission::Never, "never"),
    ]);
    names(&[
        (Readiness::Ready, "ready"),
        (Readiness::Waits, "waits"),
        (Readiness::Ended, "ended"),
    ]);
    names(&[(Reporting::None, "none"), (Reporting::Result, "result")]);
    names(&[
        (RunState::Idle, "idle"),
        (RunState::Queued, "queued"),
        (RunState::Working, "working"),
        (RunState::Asks, "asks"),
        (RunState::NoModel, "no-model"),
        (RunState::HostDown, "host-down"),
    ]);
    names(&[
        (StateName::Requested, "requested"),
        (StateName::Countered, "countered"),
        (StateName::Promised, "promised"),
        (StateName::ReportedDone, "reported-done"),
        (StateName::Accepted, "accepted"),
        (StateName::Declined, "declined"),
        (StateName::Withdrawn, "withdrawn"),
        (StateName::Released, "released"),
        (StateName::Lapsed, "lapsed"),
    ]);
}

#[test]
fn c_generated_types_who_keeps_its_tags() {
    round_trip(&Who::Person, &json!({ "kind": "person" }));
    round_trip(
        &Who::Character {
            name: String::from("helper"),
        },
        &json!({ "kind": "character", "name": "helper" }),
    );
}
