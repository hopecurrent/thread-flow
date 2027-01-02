// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The program's registry: built-in profiles, templates, the first seed, and
//! the id a character name makes (`specs/06-resources.md`).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thread_flow_inference::{EffortField, Reasoning};
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::Store;
use thread_flow_ports::host::{Model, Tool};
use thread_flow_protocol::{ActionKind, Permission};
use thread_flow_server::registry::{
    builtin_providers, id_for, job_character, job_template, seed, templates,
};
use thread_flow_service::model_table::Preferences;
use thread_flow_service::resources::{
    BOOTSTRAP, CharacterTemplate, ProviderEffort, ProviderEffortField, ProviderProfile,
    ProviderQuirks, Registry, WeaveSetting,
};
use thread_flow_service::roles::Role;

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

fn model(provider: &str, name: &str) -> Model {
    Model {
        provider: provider.to_owned(),
        model: name.to_owned(),
    }
}

/// The program ships `openrouter`, `ollama`, and `llamacpp` as read-only built-in
/// profiles (`PROV-builtin`).
#[test]
fn the_builtin_profiles_are_the_chat_hosts_and_omit_the_decisions_wire() {
    let profiles = builtin_providers().expect("profiles");
    let ids: Vec<&str> = profiles.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(ids, vec!["openrouter", "llamacpp", "ollama"]);
    assert!(profiles.iter().any(|one| one.hosted));
    assert!(profiles.iter().any(|one| !one.hosted));
    assert!(profiles.iter().all(|one| one.enabled));
}

/// The built-in Ollama profile carries how long its host keeps a model loaded
/// to the request's profile (`PROV-fields`).
#[test]
fn the_builtin_ollama_profile_keeps_its_model_loaded_on_the_wire() {
    let ollama = builtin_providers()
        .expect("profiles")
        .into_iter()
        .find(|one| one.id == "ollama")
        .expect("the ollama profile");
    let wired = thread_flow_server::registry::wire_profile(&ollama, &|_| None);
    assert_eq!(wired.keep_alive.as_deref(), Some("30m"));
}

/// The Ollama profile of a registry loaded from a store sends the reasoning
/// effort the built-in profile states, in the field it names (`PROV-fields`,
/// `INF-effort`).
#[test]
fn the_loaded_ollama_profile_sends_its_effort_on_the_wire() {
    let store = MemoryStore::new();
    let registry = thread_flow_server::registry::load(&store).expect("a registry");
    let ollama = registry.provider("ollama").expect("the ollama profile");
    let wired = thread_flow_server::registry::wire_profile(ollama, &|_| None);
    assert_eq!(wired.quirks.effort, Some(Reasoning::Low));
    assert_eq!(wired.quirks.effort_field, EffortField::ReasoningEffort);
}

/// A person's profile keeps its effort and field through the store, and one
/// kept before the profile had them reads as stating none in `reasoning`,
/// as a profile that states none does (`PROV-fields`, `INF-effort`).
#[test]
fn a_kept_profile_keeps_its_effort_and_an_older_one_states_none() {
    let older = ProviderProfile::from_json(
        r#"{"id":"mine","label":"Mine","base_url":"http://127.0.0.1:11434/v1","hosted":false,
            "quirks":{"streams":true,"temperature":true,"json_schema":true,"preferences":false}}"#,
    )
    .expect("an older profile");
    assert_eq!(older.quirks.effort, None);
    assert_eq!(older.quirks.effort_field, ProviderEffortField::Reasoning);
    let wired = thread_flow_server::registry::wire_profile(&older, &|_| None);
    assert_eq!(wired.quirks.effort, None);
    assert!(wired.quirks.streams);

    let mut stated = older;
    stated.quirks.effort = Some(ProviderEffort::Medium);
    stated.quirks.effort_field = ProviderEffortField::ReasoningEffort;
    let kept = ProviderProfile::from_json(&stated.to_json().expect("json")).expect("a profile");
    assert_eq!(kept, stated);
    let wired = thread_flow_server::registry::wire_profile(&kept, &|_| None);
    assert_eq!(wired.quirks.effort, Some(Reasoning::Medium));
    assert_eq!(wired.quirks.effort_field, EffortField::ReasoningEffort);
}

