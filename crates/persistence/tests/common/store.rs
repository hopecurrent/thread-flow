// SPDX-License-Identifier: LicenseRef-Proprietary
//! The contract every store keeps (`src/lib.rs`): the fake and the SQLite
//! adapter both pass it. It starts from an empty store, and holds only what
//! both stores do.

use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use thread_flow_domain::{
    assignment::{ClaimTo, Role, Rule, WaitOn, WakeTo},
    commitment::{Move, Party, Terms, What},
    entry::{Change, Entry, Writer},
    evidence::Evidence,
    graph::{Edge, TaskId},
    practice::{Practice, PracticeRef},
    resource::{BODY_BYTES, Kind, Resource, Source},
    task::{Doer, DoerId, DoneWhen, Sort},
    usage::{CallEnd, Caller, MicroUsd, ModelCall, ModelUse, Priced, Usage},
};
use thread_flow_ports::Store;

fn what(text: &str) -> What {
    What::new(text).expect("a short what")
}

fn terms(text: &str, by: Option<SystemTime>) -> Terms {
    Terms {
        what: what(text),
        by,
    }
}

fn at(secs: u64, nanos: u32) -> SystemTime {
    UNIX_EPOCH + Duration::new(secs, nanos)
}

fn entry(writer: Writer, secs: u64, change: Change) -> Entry {
    Entry {
        writer,
        at: at(secs, 0),
        change,
    }
}

fn id(n: u64) -> TaskId {
    TaskId::numbered(n)
}

fn character(name: &str) -> Writer {
    Writer::Character(name.to_owned())
}

fn model(name: &str) -> Doer {
    Doer::Character {
        model: name.to_owned(),
    }
}

