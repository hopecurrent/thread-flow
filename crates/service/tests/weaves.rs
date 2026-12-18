// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Weaves as resources (`specs/11-weaves.md`, section 2.1): the kind, the
//! body, its validation, and the registry's load, add, and remove.

mod common;

use common::{Scratch, at};
use rstest::rstest;
use serde_json::json;
use std::io;
use thread_flow_domain::entry::Entry;
use thread_flow_domain::resource::{Kind, Resource, Source};
use thread_flow_persistence::MemoryStore;
use thread_flow_persistence::sqlite::SqliteStore;
use thread_flow_ports::Store;
use thread_flow_service::resources::{
    Registry, SettingValue, WEAVE_ADDRESS_BYTES, WEAVE_SETTING_BYTES, WEAVE_SETTINGS_MOST,
    WeaveBody, WeaveSetting,
};

fn weave(id: &str, name: &str) -> WeaveBody {
    WeaveBody {
        id: id.to_owned(),
        name: name.to_owned(),
        address: String::from("http://127.0.0.1:7711"),
        token_env: Some(String::from("LOOP_TOKEN")),
        source: Source::User,
        runs: None,
        settings: Vec::new(),
    }
}

fn at_address(address: &str) -> WeaveBody {
    WeaveBody {
        address: address.to_owned(),
        ..weave("loop", "Design loop")
    }
}

fn with_token_variable(name: &str) -> WeaveBody {
    WeaveBody {
        token_env: Some(name.to_owned()),
        ..weave("loop", "Design loop")
    }
}

fn with_settings(settings: Vec<WeaveSetting>) -> WeaveBody {
    WeaveBody {
        settings,
        ..weave("loop", "Design loop")
    }
}

fn row(id: &str, name: &str, source: Source, body: &[u8]) -> MemoryStore {
    let mut store = MemoryStore::new();
    let resource =
        Resource::new(Kind::Weave, id, name, source, body.to_vec(), at()).expect("a resource");
    store.keep_resource(&resource).expect("kept");
    store
}

fn empty() -> (MemoryStore, Registry) {
    let store = MemoryStore::new();
    let registry = Registry::load(&store, Vec::new(), Vec::new()).expect("load");
    (store, registry)
}

fn with_one() -> (MemoryStore, Registry) {
    let (mut store, mut registry) = empty();
    registry
        .add_weave(&mut store, weave("loop", "Design loop"), at())
        .expect("add");
    (store, registry)
}

/// A store that reads what it holds and refuses every resource write.
struct NoWrites(MemoryStore);

impl Store for NoWrites {
    fn append(&mut self, entry: &Entry) -> io::Result<()> {
        self.0.append(entry)
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        self.0.entries()
    }

    fn keep_resource(&mut self, _resource: &Resource) -> io::Result<()> {
        Err(io::Error::other("the store is full"))
    }

    fn remove_resource(&mut self, _kind: Kind, _id: &str) -> io::Result<()> {
        Err(io::Error::other("the store is full"))
    }
}

/// A store whose weaves cannot be listed.
struct NoLists;

impl Store for NoLists {
    fn append(&mut self, _entry: &Entry) -> io::Result<()> {
        Ok(())
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        Ok(Vec::new())
    }

    fn resources(&self, kind: Kind) -> io::Result<Vec<Resource>> {
        match kind {
            Kind::Weave => Err(io::Error::other("no weave can be read")),
            _ => Ok(Vec::new()),
        }
    }
}

#[test]
fn weave_kind_an_added_weave_is_a_user_row_under_the_word_weave() {
    let (store, _registry) = with_one();

    let rows = store.resources(Kind::Weave).expect("rows");

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].kind.word(), "weave");
    assert_eq!(rows[0].id, "loop");
    assert_eq!(rows[0].name, "Design loop");
    assert_eq!(rows[0].source, Source::User);
}

#[test]
fn weave_kind_a_weave_whose_source_is_builtin_is_refused() {
    let builtin = WeaveBody {
        source: Source::Builtin,
        ..weave("loop", "Design loop")
    };

    let refusal = builtin.check().expect_err("refused");

    assert_eq!(
        refusal,
        "a weave's source is builtin, and a weave is only the person's"
    );
}