/// The program ships `assistant`, `auditor`, `coder`, and `weaver` at version 1
/// (`CHAR-builtin`).
#[test]
fn the_builtin_templates_load_and_pass_their_checks() {
    let templates = templates().expect("templates");
    assert_eq!(
        templates
            .iter()
            .map(|one| one.id.as_str())
            .collect::<Vec<_>>(),
        vec!["assistant", "auditor", "coder", "weaver"]
    );
    assert!(templates.iter().all(|one| one.version == 1));
    assert!(
        templates
            .iter()
            .find(|one| one.id == "coder")
            .is_some_and(|one| one.capabilities.iter().any(|c| c == "write code"))
    );
}

/// The template with the id `id`, as shipped.
fn shipped(id: &str) -> CharacterTemplate {
    templates()
        .expect("templates")
        .into_iter()
        .find(|one| one.id == id)
        .expect("the template")
}

/// `weaver` carries `coder`'s tools and permissions, and adds the weaves capability and the
/// tools that propose a weave, which it may propose and never do alone, and that list the
/// weaves (`CHAR-builtin`, `WEAVE-propose-permit`, `WEAVE-list-tool`).
#[test]
fn the_weaver_has_the_coders_kit_and_writes_weaves() {
    let coder = shipped("coder");

    let weaver = shipped("weaver");

    let mut tools = coder.tools.clone();
    tools.extend([Tool::AddWeave, Tool::Weaves]);
    assert_eq!(weaver.tools, tools);
    assert_eq!(
        weaver.permissions,
        coder
            .permissions
            .clone()
            .with(ActionKind::ChangeDefinition, Permission::Propose)
    );
    assert!(weaver.capabilities.iter().any(|one| one == "write weaves"));
}

/// Of the shipped templates, only `weaver` may propose that a weave be added; the
/// others never change a definition (`WEAVE-propose-permit`), and none of them lists the
/// weaves (`WEAVE-list-tool`).
#[rstest::rstest]
#[case("assistant")]
#[case("auditor")]
#[case("coder")]
fn no_other_template_proposes_or_lists_a_weave(#[case] id: &str) {
    let template = shipped(id);

    assert_eq!(
        template.permissions.get(ActionKind::ChangeDefinition),
        Permission::Never
    );
    assert!(!template.tools.contains(&Tool::AddWeave));
    assert!(!template.tools.contains(&Tool::Weaves));
}

/// Every shipped template holds `look-up`, by which a character learns Thread Flow from its own
/// words (`CHAR-builtin`, `RUN-look-up`).
#[test]
fn every_template_looks_thread_flow_up() {
    let templates = templates().expect("templates");
    assert_eq!(templates.len(), 4);
    for template in templates {
        assert!(template.tools.contains(&Tool::LookUp), "{}", template.id);
    }
}

/// `weaver`'s prompt names the two scripts that say a weave is right, refuses the gate, and
/// holds the weavecode reference with `why`, `rests`, and the four kinds of rest
/// (`CHAR-builtin`).
#[rstest::rstest]
#[case("`.stol.json`")]
#[case("`check` script")]
#[case("`test` script")]
#[case("`run` tool")]
#[case("Never run the gate")]
#[case("# Weavecode")]
#[case("`why`")]
#[case("`rests`")]
#[case("`finished`")]
#[case("`failed`")]
#[case("`returned`")]
#[case("`forwarded`")]
#[case("\"otherwise\"")]
#[case("`says`")]
fn the_weavers_prompt_says(#[case] words: &str) {
    let weaver = shipped("weaver");

    assert!(weaver.prompt.contains(words), "{}", weaver.prompt.len());
}