/// Every kind of change, both kinds of writer, and the awkward values.
fn sample() -> Vec<Entry> {
    let p = || Writer::Person;
    let by = Some(at(1_800_000_000, 0));
    let odd = "naïve café \"quoted\" 'single' ' OR 1=1; -- \\ 日本語 😀";
    vec![
        entry(
            p(),
            1,
            Change::Add {
                terms: terms("plain", None),
                done_when: DoneWhen::Person,
                doer: Doer::Person,
            },
        ),
        entry(
            p(),
            1,
            Change::Draft {
                terms: terms("a draft with evidence", None),
                done_when: DoneWhen::Person,
                doer: Doer::Nobody,
                evidence: Some(Evidence::new("folder/a.rs@abc:1-2").expect("evidence")),
                author: Some(DoerId::Character {
                    name: String::from("auditor"),
                    model: String::from("sonnet"),
                }),
            },
        ),
        entry(
            character("scribe"),
            2,
            Change::Add {
                terms: terms("due soon", by),
                done_when: DoneWhen::Check,
                doer: model("sonnet"),
            },
        ),
        entry(
            character("larger"),
            3,
            Change::Add {
                terms: terms("big", None),
                done_when: DoneWhen::LargerTask,
                doer: Doer::Person,
            },
        ),
        entry(
            p(),
            4,
            Change::Link {
                from: id(0),
                kind: Edge::PartOf,
                to: id(2),
            },
        ),
        entry(
            p(),
            5,
            Change::Link {
                from: id(1),
                kind: Edge::WaitsOn,
                to: id(0),
            },
        ),
        entry(
            character(""),
            6,
            Change::Make {
                task: id(1),
                by: Party::Performer,
                mv: Move::Promise,
            },
        ),
        entry(
            p(),
            7,
            Change::Make {
                task: id(1),
                by: Party::Requester,
                mv: Move::Withdraw,
            },
        ),
        entry(
            p(),
            8,
            Change::Counter {
                task: id(0),
                offer: terms("later", by),
            },
        ),
        entry(
            p(),
            9,
            Change::Counter {
                task: id(0),
                offer: terms("sooner", None),
            },
        ),
        entry(
            p(),
            10,
            Change::ReportDone {
                task: id(0),
                result: what("it is done"),
            },
        ),
        entry(p(), 11, Change::Lapse { task: id(1) }),
        entry(
            p(),
            12,
            Change::GiveTo {
                task: id(0),
                doer: model("opus"),
            },
        ),
        entry(
            p(),
            13,
            Change::GiveTo {
                task: id(0),
                doer: Doer::Person,
            },
        ),
        entry(
            p(),
            14,
            Change::SortAs {
                task: id(2),
                sort: Sort::NotSorted,
            },
        ),
        entry(
            p(),
            15,
            Change::SortAs {
                task: id(2),
                sort: Sort::Concrete,
            },
        ),
        entry(
            p(),
            16,
            Change::SortAs {
                task: id(2),
                sort: Sort::Abstract,
            },
        ),
        entry(
            p(),
            17,
            Change::OwnPriority {
                task: id(0),
                priority: Some(-7),
            },
        ),
        entry(
            p(),
            18,
            Change::OwnPriority {
                task: id(0),
                priority: Some(7),
            },
        ),
        entry(
            p(),
            19,
            Change::OwnPriority {
                task: id(0),
                priority: None,
            },
        ),
        entry(p(), 20, Change::Spend { task: id(0), ms: 0 }),
        entry(
            p(),
            21,
            Change::Spend {
                task: id(0),
                ms: 123_456,
            },
        ),
        entry(
            character("Zoë \"Ünï\" 'q' – 日本語"),
            22,
            Change::Add {
                terms: terms(odd, None),
                done_when: DoneWhen::Person,
                doer: model("mödel \"x\""),
            },
        ),
        Entry {
            writer: p(),
            at: at(1_700_000_000, 123_456_789),
            change: Change::Lapse { task: id(2) },
        },
        Entry {
            writer: character("fine"),
            at: at(0, 1),
            change: Change::Counter {
                task: id(2),
                offer: terms("tiny", Some(at(5, 999_999_999))),
            },
        },
        entry(
            p(),
            23,
            Change::Practice {
                task: id(0),
                practice: PracticeRef {
                    practice: "practice".to_owned(),
                    version: 1,
                    routine: "routine".to_owned(),
                },
            },
        ),
        entry(
            p(),
            24,
            Change::Assign {
                card: id(0),
                doer: model("scribe"),
                role: Role::Doer,
                rule: Rule::new(String::from("the card's own doer")).expect("a short rule"),
            },
        ),
        entry(
            p(),
            25,
            Change::Claim {
                card: id(0),
                to: ClaimTo::Running,
            },
        ),
        entry(
            p(),
            26,
            Change::Wait {
                card: id(0),
                on: WaitOn::Person {
                    who: odd.to_owned(),
                },
                deadline: by,
                next_check: Some(Duration::from_secs(60)),
            },
        ),
        entry(
            p(),
            27,
            Change::Wake {
                card: id(0),
                to: WakeTo::Finished,
            },
        ),
        entry(p(), 28, Change::Finish { card: id(0) }),
        entry(p(), 29, Change::Fail { card: id(0) }),
        entry(p(), 30, Change::Release { card: id(0) }),
        entry(
            p(),
            31,
            Change::Block {
                card: id(0),
                rule: Rule::new(format!("DSP-blocked: no doer meets {odd}")).expect("a short rule"),
            },
        ),
        entry(
            p(),
            32,
            Change::Gate {
                card: id(0),
                folder: String::from("repo"),
                sha: String::from("abc123"),
                outcome: thread_flow_domain::entry::GateOutcome::Green,
                log_tail: format!("{odd}\nthe gate passed"),
            },
        ),
        entry(
            p(),
            33,
            Change::Gate {
                card: id(0),
                folder: String::from("repo"),
                sha: String::from("def456"),
                outcome: thread_flow_domain::entry::GateOutcome::Red,
                log_tail: String::from("the gate failed"),
            },
        ),
        entry(
            p(),
            34,
            Change::Merge {
                card: id(0),
                folder: String::from("repo"),
                branch: String::from("main"),
                sha: String::from("abc123"),
            },
        ),
    ]
}

/// Every store keeps the practice contract. `store` must be empty.
pub fn practice_contract(store: &mut dyn Store) {
    assert!(store.practices("workspace").expect("practices").is_empty());
    assert!(
        store
            .practice("workspace", "practice")
            .expect("practice")
            .is_none()
    );
    let first = practice("practice", "Practice", "workspace", at(1_800_000_000, 0));
    store.keep_practice(&first).expect("keep practice");
    assert_eq!(
        store.practice("workspace", "practice").expect("practice"),
        Some(first.clone())
    );
    assert_eq!(
        store.practices("workspace").expect("practices"),
        vec![first.clone()]
    );

    let second = practice("other", "Other", "workspace", at(1_800_000_001, 0));
    store.keep_practice(&second).expect("keep second");
    let mut all = store.practices("workspace").expect("practices");
    all.sort_by(|left, right| left.name.cmp(&right.name));
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].name, "Other");
    assert_eq!(all[1].name, "Practice");

    let same_name = practice("third", "Practice", "workspace", at(1_800_000_002, 0));
    assert!(
        store.keep_practice(&same_name).is_err(),
        "a second practice took a name another holds"
    );

    let renamed = practice("practice", "Renamed", "workspace", at(1_800_000_003, 0));
    store.keep_practice(&renamed).expect("rename");
    let read = store
        .practice("workspace", "practice")
        .expect("practice")
        .expect("one");
    assert_eq!(read.name, "Renamed");
    assert_eq!(
        read.created_at, first.created_at,
        "the creation time changed"
    );
    assert_eq!(read.updated_at, renamed.updated_at);

    store.remove_practice("workspace", "other").expect("remove");
    assert!(
        store
            .practice("workspace", "other")
            .expect("practice")
            .is_none()
    );
    store
        .remove_practice("workspace", "other")
        .expect("remove again");
    assert_eq!(store.practices("workspace").expect("practices").len(), 1);
}