#[test]
fn weave_kind_a_builtin_row_in_the_store_is_refused_at_load() {
    let body = weave("loop", "Design loop").to_json().expect("json");
    let store = row("loop", "Design loop", Source::Builtin, body.as_bytes());

    let refusal = Registry::load(&store, Vec::new(), Vec::new()).expect_err("refused");

    assert_eq!(
        refusal,
        "the store holds a builtin weave, and only the person's belong there"
    );
}

/// A new kind needs no new shape: the SQLite store of today's shape keeps a
/// weave row and gives it back after it is opened again (`RES-store`).
#[test]
fn weave_kind_the_sqlite_store_keeps_a_weave_across_a_reopen() {
    let scratch = Scratch::new("weave-sqlite");
    let path = scratch.join("store.sqlite");
    let mut store = SqliteStore::open(&path).expect("open");
    let mut registry = Registry::load(&store, Vec::new(), Vec::new()).expect("load");
    registry
        .add_weave(&mut store, weave("loop", "Design loop"), at())
        .expect("add");
    drop(store);

    let reopened = SqliteStore::open(&path).expect("reopen");
    let loaded = Registry::load(&reopened, Vec::new(), Vec::new()).expect("load again");

    assert_eq!(loaded.weaves(), [weave("loop", "Design loop")]);
}

#[test]
fn weave_body_holds_its_id_name_address_token_variable_and_source_and_nothing_else() {
    let text = weave("loop", "Design loop").to_json().expect("json");

    let value: serde_json::Value = serde_json::from_str(&text).expect("a value");

    assert_eq!(
        value,
        json!({
            "id": "loop",
            "name": "Design loop",
            "address": "http://127.0.0.1:7711",
            "token_env": "LOOP_TOKEN",
            "source": "user",
        })
    );
}

#[test]
fn weave_body_with_no_token_variable_round_trips_as_none() {
    let open = WeaveBody {
        token_env: None,
        ..weave("loop", "Design loop")
    };

    let text = open.to_json().expect("json");
    let back = WeaveBody::from_json(&text).expect("a weave");

    assert!(text.contains("\"token_env\":null"));
    assert_eq!(back, open);
}

#[test]
fn weave_body_with_any_other_part_is_refused() {
    let text = r#"{"id":"loop","name":"Design loop","address":"http://127.0.0.1:7711","token_env":null,"source":"user","enabled":true}"#;

    let refusal = WeaveBody::from_json(text).expect_err("refused");

    assert!(refusal.starts_with("a weave's JSON: unknown field `enabled`"));
}

#[test]
fn weave_token_a_body_that_holds_a_token_is_refused() {
    let text = r#"{"id":"loop","name":"Design loop","address":"http://127.0.0.1:7711","token_env":"LOOP_TOKEN","source":"user","token":"s3cret"}"#;

    let refusal = WeaveBody::from_json(text).expect_err("refused");

    assert!(refusal.starts_with("a weave's JSON: unknown field `token`"));
}

#[test]
fn weave_token_a_kept_row_holds_the_variable_s_name_and_no_other_text() {
    let (store, _registry) = with_one();

    let rows = store.resources(Kind::Weave).expect("rows");

    assert_eq!(
        String::from_utf8(rows[0].body.clone()).expect("text"),
        r#"{"id":"loop","name":"Design loop","address":"http://127.0.0.1:7711","token_env":"LOOP_TOKEN","source":"user"}"#
    );
}

#[rstest]
#[case("http://127.0.0.1:7711")]
#[case("https://weave.example.invalid")]
#[case("https://weave.example.invalid/")]
#[case("https://weave.example.invalid:8443/loops/design")]
#[case("http://[::1]:7711")]
#[case("http://[::1]")]
fn weave_validate_an_http_or_https_address_is_taken(#[case] address: &str) {
    assert_eq!(at_address(address).check(), Ok(()));
}