#[test]
fn a_name_makes_a_resource_id() {
    assert_eq!(id_for("Example User"), "example-user");
    assert_eq!(id_for("  "), "character");
    assert_eq!(id_for("1st"), "character-1st");
    assert_eq!(id_for("a/b"), "a-b");
    assert_eq!(id_for(&"x".repeat(100)).len(), 64);
}

/// The first start with a built-in provider and a model seeds one character from
/// `assistant`, and the seed runs once (`BOOT-seed`, `BOOT-once`, `CAST-default`).
#[test]
fn the_first_seed_makes_one_character_and_fills_the_roles_once() {
    let mut store = MemoryStore::new();
    let mut registry = Registry::new(
        builtin_providers().expect("profiles"),
        templates().expect("templates"),
    );
    assert!(
        seed(
            &mut store,
            &mut registry,
            Some(&model("openrouter", "small")),
            "Example",
            at(1),
        )
        .expect("the seed")
    );
    assert_eq!(registry.characters().len(), 1);
    let one = &registry.characters()[0];
    assert_eq!(
        (one.name.as_str(), one.provider.as_str(), one.model.as_str()),
        ("Example", "openrouter", "small")
    );
    for role in Role::ALL {
        assert_eq!(registry.roles().get(role), Some("Example"));
    }
    assert!(store.setting(BOOTSTRAP).expect("the marker").is_some());
    assert!(
        !seed(
            &mut store,
            &mut registry,
            Some(&model("openrouter", "small")),
            "Example",
            at(2),
        )
        .expect("a second seed")
    );
}

/// With no model named, the first start seeds no character (`BOOT-none`).
#[test]
fn no_model_or_a_provider_that_is_not_builtin_seeds_nothing() {
    let mut store = MemoryStore::new();
    let mut registry = Registry::new(
        builtin_providers().expect("profiles"),
        templates().expect("templates"),
    );
    assert!(!seed(&mut store, &mut registry, None, "Example", at(1)).expect("no model"));
    assert!(
        !seed(
            &mut store,
            &mut registry,
            Some(&model("mine", "small")),
            "Example",
            at(1),
        )
        .expect("not built in")
    );
    assert!(registry.characters().is_empty());
    assert!(store.setting(BOOTSTRAP).expect("the marker").is_none());
}

/// At a fresh start on a model on this device, the job character is there, asks the seeded
/// character's local model at low effort, and is neither a template a person clones nor a
/// character a person gives work to (`CHAR-job`).
#[test]
fn the_job_character_runs_on_the_local_model_and_is_not_offered() {
    let mut store = MemoryStore::new();
    let mut registry = thread_flow_server::registry::load(&store).expect("a registry");
    assert!(job_character(&registry).expect("the template").is_none());
    seed(
        &mut store,
        &mut registry,
        Some(&model("ollama", "gpt-oss:20b")),
        "Example",
        at(1),
    )
    .expect("the seed");

    let job = job_character(&registry)
        .expect("the template")
        .expect("a job character");

    assert_eq!(job.template.id, "keeper");
    assert_eq!(job.model, model("ollama", "gpt-oss:20b"));
    assert_eq!(job.effort, Reasoning::Low);
    assert!(job.template.tools.is_empty());
    assert_eq!(
        job.template.permissions.get(ActionKind::Send),
        Permission::Never
    );
    assert!(registry.templates().iter().all(|one| one.id != "keeper"));
    assert!(registry.characters().iter().all(|one| one.name != "Keeper"));
    assert!(registry.characters().iter().all(|one| one.id != "keeper"));
}

/// A person whose characters run on a hosted model has no job character, so no job goes to
/// a hosted model (`CHAR-job`, `DOOR-job`).
#[test]
fn a_hosted_character_gives_no_job_character() {
    let mut store = MemoryStore::new();
    let mut registry = thread_flow_server::registry::load(&store).expect("a registry");
    seed(
        &mut store,
        &mut registry,
        Some(&model("openrouter", "small")),
        "Example",
        at(1),
    )
    .expect("the seed");

    assert!(job_character(&registry).expect("the template").is_none());
    assert_eq!(job_template().expect("the template").name, "Keeper");
}

