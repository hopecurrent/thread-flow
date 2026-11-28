// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The rubric's shapes and its rules (`src/lib.rs`): the template ISO/IEC 25010
//! ships as, the schema `schemars` derives, and what a template is refused for.

#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]

use std::io;

use rubric::{Catalog, Pillar, Refused, Template, WEIGHT_MOST, load};
use thread_flow_domain::entry::Entry;
use thread_flow_persistence::{MemoryStore, Request};
use thread_flow_ports::Store;

/// A store that refuses every request, so the row's failures have a cause.
struct Broken;

impl Store for Broken {
    fn append(&mut self, _entry: &Entry) -> io::Result<()> {
        Err(io::Error::other("the disk is full"))
    }
    fn entries(&self) -> io::Result<Vec<Entry>> {
        Err(io::Error::other("the disk is full"))
    }
    fn keep_setting(&mut self, _name: &str, _setting: &[u8]) -> io::Result<()> {
        Err(io::Error::other("the disk is full"))
    }
    fn setting(&self, _name: &str) -> io::Result<Option<Vec<u8>>> {
        Err(io::Error::other("the disk is full"))
    }
}

const TEMPLATE: &str = include_str!("../../../templates/iso-25010/undertaking.toml");
const CATALOG: &str = include_str!("../../../templates/iso-25010/en.json");

fn loaded() -> rubric::Loaded {
    load(TEMPLATE, CATALOG).expect("the shipped template loads")
}

/// A template with one pillar of `weight`, as TOML.
fn one_pillar(weight: u8) -> String {
    format!(
        r#"
id = "test"
title = "template.title"
lang = "en"
direction = "ltr"

[[pillars]]
id = "a"
question = "pillar.a.question"
weight = {weight}
bar = {{ finding = "pillar.a.bar.finding", below = "pillar.a.bar.below" }}
"#
    )
}