#[rstest]
#[case::no_scheme("127.0.0.1:7711")]
#[case::another_scheme("ftp://weave.example.invalid")]
#[case::uppercase_scheme("HTTP://weave.example.invalid")]
#[case::no_host("http://")]
#[case::no_host_before_a_path("https:///loops")]
#[case::no_host_before_a_port("http://:7711")]
#[case::an_empty_port("http://weave.example.invalid:")]
#[case::a_port_that_is_no_number("http://weave.example.invalid:port")]
#[case::a_port_too_large("http://weave.example.invalid:65536")]
#[case::a_space("http://weave.example .invalid")]
fn weave_validate_an_address_that_is_no_http_url_is_refused(#[case] address: &str) {
    assert_eq!(
        at_address(address).check(),
        Err(String::from(
            "a weave's address is not an http:// or https:// URL"
        ))
    );
}

#[test]
fn weave_validate_an_address_of_the_largest_size_is_taken_and_one_byte_more_is_refused() {
    let most = format!("http://{}", "a".repeat(WEAVE_ADDRESS_BYTES - 7));
    let more = format!("http://{}", "a".repeat(WEAVE_ADDRESS_BYTES - 6));

    assert_eq!(most.len(), 2_048);
    assert_eq!(at_address(&most).check(), Ok(()));
    assert_eq!(
        at_address(&more).check(),
        Err(String::from("a weave's address is over 2048 bytes"))
    );
}

#[rstest]
#[case("http://weave.example.invalid/a\nb")]
#[case("http://weave.example.invalid/\u{7f}")]
#[case("\u{0}http://weave.example.invalid")]
fn weave_validate_an_address_with_a_control_character_is_refused(#[case] address: &str) {
    assert_eq!(
        at_address(address).check(),
        Err(String::from("a weave's address holds a control character"))
    );
}

#[rstest]
#[case("http://person@weave.example.invalid")]
#[case("http://person:word@weave.example.invalid/loops")]
#[case("https://:word@weave.example.invalid")]
fn weave_validate_an_address_with_a_user_or_a_password_is_refused(#[case] address: &str) {
    assert_eq!(
        at_address(address).check(),
        Err(String::from("a weave's address holds a user or a password"))
    );
}

#[rstest]
#[case("http://weave.example.invalid?token=1")]
#[case("http://weave.example.invalid/loops?")]
fn weave_validate_an_address_with_a_query_is_refused(#[case] address: &str) {
    assert_eq!(
        at_address(address).check(),
        Err(String::from("a weave's address holds a query"))
    );
}

#[rstest]
#[case("http://weave.example.invalid#top")]
#[case("http://weave.example.invalid/loops?a=1#top")]
fn weave_validate_an_address_with_a_fragment_is_refused(#[case] address: &str) {
    assert_eq!(
        at_address(address).check(),
        Err(String::from("a weave's address holds a fragment"))
    );
}

#[test]
fn weave_validate_an_at_sign_in_the_path_is_no_user() {
    assert_eq!(
        at_address("https://weave.example.invalid/loops/@design").check(),
        Ok(())
    );
}

#[rstest]
#[case("")]
#[case("Loop")]
#[case("loop_1")]
#[case("-loop")]
fn weave_validate_an_id_that_is_no_resource_id_is_refused(#[case] id: &str) {
    let refusal = weave(id, "Design loop").check().expect_err("refused");

    assert!(refusal.starts_with(&format!("the id {id:?} is not")));
}

#[rstest]
#[case("")]
#[case("   ")]
#[case("Design\nloop")]
fn weave_validate_a_name_that_is_no_resource_name_is_refused(#[case] name: &str) {
    let refusal = weave("loop", name).check().expect_err("refused");

    assert!(refusal.starts_with(&format!("the name {name:?} is")));
}

#[rstest]
#[case("T")]
#[case("LOOP_TOKEN_2")]
#[case("_")]
fn weave_validate_a_token_variable_of_uppercase_letters_digits_and_underscores_is_taken(
    #[case] name: &str,
) {
    assert_eq!(with_token_variable(name).check(), Ok(()));
}