/// A server on the loopback address that answers `GET /v1/models`, standing in for a
/// provider's host.
fn model_list() -> u16 {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = listener.local_addr().expect("its address").port();
    listener.set_nonblocking(true).expect("non-blocking");
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        runtime.block_on(async move {
            let app = axum::Router::new().route(
                "/v1/models",
                axum::routing::get(|| async { "{\"data\":[]}" }),
            );
            let listener = tokio::net::TcpListener::from_std(listener).expect("the listener");
            axum::serve(listener, app).await.expect("the server");
        });
    });
    port
}

/// A provider with no key under the name it needs is asked nothing, and the
/// test says where to write it (`PROV-test`, `PROG-env-file`).
#[test]
fn prov_test_with_no_key_nothing_is_asked_and_the_person_is_told_where_to_write_it() {
    let profile = builtin_providers()
        .expect("the shipped profiles")
        .into_iter()
        .find(|one| one.id == "openrouter")
        .expect("openrouter ships");
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let found = thread_flow_server::registry::test(
        &profile,
        &reqwest::Client::new(),
        runtime.handle(),
        &|_| None,
        Path::new("/data/env"),
    )
    .expect("a test result");
    assert_eq!(
        (found.ok, found.text.as_str()),
        (
            false,
            "no key for openrouter: write the line OPENROUTER_API_KEY=your-key in /data/env, \
             and start Thread Flow again"
        )
    );
}

/// A provider test sends `GET` to the profile's base URL and `/models`, and a 2xx answer
/// means the profile answered (`PROV-test`).
#[test]
fn prov_test_a_provider_test_asks_for_the_model_list_and_reads_a_2xx() {
    let port = model_list();
    let profile = ProviderProfile {
        id: String::from("local"),
        label: String::from("Local"),
        base_url: format!("http://127.0.0.1:{port}/v1"),
        key_env: Vec::new(),
        base_env: Vec::new(),
        models: Vec::new(),
        hosted: false,
        enabled: true,
        preferences: Preferences::default(),
        quirks: ProviderQuirks::default(),
        keep_alive: None,
        context_from: None,
        last_test: None,
    };
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let client = reqwest::Client::builder().build().expect("a client");
    let env = |_: &str| None;
    let found = thread_flow_server::registry::test(
        &profile,
        &client,
        runtime.handle(),
        &env,
        Path::new("/data/env"),
    )
    .expect("a test result");
    assert!(found.ok, "{}", found.text);
    assert!(found.text.contains("200"), "{}", found.text);
}

/// A fresh folder for `test`, outside the tree.
fn folder(test: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("server-registry-{test}-{}", std::process::id()));
    // A folder left from an earlier run goes first; none is no failure.
    drop(fs::remove_dir_all(&folder));
    fs::create_dir_all(&folder).expect("the folder");
    folder
}

/// A fixture place holding every file the design-loop weave is laid out with,
/// built here rather than read from a tree, so the test needs no weave in the
/// tree (`WEAVE-builtin`).
fn design_loop_place(test: &str) -> PathBuf {
    thread_flow_testkit::scaffold::design_loop_place(&folder(test))
}

