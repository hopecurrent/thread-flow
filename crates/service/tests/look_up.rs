// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A character looks something up in Thread Flow's own words
//! (`specs/10-knowledge.md`, `KB-start`; `specs/03-service.md`, `RUN-look-up`).

mod common;

use common::{FOLDER, Kit, Scratch, kit_with, settings};
use rstest::rstest;
use serde_json::json;
use std::sync::{Arc, Mutex, PoisonError};
use thread_flow_domain::resource::Source;
use thread_flow_persistence::knowledge_index::{CoveredFolder, SqliteKnowledgeIndex};
use thread_flow_ports::host::{HostError, Outcome, Question};
use thread_flow_ports::knowledge::Knowledge as _;
use thread_flow_protocol::{ActionKind, DoerChoice, Permission};
use thread_flow_service::core::{Settings, SharedKnowledge};
use thread_flow_service::look_up::{
    ANSWER_BYTES, About, CUT, Found, NOT_READY, NOTHING, OWN_WORDS, PASSAGE_LEAST, PASSAGES_MOST,
    about, answer,
};
use thread_flow_service::permissions::Permissions;
use thread_flow_service::resources::Registry;
use thread_flow_testkit::knowledge::{FakeKnowledge, base};

/// The glossary the tests' own words hold.
const GLOSSARY: &str = "\
# Glossary

## Words

| word | meaning |
|---|---|
| card | one piece of work a character does. |
| weave | a shared recipe for a kind of work. |
";

/// A core whose registry ships the base over the own words, laid out in `scratch`, and whose
/// device holds the glossary there; the fake index, which the test keeps, covers it too.
fn shipped(scratch: &Scratch, permissions: Permissions) -> (Kit, FakeKnowledge, u64) {
    let mut registry = Registry::default();
    let mut body = base(OWN_WORDS, &[OWN_WORDS]);
    body.source = Source::Builtin;
    let folder = scratch.join(OWN_WORDS);
    std::fs::create_dir_all(&folder).expect("the laid-out folder");
    registry
        .ship_knowledge(body.clone(), &folder)
        .expect("the base ships");
    let mut kit = kit_with(Settings {
        permissions,
        registry: Arc::new(Mutex::new(registry)),
        ..settings()
    });
    let glossary = folder.join("glossary.md");
    kit.files
        .put(&glossary.display().to_string(), GLOSSARY.as_bytes());
    let mut fake = FakeKnowledge::new();
    fake.register(&body).expect("the base registers");
    fake.add_folder(OWN_WORDS, "r1");
    fake.write(OWN_WORDS, "glossary.md", GLOSSARY);
    kit.core.set_knowledge(Arc::new(Mutex::new(fake.clone())));
    kit.ready();
    let card = kit.new_card("do the work", DoerChoice::Character, &[]);
    (kit, fake, card)
}

/// A card at work that may read, with the own words indexed.
fn indexed(scratch: &Scratch) -> (Kit, FakeKnowledge, u64) {
    let (mut kit, mut fake, card) = shipped(scratch, Permissions::for_a_new_character());
    fake.index(OWN_WORDS).expect("the index fills");
    assert_eq!(
        kit.permit(card, "look-up", json!({"query": "x"})),
        Outcome::Allowed
    );
    (kit, fake, card)
}

fn look_up(kit: &mut Kit, card: u64, query: &str) -> String {
    match kit.ask(
        card,
        Question::LookUp {
            query: query.to_owned(),
        },
    ) {
        Outcome::Lines { lines, more: false } => lines.join("\n"),
        other => panic!("an answer, not {other:?}"),
    }
}

/// The core holds the index the server hands it, and neither fills nor searches it on its own:
/// the server's start fills it (`KB-start`).
#[test]
fn the_core_holds_the_index_and_touches_it_on_no_start_of_its_own() {
    let scratch = Scratch::new("look-up-held");
    let (_kit, fake, _card) = shipped(&scratch, Permissions::for_a_new_character());

    assert_eq!((fake.indexes(), fake.searches()), (0, 0));
}

/// A run reads the passage found, after where it is from, and asks the person nothing
/// (`RUN-look-up`).
#[test]
fn a_run_reads_the_passage_found_with_where_it_is_from() {
    let scratch = Scratch::new("look-up-found");
    let (mut kit, _fake, card) = indexed(&scratch);

    let said = look_up(&mut kit, card, "weave");

    assert_eq!(
        said,
        "From glossary.md, the term \"weave\":\n| weave | a shared recipe for a kind of work. |"
    );
    assert!(!said.contains(&scratch.join("").display().to_string()));
    assert!(kit.card(card).proposals.is_empty());
}