#[rstest]
#[case("")]
#[case("loop_token")]
#[case("LOOP-TOKEN")]
#[case("LOOP TOKEN")]
#[case("LOOP_TÖKEN")]
fn weave_validate_any_other_token_variable_is_refused(#[case] name: &str) {
    assert_eq!(
        with_token_variable(name).check(),
        Err(format!(
            "the token variable {name:?} is not 1 to 128 uppercase letters, digits, and _"
        ))
    );
}

#[test]
fn weave_validate_a_token_variable_of_the_largest_size_is_taken_and_one_byte_more_is_refused() {
    assert_eq!(with_token_variable(&"T".repeat(128)).check(), Ok(()));
    assert!(with_token_variable(&"T".repeat(129)).check().is_err());
}

/// Adds a weave with `settings`, and gives the settings as its kept body
/// holds them, and the weaves a registry loaded from that store holds.
fn kept_settings(settings: Vec<WeaveSetting>) -> (serde_json::Value, Vec<WeaveBody>) {
    let (mut store, mut registry) = empty();
    registry
        .add_weave(&mut store, with_settings(settings), at())
        .expect("add");
    let rows = store.resources(Kind::Weave).expect("rows");
    let kept = String::from_utf8(rows[0].body.clone()).expect("text");
    let json = serde_json::from_str::<serde_json::Value>(&kept).expect("json");
    let loaded = Registry::load(&store, Vec::new(), Vec::new()).expect("load");
    (json["settings"].clone(), loaded.weaves().to_vec())
}

/// `WEAVE-env`: a weave holds settings, typed or secret, in the person's
/// order; a secret is kept as the name of its variable, never its value.
#[test]
fn weave_env_settings_are_kept_in_order_and_a_secret_by_its_name_alone() {
    let settings = vec![
        WeaveSetting::typed("SERVICE_URL", "http://127.0.0.1:8080/v1"),
        WeaveSetting::secret("SERVICE_KEY", "STAND_IN_KEY"),
    ];

    let (kept, loaded) = kept_settings(settings.clone());

    assert_eq!(
        kept,
        json!([
            {"name": "SERVICE_URL", "value": {"typed": "http://127.0.0.1:8080/v1"}},
            {"name": "SERVICE_KEY", "value": {"secret": "STAND_IN_KEY"}},
        ])
    );
    assert_eq!(loaded, [with_settings(settings)]);
}

/// `WEAVE-env`, `WEAVE-validate`: a setting may take the address or the
/// name of the model this app uses; the body keeps the kind as a word,
/// with no value, and reads it back.
#[test]
fn weave_env_the_model_kinds_are_kept_as_words_with_no_value() {
    let settings = vec![
        WeaveSetting {
            name: String::from("MODEL_URL"),
            value: SettingValue::ModelAddress,
        },
        WeaveSetting {
            name: String::from("MODEL_NAME"),
            value: SettingValue::ModelName,
        },
    ];

    let (kept, loaded) = kept_settings(settings.clone());

    assert_eq!(
        kept,
        json!([
            {"name": "MODEL_URL", "value": "model_address"},
            {"name": "MODEL_NAME", "value": "model_name"},
        ])
    );
    assert_eq!(loaded, [with_settings(settings)]);
}

/// `WEAVE-env`: a body kept before there were settings loads with none,
/// and a weave with none keeps no word of them.
#[test]
fn weave_env_a_body_with_no_settings_loads_and_keeps_none() {
    let body = r#"{"id":"loop","name":"Design loop","address":"http://127.0.0.1:7711","token_env":null,"source":"user"}"#;
    let store = row("loop", "Design loop", Source::User, body.as_bytes());

    let registry = Registry::load(&store, Vec::new(), Vec::new()).expect("load");

    assert_eq!(registry.weaves()[0].settings, []);
    let json = weave("loop", "Design loop").to_json().expect("json");
    assert!(!json.contains("settings"), "{json}");
}

#[test]
fn weave_validate_settings_up_to_the_most_are_taken_and_one_more_is_refused() {
    let many = |count: usize| {
        (0..count)
            .map(|at| WeaveSetting::typed(&format!("S{at}"), "x"))
            .collect::<Vec<_>>()
    };
    assert_eq!(with_settings(many(WEAVE_SETTINGS_MOST)).check(), Ok(()));
    assert_eq!(
        with_settings(many(WEAVE_SETTINGS_MOST + 1)).check(),
        Err(format!(
            "a weave holds more than {WEAVE_SETTINGS_MOST} settings"
        ))
    );
}