/// The shape's keys as a catalog answers them, which every template resolves.
fn shape_keys() -> String {
    Template::SHAPE_KEYS
        .iter()
        .map(|key| format!("{key:?}: {key:?}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// A copy of `catalog` that resolves the shape's keys, so a test about its own
/// keys is not stopped by one of the shape's.
fn with_shape(catalog: &str) -> String {
    let inner = catalog
        .trim()
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
        .expect("the fixture is an object");
    format!("{{{},{}}}", shape_keys(), inner)
}

const ONE: &str = r#"{
  "template": {"title": "A template"},
  "rows": {"one": "{n} row", "other": "{n} rows"},
  "pillar": {
    "a": {
      "title": "A pillar",
      "question": "Does it?",
      "bar": {"finding": "It does not.", "below": "Because."}
    }
  }
}"#;

#[test]
fn the_shipped_template_loads_with_its_catalog() {
    let loaded = loaded();
    assert_eq!(loaded.template.id, "iso-25010");
    assert_eq!(loaded.template.lang, "en");
    assert!(loaded.template.direction_known());
}

#[test]
fn iso_25010_has_the_nine_characteristics_it_names() {
    let loaded = loaded();
    let names: Vec<&str> = loaded
        .template
        .pillars
        .iter()
        .map(|p| p.id.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "functional-suitability",
            "performance-efficiency",
            "compatibility",
            "interaction-capability",
            "reliability",
            "security",
            "maintainability",
            "flexibility",
            "safety",
        ]
    );
}

#[test]
fn the_weights_sum_to_a_hundred() {
    let loaded = loaded();
    let total: u32 = loaded
        .template
        .pillars
        .iter()
        .map(|p| u32::from(p.weight))
        .sum();
    assert_eq!(total, 100);
}

#[rstest::rstest]
#[case(0)]
#[case(1)]
#[case(WEIGHT_MOST)]
fn a_weight_within_the_bar_loads(#[case] weight: u8) {
    assert_eq!(
        Template::from_toml(&one_pillar(weight))
            .expect("a weight within the bar")
            .pillars[0]
            .weight,
        weight
    );
}

#[test]
fn a_weight_over_the_bar_is_refused_with_the_pillar() {
    let refused = Template::from_toml(&one_pillar(WEIGHT_MOST + 1)).expect_err("over the bar");
    assert_eq!(
        refused,
        Refused::Weight {
            pillar: "a".to_owned(),
            weight: WEIGHT_MOST + 1,
        }
    );
    assert_eq!(refused.to_string(), "pillar a: weight 101 is over 100");
}

#[test]
fn a_pillar_named_twice_is_refused() {
    let pillar = r#"
[[pillars]]
id = "a"
question = "pillar.a.question"
weight = 10
bar = { finding = "pillar.a.bar.finding", below = "pillar.a.bar.below" }
"#;
    let text = one_pillar(10) + pillar;
    assert_eq!(
        Template::from_toml(&text).expect_err("twice"),
        Refused::PillarTwice("a".to_owned())
    );
}

#[test]
fn a_role_serving_no_pillar_is_refused() {
    let text = one_pillar(10)
        + r#"
[[roles]]
id = "reviewer"
pillar = "b"
"#;
    assert_eq!(
        Template::from_toml(&text).expect_err("no pillar b"),
        Refused::UnknownPillar("b".to_owned())
    );
}

#[test]
fn a_template_with_distinct_rules_and_roles_loads() {
    let text = one_pillar(10)
        + r#"
[[rules]]
id = "first"

[[rules]]
id = "second"

[[roles]]
id = "reviewer"
pillar = "a"

[[roles]]
id = "writer"
pillar = "a"
"#;
    let template = Template::from_toml(&text).expect("distinct rules and roles load");
    assert_eq!(template.rules.len(), 2);
    assert_eq!(template.roles.len(), 2);
}

#[test]
fn a_rule_named_twice_is_refused() {
    let text = one_pillar(10)
        + r#"
[[rules]]
id = "a"

[[rules]]
id = "a"
"#;
    assert_eq!(
        Template::from_toml(&text).expect_err("twice"),
        Refused::Twice("a".to_owned())
    );
}

#[test]
fn a_field_the_shape_does_not_name_is_refused() {
    let text = one_pillar(10).replace("lang = \"en\"", "lang = \"en\"\ncolour = \"red\"");
    assert!(matches!(
        Template::from_toml(&text).expect_err("an unknown field"),
        Refused::Shape(_)
    ));
}

#[test]
fn a_template_with_no_word_for_its_key_is_refused_with_the_key() {
    let catalog = with_shape(ONE).replace("\"question\": \"Does it?\",\n", "");
    assert_eq!(
        load(&one_pillar(10), &catalog).expect_err("no word for the question"),
        Refused::NoWord("pillar.a.question".to_owned())
    );
}

/// Every `description` and `title` in a schema, by its path.
fn words(node: &serde_json::Value, at: &str, out: &mut Vec<(String, String)>) {
    match node {
        serde_json::Value::Object(fields) => {
            for (name, value) in fields {
                let path = format!("{at}.{name}");
                if (name == "description" || name == "title")
                    && let Some(word) = value.as_str()
                {
                    out.push((path.clone(), word.to_owned()));
                }
                words(value, &path, out);
            }
        }
        serde_json::Value::Array(items) => {
            for (n, item) in items.iter().enumerate() {
                words(item, &format!("{at}[{n}]"), out);
            }
        }
        _ => {}
    }
}

#[test]
fn every_word_the_schema_shows_is_a_key_and_not_english() {
    let schema = Template::schema();
    assert!(schema.get("$schema").is_some());
    let mut shown = Vec::new();
    words(&schema, "$", &mut shown);
    assert!(
        shown.len() >= 12,
        "the schema shows too few words: {shown:?}"
    );
    for (at, word) in shown {
        assert!(
            !word.contains(char::is_whitespace),
            "{at}: {word:?} is prose"
        );
        assert!(word.contains('.'), "{at}: {word:?} is not a dotted key");
    }
    assert!(
        serde_json::to_string(&schema)
            .expect("the schema is JSON")
            .contains("pillar.<name>.question"),
        "the schema does not carry the pillar's question key"
    );
}

#[test]
fn the_shape_of_the_schema_is_kept() {
    insta::assert_json_snapshot!("template_schema", Template::schema());
}

#[test]
fn a_pillar_is_found_by_its_id_and_a_stranger_is_not() {
    let loaded = loaded();
    let pillar: Option<&Pillar> = loaded.template.pillar("reliability");
    assert_eq!(pillar.map(|p| p.weight), Some(15));
    assert!(loaded.template.pillar("nothing").is_none());
}

#[test]
fn a_key_resolves_to_its_word_and_a_missing_key_shows_itself() {
    let catalog = loaded().catalog;
    assert_eq!(
        catalog.resolve("pillar.reliability.title"),
        "Does it keep working?"
    );
    assert_eq!(
        catalog.resolve("pillar.reliability.question"),
        "Does the work keep working, and keep what it holds, when things go wrong?"
    );
    assert_eq!(
        catalog.resolve("pillar.unknown.question"),
        "pillar.unknown.question"
    );
}

#[test]
fn the_catalog_dots_its_nested_keys_and_keeps_every_leaf() {
    let catalog = Catalog::from_json(ONE).expect("a catalog");
    assert_eq!(
        catalog.keys(),
        [
            "pillar.a.bar.below",
            "pillar.a.bar.finding",
            "pillar.a.question",
            "pillar.a.title",
            "rows",
            "template.title",
        ]
    );
    assert!(catalog.has("pillar.a.bar.finding"));
}

#[test]
fn a_counted_phrase_resolves_to_its_other_form() {
    let catalog = Catalog::from_json(&with_shape(ONE)).expect("a catalog");
    assert_eq!(catalog.resolve("rows"), "{n} rows");
}

#[rstest::rstest]
#[case("[1, 2]")]
#[case("\"a line\"")]
#[case("{")]
fn a_catalog_that_is_not_an_object_of_lines_is_refused(#[case] text: &str) {
    assert!(matches!(
        Catalog::from_json(text).expect_err("not a catalog"),
        Refused::Shape(_)
    ));
}

#[test]
fn a_direction_outside_ltr_and_rtl_is_not_known() {
    let mut template = one_pillar(10);
    template = template.replace("direction = \"ltr\"", "direction = \"sideways\"");
    let template = Template::from_toml(&template).expect("a template");
    assert!(!template.direction_known());
}

#[test]
fn a_store_that_never_kept_a_template_answers_none() {
    let store = MemoryStore::new();
    assert_eq!(rubric::kept(&store).expect("the store answers"), None);
}

#[test]
fn the_template_id_comes_back_equal_to_the_one_kept_and_a_later_one_replaces_it() {
    let mut store = MemoryStore::new();
    rubric::keep(&mut store, "iso-25010").expect("keep the template");
    assert_eq!(
        rubric::kept(&store).expect("the store answers").as_deref(),
        Some("iso-25010")
    );
    rubric::keep(&mut store, "iso-25010-fr").expect("keep another template");
    assert_eq!(
        rubric::kept(&store).expect("the store answers").as_deref(),
        Some("iso-25010-fr")
    );
}

#[test]
fn the_row_is_a_setting_and_not_an_entry() {
    let mut store = MemoryStore::new();
    rubric::keep(&mut store, "iso-25010").expect("keep the template");
    assert!(store.entries().expect("the entries").is_empty());
    let kept = store.requests();
    assert_eq!(
        kept.first(),
        Some(&Request::KeepSetting(
            rubric::SETTING.to_owned(),
            b"iso-25010".to_vec()
        ))
    );
    assert!(
        !kept.iter().any(|r| matches!(r, Request::Append(_))),
        "{kept:?}"
    );
}

#[rstest::rstest]
#[case("")]
#[case("iso 25010")]
fn an_id_the_shape_refuses_is_not_kept(#[case] id: &str) {
    let mut store = MemoryStore::new();
    if id == "iso 25010" {
        assert!(
            rubric::keep(&mut store, id).is_ok(),
            "a folder name may hold a space"
        );
    } else {
        assert!(rubric::keep(&mut store, id).is_err());
        assert_eq!(rubric::kept(&store).expect("the store answers"), None);
    }
}

#[test]
fn a_row_that_is_not_utf8_is_refused_with_its_reason() {
    let mut store = MemoryStore::new();
    store
        .keep_setting(rubric::SETTING, &[0xff, 0xfe])
        .expect("keep a row the test made");
    let refused = rubric::kept(&store).expect_err("not a template id");
    assert!(refused.starts_with("the stored template id:"), "{refused}");
}

#[test]
fn an_empty_row_is_refused_with_its_reason() {
    let mut store = MemoryStore::new();
    store
        .keep_setting(rubric::SETTING, b"")
        .expect("keep an empty row");
    assert_eq!(
        rubric::kept(&store).expect_err("empty"),
        "the stored template id is empty"
    );
}

#[test]
fn a_sqlite_store_keeps_and_reads_the_template_id_across_an_open() {
    let path = std::env::temp_dir().join(format!("gt_rubric_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    {
        let mut store = thread_flow_persistence::sqlite::SqliteStore::open(&path).expect("open");
        rubric::keep(&mut store, "iso-25010").expect("keep the template");
    }
    let store = thread_flow_persistence::sqlite::SqliteStore::open(&path).expect("open again");
    let id = rubric::kept(&store).expect("the store answers");
    let _ = std::fs::remove_file(&path);
    assert_eq!(id.as_deref(), Some("iso-25010"));
}

#[test]
fn a_role_named_twice_is_refused() {
    let text = one_pillar(10)
        + r#"
[[roles]]
id = "reviewer"
pillar = "a"

[[roles]]
id = "reviewer"
pillar = "a"
"#;
    assert_eq!(
        Template::from_toml(&text).expect_err("twice"),
        Refused::Twice("reviewer".to_owned())
    );
}

#[rstest::rstest]
#[case(Refused::Shape("a missing bracket".to_owned()), "not a template: a missing bracket")]
#[case(Refused::Weight { pillar: "a".to_owned(), weight: 101 }, "pillar a: weight 101 is over 100")]
#[case(Refused::PillarTwice("a".to_owned()), "pillar a is named twice")]
#[case(Refused::Twice("a".to_owned()), "a is named twice")]
#[case(Refused::UnknownPillar("b".to_owned()), "no pillar b")]
#[case(Refused::NoWord("pillar.a.question".to_owned()), "the catalog has no word for pillar.a.question")]
fn a_refusal_says_what_is_out_of_place(#[case] refused: Refused, #[case] said: &str) {
    assert_eq!(refused.to_string(), said);
}

#[test]
fn a_store_that_cannot_read_the_row_says_which_row_and_why() {
    assert_eq!(
        rubric::kept(&Broken).expect_err("the store refuses"),
        "the undertaking's template: the disk is full"
    );
}

#[test]
fn a_store_that_cannot_keep_the_row_says_which_row_and_why() {
    assert_eq!(
        rubric::keep(&mut Broken, "iso-25010").expect_err("the store refuses"),
        "the undertaking's template: the disk is full"
    );
}

#[test]
fn the_forms_of_a_counted_phrase_keep_other_apart_and_the_languages_extra_forms() {
    let catalog = Catalog::from_json(
        r#"{"rows": {"one": "{n} row", "few": "{n} few", "many": "{n} many", "other": "{n} rows"}}"#,
    )
    .expect("a catalog");
    let forms = catalog.forms("rows").expect("the counted phrase");
    assert_eq!(forms.other, "{n} rows");
    assert_eq!(
        forms.more.keys().collect::<Vec<_>>(),
        ["few", "many", "one"]
    );
}

#[test]
fn a_phrase_that_is_a_line_and_a_key_with_no_word_have_no_forms() {
    let catalog = Catalog::from_json(&with_shape(ONE)).expect("a catalog");
    assert!(catalog.forms("pillar.a.title").is_none());
    assert!(catalog.forms("pillar.none.title").is_none());
}

#[test]
fn a_reviewer_is_asked_one_question_for_each_pillar_in_the_template_s_order() {
    let asked = loaded().asked();
    assert_eq!(asked.len(), 9);
    assert_eq!(asked[0].id, "functional-suitability");
    assert_eq!(asked[8].id, "safety");
}

#[test]
fn every_question_a_reviewer_is_asked_is_a_word_and_not_its_key() {
    let loaded = loaded();
    for (asked, pillar) in loaded.asked().iter().zip(&loaded.template.pillars) {
        assert_eq!(asked.pillar, loaded.catalog.resolve(&pillar.title_key()));
        assert_eq!(asked.question, loaded.catalog.resolve(&pillar.question));
        assert_eq!(asked.below, loaded.catalog.resolve(&pillar.bar.below));
        assert_ne!(asked.question, pillar.question, "{}", pillar.id);
        assert_ne!(asked.below, pillar.bar.below, "{}", pillar.id);
    }
}

#[test]
fn the_questions_are_asked_in_the_undertaking_s_own_language() {
    let template = one_pillar(10);
    let french = with_shape(ONE)
        .replace("\"A template\"", "\"Un modèle\"")
        .replace("\"A pillar\"", "\"Un pilier\"")
        .replace("\"Does it?\"", "\"Le fait-il ?\"")
        .replace("\"It does not.\"", "\"Il ne le fait pas.\"")
        .replace("\"Because.\"", "\"Parce que.\"");
    let asked = load(&template, &french)
        .expect("the template loads")
        .asked();
    assert_eq!(asked[0].pillar, "Un pilier");
    assert_eq!(asked[0].question, "Le fait-il ?");
    assert_eq!(asked[0].below, "Parce que.");
}

#[test]
fn a_question_with_no_word_shows_its_key_to_the_reviewer() {
    // `load` refuses a catalogue that misses a key, so a template and a
    // catalogue that disagree are put together directly, as a template edited
    // after its catalogue was written would be.
    let catalog = with_shape(ONE).replace("\"question\": \"Does it?\",\n", "");
    let loaded = rubric::Loaded {
        template: Template::from_toml(&one_pillar(10)).expect("the template"),
        catalog: Catalog::from_json(&catalog).expect("the catalogue"),
    };
    assert_eq!(loaded.asked()[0].question, "pillar.a.question");
}

#[test]
fn a_rule_and_a_role_take_their_keys_from_their_plain_ids() {
    let text = one_pillar(10)
        + r#"
[[rules]]
id = "first"

[[roles]]
id = "reviewer"
pillar = "a"
"#;
    let template = Template::from_toml(&text).expect("plain ids");
    assert_eq!(template.rules[0].key(), "rule.first");
    assert_eq!(template.roles[0].title_key(), "role.reviewer.title");
}

#[rstest::rstest]
#[case("\n[[rules]]\nid = \"first\"\n", "rule.first")]
#[case(
    "\n[[roles]]\nid = \"reviewer\"\npillar = \"a\"\n",
    "role.reviewer.title"
)]
fn a_catalogue_must_hold_the_key_a_plain_id_makes(#[case] extra: &str, #[case] key: &str) {
    let text = one_pillar(10) + extra;
    assert_eq!(
        load(&text, &with_shape(ONE)).expect_err("no word for it"),
        Refused::NoWord(key.to_owned())
    );
}

