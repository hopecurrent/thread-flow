// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The model table as the program keeps it: what the settings offer, and the
//! table the store holds, section
//! 12).

use thread_flow_persistence::{MemoryStore, Request};
use thread_flow_ports::Store;
use thread_flow_ports::host::Model;
use thread_flow_server::doers::{CODE, PRICE};
use thread_flow_server::models::{
    CATALOG, SETTING, keep_catalog, kept_catalog, load, needs_catalog, offered, priced, stale,
    unpriced, unready,
};
use thread_flow_service::calls::Call;
use thread_flow_service::model_table::{ModelTable, Offered};

fn env_of(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    move |name| {
        pairs
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| (*value).to_owned())
    }
}

fn provider() -> Model {
    Model {
        provider: String::from("anthropic"),
        model: String::from("small"),
    }
}

fn offered_one(code: bool) -> Offered {
    Offered {
        model: provider(),
        input: 15.0,
        output: 15.0,
        hosted: true,
        code,
    }
}

#[test]
fn no_model_named_offers_nothing() {
    assert!(offered(None, &env_of(&[])).expect("offered").is_empty());
}

#[test]
fn the_named_model_comes_with_its_price_and_its_code_mark() {
    let got = offered(Some(&provider()), &env_of(&[(PRICE, "15"), (CODE, "1")])).expect("offered");
    assert_eq!(got, vec![offered_one(true)]);
}

#[test]
fn a_price_that_is_no_number_is_a_line_for_the_person() {
    assert!(offered(Some(&provider()), &env_of(&[(PRICE, "dear")])).is_err());
}

#[test]
fn a_store_with_no_table_takes_the_first_fill_and_keeps_it() {
    let mut store = MemoryStore::new();
    let table = load(&mut store, &[offered_one(true)], None).expect("a table");
    assert!(table.for_call(Call::Title).is_some());
    assert_eq!(
        store.requests(),
        vec![
            Request::Setting(String::from(SETTING)),
            Request::KeepSetting(
                String::from(SETTING),
                table.to_json().expect("json").into_bytes()
            ),
        ]
    );
}

#[test]
fn a_table_the_store_holds_answers_before_the_settings_do() {
    let kept = ModelTable::first_fill(&[Offered {
        model: Model {
            provider: String::from("other"),
            model: String::from("large"),
        },
        input: 1.0,
        output: 1.0,
        hosted: true,
        code: true,
    }]);
    let mut store = MemoryStore::new();
    store
        .keep_setting(SETTING, kept.to_json().expect("json").as_bytes())
        .expect("keep");
    let table = load(&mut store, &[offered_one(true)], None).expect("a table");
    assert_eq!(table, kept);
}

#[test]
fn an_empty_table_in_the_store_takes_the_first_fill() {
    let mut store = MemoryStore::new();
    store
        .keep_setting(
            SETTING,
            ModelTable::default().to_json().expect("json").as_bytes(),
        )
        .expect("keep");
    let table = load(&mut store, &[offered_one(true)], None).expect("a table");
    assert_eq!(
        table.for_call(Call::Title).expect("a row").model,
        provider()
    );
}

#[test]
fn text_that_is_no_table_is_a_line_for_the_person() {
    let mut store = MemoryStore::new();
    store.keep_setting(SETTING, b"not a table").expect("keep");
    assert!(load(&mut store, &[offered_one(true)], None).is_err());
}

#[test]
fn the_first_fill_holds_no_row_for_a_run() {
    let mut store = MemoryStore::new();
    let set = Offered {
        model: Model {
            provider: String::from("set"),
            model: String::from("a"),
        },
        input: 5.0,
        output: 5.0,
        hosted: true,
        code: true,
    };
    let cheap = Offered {
        model: Model {
            provider: String::from("cheap"),
            model: String::from("b"),
        },
        input: 0.1,
        output: 0.1,
        hosted: true,
        code: false,
    };
    let table = load(&mut store, &[set, cheap], None).expect("a table");
    assert!(table.for_call(Call::Run).is_none());
    assert_eq!(
        table
            .for_call(Call::Title)
            .expect("a title row")
            .model
            .provider,
        "cheap"
    );
}

/// A catalog of two models, as OpenRouter's own catalog states them.
fn catalog() -> thread_flow_inference::Catalog {
    thread_flow_inference::Catalog::from_openrouter(catalog_body(), "1732500000")
        .expect("a catalog")
}

/// A table offering `model`, one row for each call.
fn table_of(model: &Model) -> ModelTable {
    ModelTable::first_fill(&[Offered {
        model: model.clone(),
        input: 0.0,
        output: 0.0,
        hosted: true,
        code: true,
    }])
}

#[test]
fn a_catalog_prices_the_rows_whose_model_it_states() {
    let table = table_of(&Model {
        provider: String::from("openrouter"),
        model: String::from("openai/gpt-4o-mini"),
    });
    let priced = priced(&table, &catalog()).expect("a table");
    let row = priced.for_call(Call::Title).expect("a row");
    assert!((row.input - 0.15).abs() < 1e-9, "{row:?}");
    assert!((row.output - 0.6).abs() < 1e-9, "{row:?}");
    assert_eq!(
        row.price_source.as_deref(),
        Some(thread_flow_inference::catalog::OPENROUTER)
    );
    assert_eq!(row.price_fetched.as_deref(), Some("1732500000"));
}