#[rstest]
#[case("")]
#[case("service_url")]
#[case("SERVICE-URL")]
fn weave_validate_a_setting_whose_name_is_no_variable_is_refused(#[case] name: &str) {
    assert_eq!(
        with_settings(vec![WeaveSetting::typed(name, "x")]).check(),
        Err(format!(
            "the setting {name:?} is not named by 1 to 128 uppercase letters, digits, and _"
        ))
    );
}

#[test]
fn weave_validate_two_settings_of_one_name_are_refused() {
    let twice = vec![
        WeaveSetting::typed("SERVICE_URL", "a"),
        WeaveSetting::secret("SERVICE_URL", "STAND_IN_KEY"),
    ];
    assert_eq!(
        with_settings(twice).check(),
        Err(String::from("two settings are named SERVICE_URL"))
    );
}

#[test]
fn weave_validate_a_setting_named_as_the_token_variable_is_refused() {
    assert_eq!(
        with_settings(vec![WeaveSetting::typed("LOOP_TOKEN", "x")]).check(),
        Err(String::from(
            "the setting LOOP_TOKEN is the weave's token variable"
        ))
    );
}

#[test]
fn weave_validate_a_typed_value_of_the_largest_size_is_taken_and_one_byte_more_is_refused() {
    let of = |bytes: usize| with_settings(vec![WeaveSetting::typed("S", &"a".repeat(bytes))]);
    assert_eq!(of(WEAVE_SETTING_BYTES).check(), Ok(()));
    assert_eq!(
        of(WEAVE_SETTING_BYTES + 1).check(),
        Err(format!("the setting S is over {WEAVE_SETTING_BYTES} bytes"))
    );
}

#[test]
fn weave_validate_a_typed_value_with_a_control_character_is_refused() {
    assert_eq!(
        with_settings(vec![WeaveSetting::typed("S", "a\u{7}b")]).check(),
        Err(String::from("the setting S holds a control character"))
    );
}

#[rstest]
#[case("")]
#[case("stand_in_key")]
fn weave_validate_a_secret_whose_variable_is_no_variable_is_refused(#[case] from: &str) {
    assert_eq!(
        with_settings(vec![WeaveSetting::secret("S", from)]).check(),
        Err(format!(
            "the setting S names the secret {from:?}, which is not 1 to 128 \
             uppercase letters, digits, and _"
        ))
    );
}

#[test]
fn weave_validate_a_refused_weave_changes_nothing() {
    let (mut store, mut registry) = with_one();

    let refusal = registry.add_weave(&mut store, at_address("ftp://weave.example.invalid"), at());

    assert_eq!(
        refusal,
        Err(String::from(
            "a weave's address is not an http:// or https:// URL"
        ))
    );
    assert_eq!(registry.weaves(), [weave("loop", "Design loop")]);
    assert_eq!(store.resources(Kind::Weave).expect("rows").len(), 1);
}

#[test]
fn weave_validate_a_stored_body_that_does_not_fit_is_refused_at_load() {
    let body = r#"{"id":"loop","name":"Design loop","address":"http://weave.example.invalid?a=1","token_env":null,"source":"user"}"#;
    let store = row("loop", "Design loop", Source::User, body.as_bytes());

    let refusal = Registry::load(&store, Vec::new(), Vec::new()).expect_err("refused");

    assert_eq!(refusal, "a weave's address holds a query");
}

#[test]
fn weave_kind_an_added_weave_is_found_by_its_id() {
    let (_store, registry) = with_one();

    assert_eq!(registry.weave("loop"), Some(&weave("loop", "Design loop")));
    assert_eq!(registry.weave("other"), None);
}

#[test]
fn weave_kind_weaves_are_listed_in_name_order() {
    let (mut store, mut registry) = with_one();

    registry
        .add_weave(&mut store, weave("angles", "Angles"), at())
        .expect("add");

    assert_eq!(
        registry.weaves(),
        [weave("angles", "Angles"), weave("loop", "Design loop")]
    );
}