fn practice(id: &str, name: &str, workspace: &str, at: SystemTime) -> Practice {
    Practice::new(
        Practice {
            id: id.to_owned(),
            name: name.to_owned(),
            version: 1,
            goal: "a practice for the contract".to_owned(),
            source: Source::User,
            workspace: workspace.to_owned(),
            roles: Vec::new(),
            templates: Vec::new(),
            resources: Vec::new(),
            policy: Vec::new(),
            routines: Vec::new(),
            created_at: at,
            updated_at: at,
        },
        at,
    )
    .expect("a practice")
}

/// Panics, with a message that says what broke, when `store` breaks the
/// contract. `store` must be empty.
///
/// The store only adds entries, keeps them in the order added, and gives each back
/// equal to the entry appended, its time to the nanosecond (`TASK-store`).
pub fn contract(store: &mut dyn Store) {
    let none = store.entries().expect("entries of an empty store");
    assert!(none.is_empty(), "a new store has an entry: {none:?}");

    let all = sample();
    all.iter().enumerate().for_each(|(n, e)| {
        store
            .append(e)
            .unwrap_or_else(|err| panic!("append {n} ({e:?}) failed: {err}"));
        let got = store.entries().expect("entries after an append");
        assert_eq!(
            got.len(),
            n + 1,
            "after append {n} the store holds {} entries",
            got.len()
        );
        assert_eq!(
            &got[n], e,
            "entry {n} does not come back equal to the one appended"
        );
    });

    let got = store.entries().expect("entries at the end");
    assert_eq!(got.len(), all.len(), "the store lost or added entries");
    got.iter().zip(&all).enumerate().for_each(|(n, (g, e))| {
        assert_eq!(g, e, "entry {n} is not at its place or not equal");
    });
    assert_eq!(
        store.entries().expect("a second read"),
        got,
        "reading changes what is read"
    );
    assert_ne!(
        character(""),
        Writer::Person,
        "the test's own character with an empty name must differ from the person"
    );
    assert!(
        got.iter().any(|e| e.writer == character("")),
        "a character with an empty name became someone else"
    );

    assert_eq!(
        store
            .setting("model table")
            .expect("a setting the store never held"),
        None,
        "a new store holds a setting the test never kept"
    );
    store
        .keep_setting("model table", b"{\"one\":1}")
        .expect("keep a setting");
    assert_eq!(
        store
            .setting("model table")
            .expect("the setting back")
            .as_deref(),
        Some(&b"{\"one\":1}"[..]),
        "the setting does not come back equal to the one kept"
    );
    store
        .keep_setting("model table", b"{\"two\":2}")
        .expect("keep the setting again");
    assert_eq!(
        store
            .setting("model table")
            .expect("the setting back")
            .as_deref(),
        Some(&b"{\"two\":2}"[..]),
        "a later setting does not replace the one before it"
    );
    store
        .keep_setting("empty", b"")
        .expect("keep an empty setting");
    assert_eq!(
        store
            .setting("empty")
            .expect("the empty setting back")
            .as_deref(),
        Some(&b""[..]),
        "an empty setting does not come back"
    );
    assert_eq!(
        store.entries().expect("entries after the settings"),
        got,
        "a setting changed the entries"
    );

    // Resources: one list for each kind, unique names, an update that keeps
    // the creation time, and a remove.
    assert!(
        store
            .resources(Kind::Provider)
            .expect("providers")
            .is_empty(),
        "a new store has a provider"
    );
    let alpha = Resource::new(
        Kind::Provider,
        "alpha",
        "Alpha",
        Source::User,
        b"{\"v\":1}".to_vec(),
        at(10, 0),
    )
    .expect("a resource");
    let beta = Resource::new(
        Kind::Provider,
        "beta",
        "Beta",
        Source::Builtin,
        b"{}".to_vec(),
        at(11, 0),
    )
    .expect("a resource");
    let scribe = Resource::new(
        Kind::Character,
        "scribe",
        "Scribe",
        Source::User,
        b"{}".to_vec(),
        at(11, 0),
    )
    .expect("a resource");
    store.keep_resource(&alpha).expect("keep alpha");
    store.keep_resource(&beta).expect("keep beta");
    store.keep_resource(&scribe).expect("keep scribe");
    assert_eq!(
        store.resources(Kind::Provider).expect("providers"),
        vec![alpha.clone(), beta.clone()],
        "providers do not come back in name order"
    );
    assert_eq!(
        store.resources(Kind::Character).expect("characters"),
        vec![scribe.clone()],
        "characters do not come back by kind"
    );
    assert_eq!(
        store.resource(Kind::Provider, "alpha").expect("alpha"),
        Some(alpha.clone()),
        "one resource does not come back"
    );
    assert_eq!(
        store
            .resource(Kind::Provider, "scribe")
            .expect("no provider"),
        None,
        "a character came back as a provider"
    );
    let mut changed = alpha.clone();
    changed
        .update("Alpha again", b"{\"v\":2}".to_vec(), at(12, 0))
        .expect("update");
    store.keep_resource(&changed).expect("keep the update");
    assert_eq!(
        store.resource(Kind::Provider, "alpha").expect("alpha"),
        Some(changed.clone()),
        "an update does not come back equal"
    );
    assert_eq!(
        changed.created_at, alpha.created_at,
        "an update changed the creation time"
    );
    let same_name = Resource::new(
        Kind::Provider,
        "gamma",
        "Alpha again",
        Source::User,
        b"{}".to_vec(),
        at(13, 0),
    )
    .expect("a resource");
    assert!(
        store.keep_resource(&same_name).is_err(),
        "a second provider took a name another holds"
    );
    let mut too_big = alpha.clone();
    too_big.body = vec![b'x'; BODY_BYTES + 1];
    assert!(
        store.keep_resource(&too_big).is_err(),
        "a body over the largest size was kept"
    );
    store
        .remove_resource(Kind::Provider, "alpha")
        .expect("remove alpha");
    assert_eq!(
        store.resources(Kind::Provider).expect("providers"),
        vec![beta],
        "a removed provider stayed"
    );
    assert!(
        store.remove_resource(Kind::Provider, "no-such").is_ok(),
        "removing a missing resource failed"
    );
    practice_contract(store);
}