/// A glossary row and a guide whose code repeats the row's term, as Thread Flow's own words
/// hold weavecode's `rests`.
const ROW_AND_CODE: [(&str, &str); 2] = [
    (
        "glossary.md",
        "# Glossary\n\n| word | meaning |\n|---|---|\n\
         | weave | a shared recipe for a kind of work. |\n\
         | rest | how a weave's record held in a state has come to rest, as the weave's `rests` \
         says: `finished`, `failed`, `returned`, or `forwarded`. |\n",
    ),
    (
        "weavecode.md",
        "# Weavecode\n\n## Where a record rests\n\n```json\n\"review\": {\n  \"rests\": \"finished\",\n  \
         \"move\": [\n    { \"rests\": \"failed\", \"when\": \"refused\" },\n    \
         { \"rests\": \"returned\", \"when\": \"sent back\" },\n    \
         { \"rests\": \"forwarded\", \"when\": \"handed on\" }\n  ]\n},\n\"sent-back\": {\n  \
         \"rests\": \"returned\"\n}\n```\n",
    ),
];

/// Asked what a term means, the answer gives the term's glossary row first and whole, ahead of
/// the code that repeats the term: the real index ranks a code passage below prose
/// (`CODE_WEIGHT`), and a word finds its other forms.
#[test]
fn a_definition_comes_first_and_whole_before_code() {
    let scratch = Scratch::new("look-up-definition");
    let (mut kit, _fake, card) = shipped(&scratch, Permissions::for_a_new_character());
    let folder = scratch.join(OWN_WORDS);
    for (name, text) in ROW_AND_CODE {
        std::fs::write(folder.join(name), text).expect("write the document");
        kit.files
            .put(&folder.join(name).display().to_string(), text.as_bytes());
    }
    let root = folder.clone();
    let mut index = SqliteKnowledgeIndex::open(&scratch.join("index.db"))
        .expect("open the index")
        .with_coverage(move |_: &str| -> std::io::Result<Vec<CoveredFolder>> {
            Ok(vec![CoveredFolder {
                folder: OWN_WORDS.to_owned(),
                root: root.clone(),
                rev: "r1".to_owned(),
            }])
        });
    index.index(OWN_WORDS).expect("the index fills");
    kit.core.set_knowledge(Arc::new(Mutex::new(index)));
    let _ = kit.permit(card, "look-up", json!({"query": "rests"}));

    let said = look_up(&mut kit, card, "what does rests mean");

    let first = said.split("\n\n").next().expect("a passage");
    assert!(
        first.starts_with("From glossary.md, the term \"rest\":\n| rest |"),
        "{said}"
    );
    assert!(!first.contains(CUT), "{said}");
    assert!(said.contains("From weavecode.md"), "{said}");
}

/// A search with no passage says nothing was found, as an answer (`RUN-look-up`).
#[test]
fn nothing_found_is_an_answer_not_a_failure() {
    let scratch = Scratch::new("look-up-nothing");
    let (mut kit, _fake, card) = indexed(&scratch);

    assert_eq!(look_up(&mut kit, card, "mailbox"), NOTHING);
}

/// Before any index run filled the index, while a run holds it, and before the server handed
/// one over, the answer says the index is not ready, and waits for nothing (`RUN-look-up`).
#[test]
fn an_index_not_yet_filled_or_held_by_its_run_is_not_ready() {
    let scratch = Scratch::new("look-up-not-ready");
    let (mut kit, mut fake, card) = shipped(&scratch, Permissions::for_a_new_character());
    let _ = kit.permit(card, "look-up", json!({"query": "weave"}));

    assert_eq!(look_up(&mut kit, card, "weave"), NOT_READY);

    fake.index(OWN_WORDS).expect("the index fills");
    let held: SharedKnowledge = Arc::new(Mutex::new(fake));
    kit.core.set_knowledge(Arc::clone(&held));
    let run = held.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(look_up(&mut kit, card, "weave"), NOT_READY);
    drop(run);
    assert!(look_up(&mut kit, card, "weave").contains("shared recipe"));

    let mut bare = common::kit_up();
    let card = bare.new_card("do the work", DoerChoice::Character, &[]);
    let _ = bare.permit(card, "look-up", json!({"query": "weave"}));
    assert_eq!(look_up(&mut bare, card, "weave"), NOT_READY);
}