#[test]
fn weave_kind_a_registry_loads_its_weaves_back_from_the_store() {
    let (store, registry) = with_one();

    let loaded = Registry::load(&store, Vec::new(), Vec::new()).expect("load");

    assert_eq!(loaded.weaves(), registry.weaves());
}

#[test]
fn weave_kind_an_id_already_known_is_refused_and_changes_nothing() {
    let (mut store, mut registry) = with_one();

    let refusal = registry.add_weave(&mut store, weave("loop", "Another"), at());

    assert_eq!(
        refusal,
        Err(String::from("the weave loop is already known"))
    );
    assert_eq!(registry.weaves(), [weave("loop", "Design loop")]);
}

#[test]
fn weave_kind_a_name_already_taken_is_refused_and_changes_nothing() {
    let (mut store, mut registry) = with_one();

    let refusal = registry.add_weave(&mut store, weave("another", "Design loop"), at());

    assert_eq!(
        refusal,
        Err(String::from(
            "the weave name \"Design loop\" is already taken"
        ))
    );
    assert_eq!(registry.weaves(), [weave("loop", "Design loop")]);
}

#[test]
fn weave_kind_a_store_that_refuses_the_write_leaves_the_registry_as_it_was() {
    let mut store = NoWrites(MemoryStore::new());
    let mut registry = Registry::load(&store, Vec::new(), Vec::new()).expect("load");

    let refusal = registry.add_weave(&mut store, weave("loop", "Design loop"), at());

    assert_eq!(refusal, Err(String::from("the weave: the store is full")));
    assert_eq!(registry.weaves(), []);
}

#[test]
fn weave_kind_a_store_whose_weaves_cannot_be_read_fails_the_load() {
    let refusal = Registry::load(&NoLists, Vec::new(), Vec::new()).expect_err("refused");

    assert_eq!(refusal, "the weaves: no weave can be read");
}

#[test]
fn weave_kind_a_new_registry_holds_no_weave() {
    let registry = Registry::new(Vec::new(), Vec::new());

    assert_eq!(registry.weaves(), []);
}

#[test]
fn weave_kind_a_row_that_holds_another_weave_s_body_is_refused_at_load() {
    let body = weave("loop", "Design loop").to_json().expect("json");
    let store = row("other", "Design loop", Source::User, body.as_bytes());

    let refusal = Registry::load(&store, Vec::new(), Vec::new()).expect_err("refused");

    assert_eq!(refusal, "the weave row other holds the weave loop");
}

#[test]
fn weave_kind_a_row_whose_body_is_not_text_is_refused_at_load() {
    let store = row("loop", "Design loop", Source::User, &[0xff, 0xfe]);

    let refusal = Registry::load(&store, Vec::new(), Vec::new()).expect_err("refused");

    assert!(refusal.starts_with("the weave loop: "));
}

#[test]
fn weave_remove_a_removed_weave_leaves_the_registry_and_the_store() {
    let (mut store, mut registry) = with_one();

    let removed = registry.remove_weave(&mut store, "loop");

    assert_eq!(removed, Ok(()));
    assert_eq!(registry.weaves(), []);
    assert_eq!(store.resources(Kind::Weave).expect("rows"), []);
}

#[test]
fn weave_remove_a_weave_that_is_not_there_is_refused() {
    let (mut store, mut registry) = with_one();

    let refusal = registry.remove_weave(&mut store, "other");

    assert_eq!(refusal, Err(String::from("there is no weave other")));
    assert_eq!(registry.weaves(), [weave("loop", "Design loop")]);
}

#[test]
fn weave_remove_a_store_that_refuses_the_write_keeps_the_weave() {
    let (kept, mut registry) = with_one();
    let mut store = NoWrites(kept);

    let refusal = registry.remove_weave(&mut store, "loop");

    assert_eq!(refusal, Err(String::from("the weave: the store is full")));
    assert_eq!(registry.weaves(), [weave("loop", "Design loop")]);
}