/// At its start the hub ships the design-loop weave (`WEAVE-builtin`): it is
/// laid out under the data folder, held beside the person's weaves though the
/// store holds none of it, and listed by the `Settings` view with its file, its
/// port, its token variable, and its five settings (`WEAVE-settings`).
#[test]
fn weave_builtin_the_hub_start_registers_the_design_loop_weave() {
    let store = MemoryStore::new();
    let mut registry = thread_flow_server::registry::load(&store).expect("a registry");
    let data = folder("design-loop");
    let place = design_loop_place("design-loop-place");
    thread_flow_server::registry::ship_design_loop_at(&mut registry, &data, &place)
        .expect("the weave");

    // The body the registry holds: the person added nothing.
    let weave = registry.weave("design-loop").expect("the design loop");
    assert_eq!(weave.name, "Design Loop");
    assert_eq!(weave.address, "http://127.0.0.1:4251");
    assert_eq!(weave.token_env.as_deref(), Some("STOL_TOKEN"));
    let runs = weave.runs.as_ref().expect("Thread Flow runs it");
    assert_eq!(runs.port, 4251);
    // The weave is laid out under the data folder wherever the weave's folder
    // sits there; the app names no path of its own, so the body alone is
    // asserted. The file the weave runs is read back from that folder.
    let folder = thread_flow_server::design_loop::folder(&data);
    assert!(Path::new(&runs.file).is_file(), "{}", runs.file);
    assert!(Path::new(&runs.file).starts_with(&data), "{}", runs.file);
    assert_eq!(
        weave.settings,
        vec![
            WeaveSetting::typed("DESIGN_LOOP_SERVICE", "plain"),
            WeaveSetting::typed("OPENROUTER_URL", "http://127.0.0.1:11434/v1"),
            WeaveSetting::typed("DESIGN_LOOP_MODEL", "gpt-oss:20b"),
            WeaveSetting::typed("DESIGN_LOOP_REASONING", "low"),
            WeaveSetting::typed(
                "DESIGN_LOOP_DATA",
                &folder
                    .join(thread_flow_server::design_loop::DATA)
                    .to_string_lossy(),
            ),
        ]
    );

    // The person's store holds no weave: a restart ships it again.
    assert!(
        store
            .resources(thread_flow_domain::resource::Kind::Weave)
            .expect("rows")
            .is_empty()
    );

    // The `Settings` view lists it, as it lists any weave.
    let settings = thread_flow_service::settings::view(
        &registry,
        thread_flow_protocol::AttentionView {
            rows: Vec::new(),
            working: 0,
            more: 0,
        },
    );
    let row = settings
        .weaves
        .iter()
        .find(|one| one.id == "design-loop")
        .expect("the design loop in Settings");
    assert_eq!(row.name, "Design Loop");
    assert_eq!(row.address, "http://127.0.0.1:4251");
    assert_eq!(row.token_env.as_deref(), Some("STOL_TOKEN"));
    assert_eq!(row.runs.as_ref().map(|runs| runs.port), Some(4251));
    assert_eq!(row.settings.len(), 5);
}

/// `ship_design_loop_at` lays the weave out from the place it is given and
/// ships it (`WEAVE-builtin`): the file it names is under the data folder,
/// read from that place.
#[test]
fn ship_design_loop_at_lays_the_weave_out_from_the_place_it_is_given() {
    let store = MemoryStore::new();
    let mut registry = thread_flow_server::registry::load(&store).expect("a registry");
    let data = folder("design-loop-at");
    let place = design_loop_place("design-loop-at-place");

    thread_flow_server::registry::ship_design_loop_at(&mut registry, &data, &place)
        .expect("the weave");

    let weave = registry.weave("design-loop").expect("the design loop");
    let runs = weave.runs.as_ref().expect("Thread Flow runs it");
    // The files are laid out under the data folder, wherever the weave's folder
    // sits there: the app reads the weave from the place it is given and names
    // no tree path.
    assert!(Path::new(&runs.file).is_file(), "{}", runs.file);
    assert!(Path::new(&runs.file).starts_with(&data), "{}", runs.file);
}

/// A place that does not hold the weave fails, naming the place, and ships
/// nothing.
#[test]
fn ship_design_loop_at_names_the_place_when_it_does_not_hold_the_weave() {
    let store = MemoryStore::new();
    let mut registry = thread_flow_server::registry::load(&store).expect("a registry");
    let data = folder("design-loop-absent");
    let empty = data.join("a-place-with-no-weave");
    fs::create_dir_all(&empty).expect("the empty place");

    let why = thread_flow_server::registry::ship_design_loop_at(&mut registry, &data, &empty)
        .expect_err("a place with no weave fails");

    assert!(why.starts_with("the design-loop weave: "), "{why}");
    assert!(why.contains(&empty.display().to_string()), "{why}");
    assert!(registry.weave("design-loop").is_none());
}
