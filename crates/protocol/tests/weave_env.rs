// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A weave's settings as they cross (`specs/11-weaves.md`, `WEAVE-env`):
//! each by its kind, a secret by its variable and never a value, and a weave
//! from a client older than settings read as one with none.

use serde_json::{Value, json};
use thread_flow_protocol::{SettingsOp, WeaveInput, WeaveSettingRow};

fn op(value: &Value) -> SettingsOp {
    serde_json::from_value(value.clone()).expect("the operation")
}

fn the_loop(settings: Vec<WeaveSettingRow>) -> SettingsOp {
    SettingsOp::AddWeave {
        weave: WeaveInput {
            id: String::from("loop"),
            name: String::from("Design loop"),
            address: String::from("http://127.0.0.1:7711"),
            token_env: None,
            runs: None,
            settings,
        },
    }
}

#[test]
fn weave_env_an_add_with_settings_crosses_each_by_its_kind() {
    let json = json!({
        "kind": "add-weave",
        "weave": {
            "id": "loop",
            "name": "Design loop",
            "address": "http://127.0.0.1:7711",
            "settings": [
                {"kind": "typed", "name": "MODEL", "value": "small"},
                {"kind": "secret", "name": "KEY", "variable": "SERVICE_API_KEY"},
            ],
        },
    });
    let added = the_loop(vec![
        WeaveSettingRow::Typed {
            name: String::from("MODEL"),
            value: String::from("small"),
        },
        WeaveSettingRow::Secret {
            name: String::from("KEY"),
            variable: String::from("SERVICE_API_KEY"),
        },
    ]);

    assert_eq!(op(&json), added);
    assert_eq!(serde_json::to_value(&added).expect("json"), json);
}

#[test]
fn weave_env_an_add_from_a_client_older_than_settings_reads_as_one_with_none() {
    let json = json!({
        "kind": "add-weave",
        "weave": {"id": "loop", "name": "Design loop", "address": "http://127.0.0.1:7711"},
    });

    assert_eq!(op(&json), the_loop(Vec::new()));
    assert_eq!(
        serde_json::to_value(the_loop(Vec::new())).expect("json"),
        json
    );
}

#[test]
fn weave_env_a_secret_carries_no_value() {
    let refused = serde_json::from_value::<WeaveSettingRow>(
        json!({"kind": "secret", "name": "KEY", "value": "hunter2"}),
    );

    assert!(refused.is_err(), "{refused:?}");
}

#[test]
fn weave_env_the_model_kinds_cross_as_their_word_and_a_name_with_no_value() {
    let json = json!({
        "kind": "add-weave",
        "weave": {
            "id": "loop",
            "name": "Design loop",
            "address": "http://127.0.0.1:7711",
            "settings": [
                {"kind": "model_address", "name": "BASE_URL"},
                {"kind": "model_name", "name": "MODEL"},
            ],
        },
    });
    let added = the_loop(vec![
        WeaveSettingRow::ModelAddress {
            name: String::from("BASE_URL"),
        },
        WeaveSettingRow::ModelName {
            name: String::from("MODEL"),
        },
    ]);

    assert_eq!(op(&json), added);
    assert_eq!(serde_json::to_value(&added).expect("json"), json);
}