/// The catalogue [`one_pillar`] and a signal named `mutations` resolve against.
fn with_mutations() -> String {
    let inner = with_shape(ONE);
    let body = inner
        .trim()
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
        .expect("the fixture is an object");
    format!(
        r#"{{{body},
  "signal": {{"mutations": {{
    "title": "Mutants that survive",
    "needs": "a Rust workspace with cargo"
  }}}}}}"#
    )
}

/// The first signal the undertaking needs: surviving mutants, for
/// maintainability.
const MUTATIONS: &str = r#"
[[signals]]
id = "mutations"
pillar = "a"
needs = "signal.mutations.needs"
command = ["cargo", "mutants"]
reads = { kind = "number", pattern = "([0-9]+) missed" }
unit = "count"
better = "lower"
"#;

#[test]
fn the_first_signal_the_undertaking_needs_loads() {
    let loaded = load(&(one_pillar(10) + MUTATIONS), &with_mutations()).expect("the signal loads");
    let signal = &loaded.template.signals[0];
    assert_eq!(signal.id, "mutations");
    assert_eq!(signal.pillar, "a");
    assert_eq!(signal.command, ["cargo", "mutants"]);
    assert_eq!(
        signal.reads,
        rubric::Reads::Number {
            pattern: "([0-9]+) missed".to_owned()
        }
    );
    assert_eq!(signal.unit, rubric::Unit::Count);
    assert_eq!(signal.better, rubric::Better::Lower);
}