/// A run with no grant for the tool is refused in the words of any other read
/// (`RUN-look-up`).
#[test]
fn a_run_that_was_not_permitted_is_refused_as_for_ls() {
    let scratch = Scratch::new("look-up-refused");
    let (mut kit, _fake, card) = shipped(&scratch, Permissions::for_a_new_character());

    let refused = kit.ask(
        card,
        Question::LookUp {
            query: String::from("weave"),
        },
    );

    assert_eq!(
        refused,
        Outcome::Failed {
            error: HostError::Never,
            text: String::from("no permission was given for this step"),
        }
    );
    let path = String::from(FOLDER);
    assert_eq!(refused, kit.ask(card, Question::ListDir { path }));
}

/// The check takes the call as it takes `ls` of the working folder, for each grant of reading
/// files and reading the source, and a path given to it names nothing (`RUN-look-up`).
#[test]
fn the_check_takes_look_up_as_it_takes_ls() {
    let grants = [
        (Permission::Alone, Permission::Never),
        (Permission::Never, Permission::Alone),
        (Permission::Never, Permission::Never),
    ];
    for (files, source) in grants {
        let scratch = Scratch::new("look-up-check");
        let reading = Permissions::for_a_new_character()
            .with(ActionKind::ChangeFile, files)
            .with(ActionKind::ReadSource, source);
        let (mut kit, _fake, card) = shipped(&scratch, reading);
        let as_ls = kit.permit(card, "ls", json!({}));
        let reads = files != Permission::Never || source != Permission::Never;
        assert_eq!(as_ls == Outcome::Allowed, reads);
        let calls = [
            json!({"query": "weave"}),
            json!({"query": "weave", "path": "../outside"}),
        ];
        for args in calls {
            assert_eq!(
                kit.permit(card, "look-up", args),
                as_ls,
                "{files:?} {source:?}"
            );
        }
    }
}

fn found(about: About, text: &str) -> Found {
    Found {
        document: String::from("USING.md"),
        about,
        text: text.to_owned(),
    }
}

/// Where a passage is from is its headings, its term, or its document alone
/// (`RUN-look-up`).
#[test]
fn each_passage_says_where_it_is_from() {
    let headings = About::Headings(vec![String::from("Using"), String::from("Cards")]);
    let said = answer(&[
        found(headings, "A card is work."),
        found(About::Term(String::from("rest")), "| rest | how it ends |"),
        found(About::Headings(Vec::new()), "plain"),
    ]);

    assert_eq!(
        said,
        "From USING.md, under \"Using / Cards\":\nA card is work.\n\n\
         From USING.md, the term \"rest\":\n| rest | how it ends |\n\n\
         From USING.md:\nplain"
    );
}

/// The answer holds at most three passages within its budget; the one the budget cuts says so,
/// and one with too little room is left out (`RUN-look-up`).
#[test]
fn the_answer_keeps_to_its_budget_and_says_where_it_cut() {
    let long = "word ".repeat(200);
    let all: Vec<Found> = (0..5)
        .map(|_| found(About::Headings(Vec::new()), &long))
        .collect();

    let said = answer(&all);

    assert!(
        said.len()
            <= ANSWER_BYTES
                + "
"
                .len()
                + CUT.len(),
        "{}",
        said.len()
    );
    assert_eq!(said.matches("From USING.md:").count(), 2);
    assert!(said.ends_with(CUT));

    let fits = "x".repeat(ANSWER_BYTES - PASSAGE_LEAST);
    let said = answer(&[
        found(About::Headings(Vec::new()), &fits),
        found(About::Headings(Vec::new()), "the next"),
        found(About::Headings(Vec::new()), "and more"),
        found(About::Headings(Vec::new()), "and more"),
    ]);
    assert_eq!(said.matches("From USING.md:").count(), PASSAGES_MOST);
}

/// A passage is about the headings over its first line of text, or the term its one table row
/// defines; a heading in a fence is no heading, and a table's head row defines no term
/// (`RUN-look-up`).
#[rstest]
#[case(5, 5, About::Headings(vec![String::from("Glossary"), String::from("Words")]))]
#[case(7, 7, About::Term(String::from("card")))]
#[case(3, 8, About::Headings(vec![String::from("Glossary"), String::from("Words")]))]
#[case(13, 13, About::Headings(vec![String::from("Glossary"), String::from("Code")]))]
fn a_passage_is_about_its_headings_or_its_term(
    #[case] start: usize,
    #[case] end: usize,
    #[case] expected: About,
) {
    let document = format!("{GLOSSARY}\n## Code\n\n```\n# not a heading\n```\n");

    assert_eq!(about(&document, start, end), expected);
}