fn called(secs: u64, caller: Caller, used: ModelUse, ended: CallEnd) -> ModelCall {
    ModelCall {
        at: at(secs, 7),
        caller,
        used,
        ended,
    }
}

const DAY: u64 = 86_400;

/// A store gives each call back as it was kept, from the time asked for, and
/// keeps one total for each day whose calls are 90 days old (`TASK-calls`).
pub fn calls_contract(store: &mut dyn Store) {
    let full = ModelUse {
        model: String::from("openrouter/mödel \"x\"\nrequests 9"),
        served_by: Some(String::from("Particle AI")),
        tier: Some(String::from("flex")),
        usage: Usage {
            ms: 5,
            input_tokens: 1200,
            output_tokens: 300,
            cached_input_tokens: 1000,
            reasoning_tokens: 40,
            ..Usage::one(Priced::Listed(MicroUsd::new(87)))
        },
    };
    let run = |card, character: Option<&str>| Caller::Run {
        run: String::from("card-0"),
        card,
        character: character.map(str::to_owned),
    };
    let weave = Caller::Weave {
        weave: String::from("loop"),
        record: String::from("a record's id"),
    };
    let calls = [
        called(
            DAY,
            run(Some(id(0)), Some("Zoë")),
            full.clone(),
            CallEnd::Answered,
        ),
        called(DAY + 5, run(None, None), full.clone(), CallEnd::NoKey),
        called(DAY + 5, weave.clone(), full.clone(), CallEnd::WrongShape),
        called(2 * DAY, weave.clone(), full.clone(), CallEnd::Busy),
        called(2 * DAY, weave.clone(), full.clone(), CallEnd::TooLarge),
        called(90 * DAY, weave.clone(), full.clone(), CallEnd::Refused),
    ];
    calls
        .iter()
        .for_each(|call| store.keep_call(call).expect("the store keeps a call"));
    assert_eq!(store.calls(UNIX_EPOCH).expect("every call"), calls);
    assert_eq!(
        store.calls(at(DAY + 5, 7)).expect("the calls since"),
        calls[1..],
        "a call at the time asked for is one since it"
    );
    assert_eq!(
        store.calls(at(DAY + 5, 8)).expect("the calls since"),
        calls[3..]
    );

    // Once ninety whole days lie between, the first day is one total.
    let late = called(92 * DAY, weave, full.clone(), CallEnd::Answered);
    store.keep_call(&late).expect("the store keeps a call");
    let mut sum = full.usage;
    sum.add(&full.usage);
    sum.add(&full.usage);
    let total = ModelCall {
        at: at(DAY, 0),
        caller: Caller::Day,
        used: ModelUse {
            usage: sum,
            ..ModelUse::default()
        },
        ended: CallEnd::Answered,
    };
    let held = store.calls(UNIX_EPOCH).expect("every call");
    assert_eq!(held.first(), Some(&total));
    assert_eq!(held[1..4], calls[3..]);
    assert_eq!(held[4..], [late]);
}