#[test]
fn a_signal_takes_its_title_from_its_plain_id_and_asks_for_its_needs() {
    let template = Template::from_toml(&(one_pillar(10) + MUTATIONS)).expect("the signal");
    assert_eq!(template.signals[0].title_key(), "signal.mutations.title");
    assert!(
        template
            .keys()
            .contains(&"signal.mutations.needs".to_owned()),
        "the needs key is not required of the catalogue"
    );
    assert!(
        template
            .keys()
            .contains(&"signal.mutations.title".to_owned())
    );
}

#[test]
fn a_signal_that_feeds_no_pillar_the_template_has_is_refused() {
    let text = one_pillar(10) + &MUTATIONS.replace("pillar = \"a\"", "pillar = \"none\"");
    assert_eq!(
        Template::from_toml(&text).expect_err("no pillar none"),
        Refused::UnknownPillar("none".to_owned())
    );
}

#[test]
fn a_signal_named_twice_is_refused() {
    let text = one_pillar(10) + MUTATIONS + MUTATIONS;
    assert_eq!(
        Template::from_toml(&text).expect_err("twice"),
        Refused::Twice("mutations".to_owned())
    );
}

#[rstest::rstest]
#[case("[]", "a command needs a program")]
#[case("[\"\"]", "a word of the command is empty")]
fn a_command_the_runner_could_not_start_is_refused(#[case] command: &str, #[case] why: &str) {
    let text = one_pillar(10) + &MUTATIONS.replace("[\"cargo\", \"mutants\"]", command);
    assert_eq!(
        Template::from_toml(&text).expect_err("a bad command"),
        Refused::BadCommand {
            signal: "mutations".to_owned(),
            why: why.to_owned(),
        }
    );
}