#[test]
fn a_row_whose_model_the_catalog_does_not_state_keeps_its_price() {
    let table = table_of(&provider());
    let priced = priced(&table, &catalog()).expect("a table");
    let row = priced.for_call(Call::Title).expect("a row");
    assert_eq!(row.input, 0.0);
    assert_eq!(row.price_source, None);
}

#[test]
fn a_catalog_older_than_a_week_is_stale() {
    let catalog = catalog();
    assert!(stale(&catalog, 1732500000 + 8 * 24 * 60 * 60));
    assert!(!stale(&catalog, 1732500000 + 6 * 24 * 60 * 60));
    let mut broken = catalog;
    broken.fetched = String::from("not a time");
    assert!(stale(&broken, 1732500000));
}

#[test]
fn a_catalog_the_store_keeps_comes_back() {
    let mut store = MemoryStore::new();
    assert_eq!(kept_catalog(&store).expect("a catalog"), None);
    keep_catalog(&mut store, &catalog()).expect("kept");
    assert_eq!(kept_catalog(&store).expect("a catalog"), Some(catalog()));
}

#[test]
fn a_stored_catalog_that_is_no_catalog_is_a_line_for_the_person() {
    let mut store = MemoryStore::new();
    store.keep_setting(CATALOG, b"not a catalog").expect("kept");
    assert!(kept_catalog(&store).is_err());
}

#[test]
fn a_table_with_a_model_on_openrouter_needs_the_catalog() {
    let model = Model {
        provider: String::from("openrouter"),
        model: String::from("deepseek/deepseek-v4.1-flash"),
    };
    assert!(needs_catalog(&table_of(&model)));
}

#[test]
fn a_table_of_models_on_the_device_needs_no_catalog() {
    let model = Model {
        provider: String::from("ollama"),
        model: String::from("qwen3:8b"),
    };
    assert!(!needs_catalog(&table_of(&model)));
}

#[test]
fn an_empty_table_needs_no_catalog() {
    assert!(!needs_catalog(
        &unpriced(&MemoryStore::new(), &[]).expect("a table")
    ));
}

#[test]
fn the_unpriced_table_is_the_first_fill_and_keeps_nothing() {
    let store = MemoryStore::new();
    let table = unpriced(&store, &[offered_one(false)]).expect("a table");
    assert_eq!(table, ModelTable::first_fill(&[offered_one(false)]));
    assert_eq!(store.setting(SETTING).expect("the store reads"), None);
}

fn shipped() -> Vec<thread_flow_inference::Profile> {
    thread_flow_inference::profiles::all().expect("the shipped profiles")
}

fn on(provider: &str) -> Model {
    Model {
        provider: String::from(provider),
        model: String::from("some/model"),
    }
}

#[test]
fn a_provider_thread_flow_does_not_ship_cannot_run() {
    let why = unready(&on("anthropic"), &shipped(), &env_of(&[]));
    assert!(why.is_some_and(|why| why.contains("no profile named anthropic")));
}

#[test]
fn a_provider_with_no_key_cannot_run() {
    let why = unready(&on("openrouter"), &shipped(), &env_of(&[]));
    assert!(why.is_some_and(|why| why.contains("OPENROUTER_API_KEY")));
}

#[test]
fn a_provider_with_its_key_can_run() {
    let env = env_of(&[("OPENROUTER_API_KEY", "sk-test")]);
    assert_eq!(unready(&on("openrouter"), &shipped(), &env), None);
}

#[test]
fn a_model_on_the_device_needs_no_key() {
    assert_eq!(unready(&on("ollama"), &shipped(), &env_of(&[])), None);
}

/// The body OpenRouter's catalog answers with: two models and their prices.
fn catalog_body() -> &'static str {
    r#"{"data": [
        {"id": "openai/gpt-4o-mini", "pricing": {"prompt": "0.00000015", "completion": "0.0000006"}},
        {"id": "anthropic/claude-sonnet-4.6", "pricing": {"prompt": "0.000003", "completion": "0.000015"}}
    ]}"#
}

#[test]
fn a_catalog_is_read_from_the_address_it_names() {
    use thread_flow_server::models::read;
    use thread_flow_server::trace::Tracer;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let listener = runtime.block_on(async {
        tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port")
    });
    let at = listener.local_addr().expect("an address");
    let body = catalog_body();
    runtime.spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("a request");
        let mut buffer = vec![0_u8; 8192];
        drop(stream.read(&mut buffer).await);
        let answer = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
            body.len()
        );
        stream
            .write_all(answer.as_bytes())
            .await
            .expect("an answer");
    });
    let client = reqwest::Client::builder().build().expect("a client");
    let read = read(
        &client,
        runtime.handle().clone(),
        &Tracer::new(),
        "1732500000",
        &format!("http://{at}/catalog"),
    )
    .expect("the catalog reads");
    assert_eq!(read.len(), 2);
    assert!(read.price("openai/gpt-4o-mini").is_some());
}

#[test]
fn a_catalog_whose_address_is_not_a_url_is_none() {
    use thread_flow_server::models::read;
    use thread_flow_server::trace::Tracer;

    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let client = reqwest::Client::builder().build().expect("a client");
    assert!(
        read(
            &client,
            runtime.handle().clone(),
            &Tracer::new(),
            "1732500000",
            "not a url",
        )
        .is_none()
    );
}