#[test]
fn a_command_with_more_words_than_the_bar_allows_is_refused() {
    let words: Vec<String> = (0..=rubric::COMMAND_WORDS_MOST)
        .map(|n| format!("\"w{n}\""))
        .collect();
    let text = one_pillar(10)
        + &MUTATIONS.replace(
            "[\"cargo\", \"mutants\"]",
            &format!("[{}]", words.join(", ")),
        );
    assert_eq!(
        Template::from_toml(&text).expect_err("too many words"),
        Refused::BadCommand {
            signal: "mutations".to_owned(),
            why: "too many words in the command".to_owned(),
        }
    );
}

#[test]
fn the_signal_kinds_keep_their_kebab_case_words() {
    let signal = Template::from_toml(&(one_pillar(10) + MUTATIONS))
        .expect("the signal")
        .signals[0]
        .clone();
    assert_eq!(
        serde_json::to_string(&signal).expect("the signal as JSON"),
        r#"{"id":"mutations","pillar":"a","needs":"signal.mutations.needs","command":["cargo","mutants"],"reads":{"kind":"number","pattern":"([0-9]+) missed"},"unit":"count","better":"lower"}"#
    );
}

#[test]
fn a_command_with_the_most_words_the_bar_allows_loads() {
    let words: Vec<String> = (0..rubric::COMMAND_WORDS_MOST)
        .map(|n| format!("\"w{n}\""))
        .collect();
    let text = one_pillar(10)
        + &MUTATIONS.replace(
            "[\"cargo\", \"mutants\"]",
            &format!("[{}]", words.join(", ")),
        );
    let template = Template::from_toml(&text).expect("the limit itself is allowed");
    assert_eq!(
        template.signals[0].command.len(),
        rubric::COMMAND_WORDS_MOST
    );
}

#[rstest::rstest]
#[case("Reliability")]
#[case("pillar.reliability.title")]
#[case("")]
#[case("-reliability")]
#[case("reliability-")]
#[case("reliability_")]
#[case("réliability")]
fn an_id_that_is_not_a_plain_word_is_refused(#[case] id: &str) {
    let text = one_pillar(10).replace("id = \"a\"", &format!("id = {id:?}"));
    assert_eq!(
        Template::from_toml(&text).expect_err("not a plain word"),
        Refused::BadId(id.to_owned())
    );
}

#[rstest::rstest]
#[case("a")]
#[case("reliability")]
#[case("cheap-leaves")]
#[case("iso-25010")]
fn a_plain_word_id_loads(#[case] id: &str) {
    let text = one_pillar(10).replace("id = \"a\"", &format!("id = {id:?}"));
    assert_eq!(
        Template::from_toml(&text).expect("a plain word").pillars[0].id,
        id
    );
}

#[test]
fn a_bad_id_says_what_a_word_may_hold() {
    assert_eq!(
        Refused::BadId("Reliability".to_owned()).to_string(),
        "Reliability is not a plain word: use lowercase letters, digits, and hyphens"
    );
}
