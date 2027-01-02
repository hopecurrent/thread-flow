// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Thread Flow runs a weave itself (`crates/server/src/weave_runs.rs` and
//! the composition root): `WEAVE-runs`, `WEAVE-runs-start`,
//! `WEAVE-runs-fault`, `WEAVE-runs-same-weave`, `WEAVE-stop`,
//! `WEAVE-stop-signal`, `WEAVE-left`, and the server's form of
//! `WEAVE-stop-test` and of `WEAVE-left-test`, `specs/11-weaves.md`.
//!
//! No test here starts the real `stol`. The process is a small shell script
//! that stands in for it, made a program by the test kit
//! (`thread_flow_testkit::program`). The runner's tests answer its health with a
//! double; the server's tests answer it over loopback, with the stand-in
//! weave the adapter's tests use.

mod common;

use common::far::{Canned, Far, locked};
use common::{AnswersHealth, HealthOnly, Refuses, Scratch, WAIT, runs_with};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use thread_flow_domain::resource::{Kind, Resource, Source};
use thread_flow_persistence::MemoryStore;
use thread_flow_persistence::sqlite::SqliteStore;
use thread_flow_ports::Clock;
use thread_flow_ports::Store as _;
use thread_flow_ports::host::Model;
use thread_flow_ports::weave::{Health, Reason, Running, WeaveError};
use thread_flow_protocol::{Intent, SettingsOp, ViewRef, WeaveInput, WeaveRuns};
use thread_flow_server::args::Options;
use thread_flow_server::disk::DiskFiles;
use thread_flow_server::http::Sent;
use thread_flow_server::leftover;
use thread_flow_server::log::FileSlot;
use thread_flow_server::run::{self, Door};
use thread_flow_server::supervisor::AppModel;
use thread_flow_server::supervisor::{ASK_TO_STOP, STOP_WITHIN, Sleep, Supervisor};
use thread_flow_server::threading::{self, Run};
use thread_flow_server::weave_runs::{Runner, Runs, app_model, sha256, start, wanted};
use thread_flow_service::permissions::Permissions;
use thread_flow_service::resources::{
    CharacterTemplate, ProviderProfile, Registry, SettingValue, WeaveBody, WeaveSetting,
};
use thread_flow_testkit::program::{alive, ask_to_stop, gone, program, stoppable};
use tokio::sync::broadcast::Receiver;

/// A weave of two made-up states, as written.
const WRITTEN: &[u8] =
    br#"{"weavecode":0.1,"start":"teal","state":{"teal":{"move":[{"completed":"smew"}]},"smew":{"rests":"finished"}}}"#;

/// The stand-in for `stol`. It is handed `--stop-with-stdin --host
/// THREADING`, and `here` is the threading's folder, named by the weave's
/// id. A weave whose id starts with `ends` ends at once with words; one
/// whose id starts with `deaf` does not stop when asked, and starts a
/// process that does not either, whose id, as its `sh` gave it, it says in
/// `child`; any other says its process id, says it is ready, and ends when
/// asked, as `stol --stop-with-stdin` does once its standard input closes.
const STAND_IN: &str = r#"here=$(dirname "$3")
printf '%s' "${STAND_IN_KEY-unset}" > "$here/key"
case "$(basename "$here")" in
ends*)
  echo "the weave has a fault" >&2
  exit 3
  ;;
deaf*)
  sleep 120 &
  echo $! > "$here/child"
  echo $$ > "$here/pid"
  : > "$here/ready"
  wait $!
  exit 0
  ;;
esac
echo $$ > "$here/pid"
: > "$here/ready"
cat > /dev/null
exit 0
"#;

/// Writes the stand-in at `file` as a program, and gives the place the
/// system starts it by.
fn stand_in_at(file: &Path) -> PathBuf {
    program(file, STAND_IN)
}

/// The real clock.
struct Real;

impl Clock for Real {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

/// Whether a process started from the threading of the weave `id` under
/// `data` runs: its command line holds the threading's path.
fn runs_from_threading(data: &Path, id: &str) -> bool {
    runs_with(threading::path(data, id).as_os_str())
}

/// Waits, in real time and for [`WAIT`] at most, until `file` is there, and
/// gives what it holds.
fn once_there(file: &Path) -> String {
    let began = Instant::now();
    while !file.exists() {
        assert!(began.elapsed() < WAIT, "{} never came", file.display());
        thread::sleep(Duration::from_millis(5));
    }
    fs::read_to_string(file).unwrap_or_default()
}

/// The process id the stand-in of the weave `id` wrote under `data`, as its
/// `sh` gave it.
fn pid_of(data: &Path, id: &str) -> String {
    once_there(&threading::folder(data, id).join("pid"))
        .trim()
        .to_owned()
}

// The runner, with a double for the health.

/// The health double: for the weave at each address, it waits until the
/// stand-in says it is ready and answers the SHA-256 the test set; an
/// address the test set nothing for is not reached.
#[derive(Clone)]
struct Healths {
    data: PathBuf,
    by_address: Arc<Mutex<Vec<(String, String, String)>>>,
}

impl Healths {
    fn under(data: &Path) -> Healths {
        Healths {
            data: data.to_path_buf(),
            by_address: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// The weave `id` at `port` answers `sum` as its weave's SHA-256.
    fn answers(&self, id: &str, port: u16, sum: &str) {
        self.by_address
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((
                format!("http://127.0.0.1:{port}"),
                id.to_owned(),
                sum.to_owned(),
            ));
    }
}

impl AnswersHealth for Healths {
    fn health(&self, at: &Running) -> Result<Health, WeaveError> {
        let set = self
            .by_address
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(address, _, _)| *address == at.address)
            .cloned();
        let (_, id, sum) =
            set.ok_or_else(|| WeaveError::new(Reason::Unreachable, "nothing answers"))?;
        once_there(&threading::folder(&self.data, &id).join("ready"));
        Ok(Health {
            build: String::from("0.1.0"),
            weavecode: String::from("0.1"),
            name: id,
            sha256: sum,
        })
    }
}

/// A runner over the stand-in, with what a test reads and changes: the
/// registry, the store its weaves are kept in, the health double, and what
/// each look told.
struct Bench {
    scratch: Scratch,
    data: PathBuf,
    registry: Arc<Mutex<Registry>>,
    store: MemoryStore,
    healths: Healths,
    told: Arc<Mutex<Vec<Vec<String>>>>,
}

impl Bench {
    fn new(test: &str) -> Bench {
        let scratch = Scratch::new(test);
        let data = scratch.join("data");
        Bench {
            healths: Healths::under(&data),
            data,
            scratch,
            registry: Arc::new(Mutex::new(Registry::default())),
            store: MemoryStore::new(),
            told: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn file(&self, id: &str) -> PathBuf {
        self.scratch.join(&format!("{id}.stol.json"))
    }

    fn registry(&self) -> std::sync::MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Adds a weave to the registry: one Thread Flow runs at `port`, or one
    /// somebody else started when `port` is none.
    fn add(&mut self, id: &str, port: Option<u16>) {
        self.add_with(id, port, Vec::new());
    }

    /// Adds a weave as [`Bench::add`] does, with `settings`.
    fn add_with(&mut self, id: &str, port: Option<u16>, settings: Vec<WeaveSetting>) {
        let file = self.file(id);
        fs::write(&file, WRITTEN).expect("the weave's file");
        let runs = port.map(|port| thread_flow_service::resources::WeaveRuns {
            file: file.display().to_string(),
            port,
        });
        let body = WeaveBody {
            id: id.to_owned(),
            name: id.to_uppercase(),
            address: runs.as_ref().map_or_else(
                || String::from("http://127.0.0.1:9"),
                thread_flow_service::resources::WeaveRuns::address,
            ),
            token_env: None,
            source: Source::User,
            runs,
            settings,
        };
        let registry = Arc::clone(&self.registry);
        registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .add_weave(&mut self.store, body, SystemTime::UNIX_EPOCH)
            .expect("the weave is added");
    }

    /// Adds a weave Thread Flow runs at `port` whose health answers the
    /// SHA-256 of its file.
    fn add_running(&mut self, id: &str, port: u16) {
        self.add(id, Some(port));
        self.healths.answers(id, port, &sha256(WRITTEN));
    }

    /// The registry anew from the store, with the providers `near`, on
    /// this device, and `far`, hosted, and one character, `scribe`, whose
    /// model is `model` at `provider`.
    fn cast(&mut self, provider: &str, model: &str) {
        let template = CharacterTemplate {
            id: String::from("assistant"),
            version: 1,
            name: String::from("Assistant"),
            prompt: String::from("Help the person."),
            capabilities: Vec::new(),
            tools: Vec::new(),
            permissions: Permissions::default(),
        };
        let mut registry = Registry::load(
            &self.store,
            vec![provider_of("near", false), provider_of("far", true)],
            vec![template],
        )
        .expect("a registry");
        registry
            .clone_character(
                &mut self.store,
                "assistant",
                "scribe",
                "Scribe",
                provider,
                model,
                SystemTime::UNIX_EPOCH,
            )
            .expect("the character");
        *self.registry() = registry;
    }

    /// The character `scribe` takes `model` at `provider`.
    fn remodel(&mut self, provider: &str, model: &str) {
        let registry = Arc::clone(&self.registry);
        let mut registry = registry.lock().unwrap_or_else(PoisonError::into_inner);
        let mut spec = registry.character("scribe").cloned().expect("scribe");
        spec.provider = provider.to_owned();
        spec.model = model.to_owned();
        registry
            .update_character(&mut self.store, spec, SystemTime::UNIX_EPOCH)
            .expect("the character changes");
    }

    fn remove(&mut self, id: &str) {
        let registry = Arc::clone(&self.registry);
        registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove_weave(&mut self.store, id)
            .expect("the weave is removed");
    }

    /// The stand-in, written in the scratch folder, and the place the
    /// system starts it by.
    fn stand_in(&self) -> PathBuf {
        stand_in_at(&self.scratch.join("stand-in"))
    }

    /// A runner whose `stol` is the stand-in.
    fn runner(&self) -> Runner {
        self.runner_of(self.stand_in())
    }

    /// A runner whose `stol` is at `stol`.
    fn runner_of(&self, stol: PathBuf) -> Runner {
        self.runner_over(Supervisor::new(
            stol,
            Box::new(Real),
            Box::new(Sleep),
            Arc::new(|_| None),
        ))
    }

    /// A runner over `supervisor`.
    fn runner_over(&self, supervisor: Supervisor) -> Runner {
        let told = Arc::clone(&self.told);
        Runner::new(
            supervisor,
            Box::new(DiskFiles),
            Box::new(HealthOnly(self.healths.clone())),
            &self.data,
            Arc::clone(&self.registry),
            Box::new(move |said| {
                told.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(said.to_vec());
            }),
        )
    }

    fn fault(&self, id: &str) -> Option<String> {
        self.registry().weave_fault(id).map(str::to_owned)
    }

    fn told(&self) -> Vec<Vec<String>> {
        self.told
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// A provider: on this device at Ollama's address, its own address
/// variable `NEAR_HOST`, or hosted.
fn provider_of(id: &str, hosted: bool) -> ProviderProfile {
    let base_url = if hosted {
        "https://far.example/v1"
    } else {
        "http://127.0.0.1:11434/v1/"
    };
    ProviderProfile::from_json(
        &json!({
            "id": id,
            "label": id.to_uppercase(),
            "base_url": base_url,
            "base_env": ["NEAR_HOST"],
            "hosted": hosted,
        })
        .to_string(),
    )
    .expect("a provider")
}

/// The settings `MODEL_URL`, which takes the address of the model this app
/// uses, and `STAND_IN_KEY`, which the stand-in notes, its name.
fn model_settings() -> Vec<WeaveSetting> {
    vec![
        WeaveSetting {
            name: String::from("MODEL_URL"),
            value: SettingValue::ModelAddress,
        },
        WeaveSetting {
            name: String::from("STAND_IN_KEY"),
            value: SettingValue::ModelName,
        },
    ]
}

/// The ids of the weaves a runner has started.
fn ids(runner: &Runner) -> Vec<String> {
    runner.started().into_iter().map(|one| one.0).collect()
}

/// The process ids of the weaves a runner has started, as text.
fn processes(runner: &Runner) -> Vec<String> {
    runner
        .started()
        .into_iter()
        .map(|one| one.1.to_string())
        .collect()
}

/// `WEAVE-runs`: a weave whose body holds `runs` is one Thread Flow runs,
/// with its file, its port, and its token variable; any other is not.
#[test]
fn weave_runs_only_a_weave_with_runs_is_one_thread_flow_runs() {
    let mut bench = Bench::new("runs-wanted");
    bench.add("mine", Some(7811));
    bench.add("theirs", None);

    let wanted = wanted(&bench.registry(), &AppModel::None);

    assert_eq!(
        wanted,
        [Run {
            id: String::from("mine"),
            weave: bench.file("mine"),
            port: 7811,
            token_env: None,
            settings: Vec::new(),
            model: None,
        }]
    );
}

/// `WEAVE-start-env`: the model this app uses is the model of the character
/// a card's run takes, or the one the program was started with; on this
/// device its address is its provider's base URL as the program calls it,
/// with no `/` at its end, its address variable winning; at a hosted
/// provider it holds nothing; with neither it is none.
#[test]
fn weave_start_env_the_apps_model_is_its_characters_at_its_providers_address() {
    let mut bench = Bench::new("runs-app-model");
    bench.cast("near", "qwen3:8b");
    let fallback = Model {
        provider: String::from("near"),
        model: String::from("fallback"),
    };
    let on_device = |address: &str, name: &str| AppModel::OnDevice {
        address: address.to_owned(),
        name: name.to_owned(),
    };
    let moved =
        |name: &str| (name == "NEAR_HOST").then(|| String::from("http://127.0.0.2:11434/v1"));

    let near = app_model(&bench.registry(), Some(&fallback), &|_| None);
    let near_moved = app_model(&bench.registry(), None, &moved);
    bench.remodel("far", "a-hosted-model");
    let far = app_model(&bench.registry(), None, &|_| None);
    let uncast = Registry::load(
        &MemoryStore::new(),
        vec![provider_of("near", false)],
        Vec::new(),
    )
    .expect("a registry");

    assert_eq!(
        (
            near,
            near_moved,
            far,
            app_model(&uncast, Some(&fallback), &|_| None),
            app_model(&uncast, None, &|_| None),
        ),
        (
            on_device("http://127.0.0.1:11434/v1", "qwen3:8b"),
            on_device("http://127.0.0.2:11434/v1", "qwen3:8b"),
            AppModel::Hosted,
            on_device("http://127.0.0.1:11434/v1", "fallback"),
            AppModel::None,
        )
    );
}

/// `WEAVE-start-env`, `WEAVE-runs-start`: a change of the model this app
/// uses starts again each weave whose setting takes it, with the new
/// model, and leaves a weave that takes none running.
#[test]
fn weave_start_env_a_change_of_the_apps_model_starts_again_each_weave_that_takes_it() {
    let mut bench = Bench::new("runs-model-change");
    bench.cast("near", "qwen3:8b");
    bench.add_with("takes", Some(7831), model_settings());
    bench.healths.answers("takes", 7831, &sha256(WRITTEN));
    bench.add_running("plain", 7832);
    let mut runner = bench.runner();
    runner.look();
    let key = threading::folder(&bench.data, "takes").join("key");
    let by_id = |runner: &Runner| {
        runner
            .started()
            .into_iter()
            .map(|(id, pid)| (id, pid.to_string()))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let (said, first) = (once_there(&key), by_id(&runner));
    for note in ["key", "ready"] {
        fs::remove_file(threading::folder(&bench.data, "takes").join(note)).expect("removed");
    }
    bench.remodel("near", "llama3:8b");

    runner.look();

    let then = by_id(&runner);
    assert_eq!(
        (said.as_str(), once_there(&key).as_str()),
        ("qwen3:8b", "llama3:8b")
    );
    assert_eq!(then["plain"], first["plain"], "plain runs on");
    assert_ne!(then["takes"], first["takes"], "takes started again");
    assert!(gone(&first["takes"]));
}

/// `WEAVE-runs-start`, `WEAVE-threading`: a look starts each wanted weave
/// from a threading written under the data folder, and keeps no fault.
#[test]
fn weave_runs_start_a_look_starts_each_wanted_weave_from_its_threading() {
    let mut bench = Bench::new("runs-start");
    bench.add_running("mine", 7812);
    let mut runner = bench.runner();

    runner.look();

    let threading = fs::read_to_string(threading::path(&bench.data, "mine")).unwrap_or_default();
    assert_eq!(
        (
            ids(&runner),
            threading.contains("\"port\": 7812"),
            bench.fault("mine")
        ),
        (vec![String::from("mine")], true, None),
        "{threading}"
    );
}

/// `WEAVE-runs-start`: a second look, with nothing changed, starts nothing
/// more and tells nothing.
#[test]
fn weave_runs_start_a_second_look_starts_nothing_more() {
    let mut bench = Bench::new("runs-twice");
    bench.add_running("mine", 7813);
    let mut runner = bench.runner();
    runner.look();
    let first = processes(&runner);

    runner.look();

    assert_eq!((processes(&runner), bench.told().len()), (first, 1));
}

/// `WEAVE-runs-fault`: a weave that does not start keeps why in the
/// registry, and the weave after it still starts.
#[test]
fn weave_runs_fault_a_weave_that_does_not_start_keeps_why_and_the_next_still_starts() {
    let mut bench = Bench::new("runs-fault");
    bench.add("ends-early", Some(7814));
    bench.add_running("mine", 7815);
    let mut runner = bench.runner();

    runner.look();

    assert_eq!(
        (ids(&runner), bench.fault("ends-early"), bench.fault("mine")),
        (
            vec![String::from("mine")],
            Some(String::from(
                "the weave ends-early did not start: stol ended with status 3: the weave has a fault"
            )),
            None
        )
    );
}

/// `WEAVE-runs-fault`: the look tells the fault's words, for the log.
#[test]
fn weave_runs_fault_the_look_tells_the_faults_words() {
    let mut bench = Bench::new("runs-told");
    bench.add("ends-early", Some(7816));
    let mut runner = bench.runner();

    runner.look();

    assert_eq!(
        bench.told(),
        [[String::from(
            "the weave ends-early did not start: stol ended with status 3: the weave has a fault"
        )]]
    );
}

/// `WEAVE-runs-fault`: a weave that did not start is not tried again while
/// it is wanted as it was.
#[test]
fn weave_runs_fault_a_weave_that_did_not_start_is_not_tried_again() {
    let mut bench = Bench::new("runs-once");
    bench.add("ends-early", Some(7817));
    let mut runner = bench.runner();
    runner.look();

    runner.look();

    assert_eq!(bench.told().len(), 1);
}

/// `WEAVE-runs-fault`: with no `stol` binary, the fault says so and names
/// `cargo xtask stol`, and nothing else fails.
#[test]
fn weave_runs_fault_with_no_stol_binary_the_fault_names_cargo_xtask_stol() {
    let mut bench = Bench::new("runs-no-binary");
    bench.add_running("mine", 7818);
    let absent = bench.scratch.join("no-stol");
    let mut runner = bench.runner_of(absent.clone());

    runner.look();

    assert_eq!(
        (ids(&runner), bench.fault("mine")),
        (
            Vec::new(),
            Some(format!(
                "the weave mine did not start: no stol binary is at {}; cargo xtask stol fetches it",
                absent.display()
            ))
        )
    );
}

/// `WEAVE-runs-same-weave`: a health whose SHA-256 is not the weave file's
/// is another weave answering at the port: a fault, and the child is
/// stopped.
#[test]
fn weave_runs_same_weave_another_weave_at_the_port_is_a_fault_and_the_child_is_stopped() {
    let mut bench = Bench::new("runs-other");
    bench.add("mine", Some(7819));
    bench
        .healths
        .answers("mine", 7819, &sha256(b"another weave"));
    let mut runner = bench.runner();

    runner.look();

    let child = pid_of(&bench.data, "mine");
    assert_eq!(
        (ids(&runner), gone(&child), bench.fault("mine")),
        (
            Vec::new(),
            true,
            Some(String::from(
                "the weave mine did not start: another weave answers at this port"
            ))
        )
    );
}

/// `WEAVE-runs-same-weave`: a weave file that cannot be read cannot be
/// compared, and that is a fault too, with the child stopped.
#[test]
fn weave_runs_same_weave_a_file_that_cannot_be_read_is_a_fault_and_the_child_is_stopped() {
    let mut bench = Bench::new("runs-unread");
    bench.add_running("mine", 7820);
    fs::remove_file(bench.file("mine")).expect("the file is taken away");
    let mut runner = bench.runner();

    runner.look();

    let fault = bench.fault("mine").unwrap_or_default();
    assert_eq!(
        (
            ids(&runner),
            fault.starts_with("the weave mine did not start: its file ")
        ),
        (Vec::new(), true),
        "{fault}"
    );
}

/// `WEAVE-runs-start`: a weave the person removes is stopped at the next
/// look.
#[test]
fn weave_runs_start_a_weave_removed_is_stopped_at_the_next_look() {
    let mut bench = Bench::new("runs-removed");
    bench.add_running("mine", 7821);
    let mut runner = bench.runner();
    runner.look();
    let child = pid_of(&bench.data, "mine");
    bench.remove("mine");

    runner.look();

    assert_eq!((ids(&runner), gone(&child)), (Vec::new(), true));
}

/// `WEAVE-runs-fault`: a weave removed after it did not start, and added
/// again, is tried again.
#[test]
fn weave_runs_fault_a_weave_added_again_is_tried_again() {
    let mut bench = Bench::new("runs-again");
    bench.add("ends-early", Some(7822));
    let mut runner = bench.runner();
    runner.look();
    bench.remove("ends-early");
    runner.look();
    bench.add("ends-early", Some(7822));

    runner.look();

    assert_eq!(bench.told().len(), 3);
}

/// `WEAVE-stop`: the runner's stop stops every process it started.
#[test]
fn weave_stop_the_runners_stop_stops_every_process_it_started() {
    let mut bench = Bench::new("runs-stop");
    bench.add_running("mine", 7823);
    bench.add_running("other", 7824);
    let mut runner = bench.runner();
    runner.look();
    let children = [pid_of(&bench.data, "mine"), pid_of(&bench.data, "other")];

    let refused = runner.stop();

    let left: Vec<&String> = children.iter().filter(|id| !gone(id)).collect();
    assert_eq!(
        (refused, children.len(), left, ids(&runner)),
        (Vec::new(), 2, Vec::new(), Vec::new())
    );
}

/// `WEAVE-stop`: once the server has begun to stop, a look starts nothing.
#[test]
fn weave_stop_once_the_server_leaves_a_look_starts_nothing() {
    let mut bench = Bench::new("runs-leaving");
    bench.add_running("mine", 7825);
    let mut runner = bench.runner();
    runner.leaving().store(true, Ordering::Relaxed);

    runner.look();

    assert_eq!(
        (ids(&runner), threading::path(&bench.data, "mine").exists()),
        (Vec::new(), false)
    );
}

/// `WEAVE-runs-same-weave`: the SHA-256 is written as a weave's health
/// writes it, in lowercase hexadecimal.
#[test]
fn weave_runs_same_weave_the_sha_256_is_lowercase_hexadecimal() {
    let sum = sha256(b"abc");

    assert_eq!(
        sum,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

// The runner on its own thread.

/// A runner started on its thread, with its bench.
fn on_its_thread(test: &str) -> (Bench, Runs) {
    let mut bench = Bench::new(test);
    bench.add_running("mine", 7826);
    let runs = start(bench.runner()).expect("the thread starts");
    (bench, runs)
}

/// `WEAVE-runs-start`: started on its own thread, the runner looks at once,
/// with nobody waiting for it.
#[test]
fn weave_runs_start_on_its_own_thread_the_runner_looks_at_once() {
    let (bench, runs) = on_its_thread("runs-thread");

    let child = pid_of(&bench.data, "mine");

    assert!(alive(&child));
    runs.stop();
}

/// `WEAVE-stop`: the stop returns once no process the runner started
/// remains, and a second stop does nothing.
#[test]
fn weave_stop_the_threads_stop_leaves_no_process_and_a_second_does_nothing() {
    let (bench, runs) = on_its_thread("runs-thread-stop");
    let child = pid_of(&bench.data, "mine");

    runs.stop();
    runs.stop();

    assert!(gone(&child));
}

/// `WEAVE-stop`: a stop the system refused no step of tells the root
/// nothing: the root was told of the look that started the weave, and of
/// nothing after it.
#[test]
fn weave_stop_a_stop_the_system_refused_nothing_of_tells_the_root_nothing() {
    let (bench, runs) = on_its_thread("runs-thread-stop-told");
    let _child = pid_of(&bench.data, "mine");

    runs.stop();

    assert_eq!(bench.told(), [Vec::<String>::new()]);
}

/// `WEAVE-stop`: a runner that is let go without a stop stops what it
/// started too.
#[test]
fn weave_stop_a_runner_let_go_stops_what_it_started() {
    let (bench, runs) = on_its_thread("runs-thread-drop");
    let child = pid_of(&bench.data, "mine");

    drop(runs);

    assert!(gone(&child));
}

/// `WEAVE-runs-start`: a look asked for after the registry gained a weave
/// starts that weave, on the runner's thread.
#[test]
fn weave_runs_start_a_look_asked_for_starts_a_weave_added_since() {
    let (mut bench, runs) = on_its_thread("runs-thread-look");
    bench.add_running("later", 7827);

    runs.look();

    let child = pid_of(&bench.data, "later");
    assert!(alive(&child));
    runs.stop();
}

// The server: the composition root runs the weaves.

/// The server's core behind its door, in a data folder of its own, with a
/// stand-in weave over loopback for the health and the stand-in for `stol`
/// where the server looks for the binary.
struct Served {
    scratch: Scratch,
    data: PathBuf,
    door: Door,
    views: Receiver<Sent>,
    /// The loopback stand-in's runtime: dropping it stops the stand-in.
    _far: tokio::runtime::Runtime,
    port: u16,
    /// The Settings views asked for so far: each ask names a screen of its
    /// own, so that its answer is not taken for an earlier one's.
    asked: usize,
}

/// The options of a server in `scratch`.
fn options(scratch: &Scratch, tape: bool) -> Options {
    let mut options = Options::with_defaults(scratch.join("data"));
    options.tape = tape;
    options.folder = Some(scratch.join("work"));
    options.token = Some(String::from("a-runs-test-token-0123456789abcdef"));
    options.design_loop = Some(thread_flow_testkit::scaffold::design_loop_place(
        &scratch.join("a-place-that-holds-the-weave"),
    ));
    options
}

impl Served {
    /// A server whose `stol` is the stand-in when `built` says so, whose
    /// loopback weave answers `sum` as its weave's SHA-256, and which keeps
    /// a tape when `tape` says so.
    fn up(test: &str, built: bool, sum: &str, tape: bool) -> Served {
        let scratch = Scratch::new(test);
        let data = scratch.join("data");
        fs::create_dir_all(&data).expect("the data folder");
        if built {
            let stol = thread_flow_server::stol::built(&data).expect("the pin reads");
            drop(stand_in_at(&stol.path));
        }
        fs::write(scratch.join("deaf.stol.json"), WRITTEN).expect("the weave's file");
        let far = tokio::runtime::Runtime::new().expect("a runtime");
        let (stood, address) = Far::stand(&far, false);
        let health = json!({
            "status": "pass",
            "releaseId": "0.1.0",
            "version": 0.1,
            "weave": { "name": "deaf", "sha256": sum },
        });
        *locked(&stood.canned) = Some(Canned::Whole(200, health.to_string().into_bytes()));
        let port = address
            .rsplit(':')
            .next()
            .and_then(|port| port.parse().ok())
            .expect("the stand-in's port");
        let door = run::open(&options(&scratch, tape), &FileSlot::default()).expect("it opens");
        let views = door.views();
        Served {
            scratch,
            data,
            door,
            views,
            _far: far,
            port,
            asked: 0,
        }
    }

    /// A server with the stand-in for `stol`, whose loopback weave is the
    /// weave the file holds.
    fn running(test: &str) -> Served {
        Served::up(test, true, &sha256(WRITTEN), false)
    }

    /// Adds the weave `deaf-one` through the settings intent, as one Thread
    /// Flow runs from the scratch folder's file at the loopback stand-in's
    /// port.
    fn add(&self) {
        self.add_as("deaf-one");
    }

    /// Adds the weave `id` as [`Served::add`] adds `deaf-one`.
    fn add_as(&self, id: &str) {
        let weave = WeaveInput {
            id: id.to_owned(),
            name: String::from("The deaf one"),
            address: String::new(),
            token_env: None,
            runs: Some(WeaveRuns {
                file: self.scratch.join("deaf.stol.json").display().to_string(),
                port: self.port,
            }),
            settings: Vec::new(),
        };
        let op = SettingsOp::AddWeave { weave };
        assert!(self.door.send(Intent::Settings { op }, None));
    }

    /// Opens the server again on the same data folder, and reads its views.
    fn reopen(&mut self) {
        self.door = run::open(&options(&self.scratch, false), &FileSlot::default()).expect("opens");
        self.views = self.door.views();
    }

    /// Keeps the weave `deaf-one`, as [`Served::add`] would add it, with
    /// `settings`, straight in the store of a server that is closed.
    fn keep_weave(&self, settings: Vec<WeaveSetting>) {
        let runs = thread_flow_service::resources::WeaveRuns {
            file: self.scratch.join("deaf.stol.json").display().to_string(),
            port: self.port,
        };
        let body = WeaveBody {
            id: String::from("deaf-one"),
            name: String::from("The deaf one"),
            address: runs.address(),
            token_env: None,
            source: Source::User,
            runs: Some(runs),
            settings,
        };
        let json = body.to_json().expect("the body as JSON");
        let resource = Resource::new(
            Kind::Weave,
            "deaf-one",
            "The deaf one",
            Source::User,
            json.into_bytes(),
            SystemTime::now(),
        )
        .expect("a resource");
        SqliteStore::open(&self.data.join(run::STORE))
            .expect("the store")
            .keep_resource(&resource)
            .expect("kept");
    }

    fn remove(&self) {
        let op = SettingsOp::RemoveWeave {
            id: String::from("deaf-one"),
        };
        assert!(self.door.send(Intent::Settings { op }, None));
    }

    /// The next view, as JSON, and the screen it was sent to, none when it
    /// went to every screen, waiting [`WAIT`] at most.
    fn next_view(&mut self) -> (Value, Option<String>) {
        let sent = self.door.runtime().block_on(async {
            tokio::time::timeout(WAIT, self.views.recv())
                .await
                .expect("a view came in time")
                .expect("the views are still going")
        });
        let view = serde_json::from_str(&sent.view).expect("a view is JSON");
        (view, sent.screen)
    }

    /// The answer to the ask from `screen`, and whether the word that
    /// something changed came before it. An answer is made before it is
    /// sent, and the runner tells of a change from a thread of its own, so
    /// that word can come ahead of an answer made before the change.
    fn answer_to(&mut self, screen: &str) -> (Value, bool) {
        let mut changed = false;
        loop {
            let (view, to) = self.next_view();
            if view["kind"] == "changed" {
                changed = true;
            } else if view["kind"] == "settings" && to.as_deref() == Some(screen) {
                return (view, changed);
            }
        }
    }

    /// Reads up to the next word that something changed.
    fn next_change(&mut self) {
        while self.next_view().0["kind"] != "changed" {}
    }

    /// The row of the weave `id` in the Settings view, asked for again after
    /// each change the server tells of, until `done` says the row is the one
    /// waited for; none when the view holds no row of that weave. The view
    /// holds the builtin `design-loop` first (`WEAVE-builtin`), so the row
    /// is found by its id and never by where it sits. Each ask is from a
    /// screen of its own, and only its answer is read: the Settings view
    /// that answers a settings operation,
    /// or an earlier ask, goes to every reader. A change told while an ask
    /// waits may be one its answer was made before, so the row is asked
    /// for again at once; it waits for the next change only when none was
    /// told since the ask.
    fn row_once(&mut self, id: &str, done: &dyn Fn(&Value) -> bool) -> Value {
        loop {
            self.asked += 1;
            let page = format!("page-{}", self.asked);
            let show = Intent::Show {
                view: ViewRef::Settings,
            };
            assert!(self.door.send(show, Some(page.clone())));
            let (view, changed) = self.answer_to(&page);
            let row = view["weaves"]
                .as_array()
                .and_then(|rows| rows.iter().find(|row| row["id"] == id))
                .cloned()
                .unwrap_or(Value::Null);
            if done(&row) {
                return row;
            }
            if !changed {
                self.next_change();
            }
        }
    }

    /// The process id of the weave's stand-in, once it runs.
    fn child(&self) -> String {
        self.child_of("deaf-one")
    }

    /// The process id of the stand-in of the weave `id`, once it runs.
    fn child_of(&self, id: &str) -> String {
        pid_of(&self.data, id)
    }

    /// The process id of what the deaf stand-in of the weave `id` started,
    /// once it runs, as its `sh` gave it.
    fn started_by(&self, id: &str) -> String {
        once_there(&threading::folder(&self.data, id).join("child"))
            .trim()
            .to_owned()
    }
}

/// The server's form of `WEAVE-stop-test`, `WEAVE-stop`: the server is
/// started with a child that does not stop when asked; no process the server
/// started, and nothing that process started, remains ten seconds after
/// the server's stop began. On the real clock, with a real process.
#[test]
fn weave_stop_test_the_server_leaves_no_child_ten_seconds_after_its_stop_began() {
    let mut served = Served::running("served-deaf");
    served.add();
    served.row_once("deaf-one", &|row| row["runs"].is_object());
    let child = served.child();
    let started_by_it = served.started_by("deaf-one");
    let began = Instant::now();

    served.door.close();

    let took = began.elapsed();
    assert_eq!((gone(&child), gone(&started_by_it)), (true, true));
    assert!(
        took >= ASK_TO_STOP && took < STOP_WITHIN,
        "it took {took:?}"
    );
}

/// `WEAVE-stop`: the stop begins when the server is told to stop, not when
/// its listener has let every open screen go: the weaves are stopped then,
/// with the door still open.
#[test]
fn weave_stop_the_weaves_are_stopped_when_the_stop_begins_with_the_door_still_open() {
    let mut served = Served::running("served-leaves");
    served.add();
    served.row_once("deaf-one", &|row| row["runs"].is_object());
    let child = served.child();

    served.door.leave();

    assert!(gone(&child));
    served.door.close();
}

/// `WEAVE-runs-start`: a weave added through Settings while the server is
/// up is started then, and its row says Thread Flow runs it, with no fault.
#[test]
fn weave_runs_start_a_weave_added_while_the_server_is_up_is_started_then() {
    let mut served = Served::running("served-added");
    served.add();

    let child = served.child();

    let row = served.row_once("deaf-one", &|row| row["runs"].is_object());
    assert_eq!(
        (alive(&child), &row["runs"]["port"], &row["fault"]),
        (true, &json!(served.port), &Value::Null)
    );
    served.door.close();
}

/// `WEAVE-runs-start`: a weave removed through Settings while the server
/// is up is stopped then.
#[test]
fn weave_runs_start_a_weave_removed_while_the_server_is_up_is_stopped_then() {
    let mut served = Served::running("served-removed");
    served.add();
    let child = served.child();
    served.remove();

    served.row_once("deaf-one", &|row| row.is_null());

    let ended = ends_within(&child, STOP_WITHIN);
    served.door.close();
    assert!(ended, "the child remains");
}

/// `WEAVE-runs-start`: at its start, the server starts each weave the
/// registry already holds as one it runs, with no intent asking for it.
#[test]
fn weave_runs_start_at_its_start_the_server_starts_each_weave_it_runs() {
    let mut served = Served::running("served-again");
    served.add();
    served.row_once("deaf-one", &|row| row["runs"].is_object());
    let first = served.child();
    served.door.close();
    fs::remove_file(threading::folder(&served.data, "deaf-one").join("pid")).expect("the old id");

    let again = run::open(&options(&served.scratch, false), &FileSlot::default()).expect("opens");

    let second = served.child();
    assert_eq!((gone(&first), alive(&second)), (true, true));
    again.close();
}

/// `PROG-env-file`, `WEAVE-start-env`: a weave Thread Flow starts no longer
/// has the names of the file `env` in its environment; it has one only as
/// its own secret setting.
#[test]
fn prog_env_file_a_weave_gets_no_name_of_the_env_file_it_does_not_take() {
    let mut served = Served::running("served-env-file");
    served.door.close();
    common::env_file(&served.data, "STAND_IN_KEY=a made-up value\n");
    served.reopen();
    served.add();
    served.child();

    let key = fs::read_to_string(threading::folder(&served.data, "deaf-one").join("key"));

    assert_eq!(key.expect("the weave's note"), "unset");
    served.door.close();
}

/// Each file under `folder` and its folders, but those `left_out` names.
fn files_under(folder: &Path, left_out: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files_under(&path, left_out));
        } else if !left_out.contains(&path) {
            found.push(path);
        }
    }
    found
}

/// `WEAVE-env`, `WEAVE-start-env`, `WEAVE-token`, `PROG-env-file`: a weave
/// whose setting takes a secret from the file `env` gets its value, and
/// the value is in no view, and in no file of the data folder but the file
/// `env`: not in the store, the threading, the note of the process, or the
/// log.
#[test]
fn weave_env_a_secret_reaches_the_weave_and_no_view_store_threading_or_log() {
    const SECRET: &str = "a-made-up-secret-4f1c";
    let mut served = Served::running("served-secret");
    served.door.close();
    let env = common::env_file(&served.data, &format!("STAND_IN_SECRET={SECRET}\n"));
    served.keep_weave(vec![
        WeaveSetting::secret("STAND_IN_KEY", "STAND_IN_SECRET"),
        WeaveSetting::typed("SERVICE_NAME", "a-model"),
    ]);
    served.reopen();
    served.child();

    let key = threading::folder(&served.data, "deaf-one").join("key");
    let row = served.row_once("deaf-one", &|row| row["runs"].is_object());
    served.door.close();

    assert_eq!(fs::read_to_string(&key).expect("the weave's note"), SECRET);
    assert!(!row.to_string().contains(SECRET), "{row}");
    let files = files_under(&served.data, &[env, key]);
    assert!(
        files.iter().any(|file| file.ends_with("threading.json")),
        "{files:?}"
    );
    for file in files {
        let bytes = fs::read(&file).unwrap_or_default();
        assert!(
            !bytes
                .windows(SECRET.len())
                .any(|at| at == SECRET.as_bytes()),
            "{}",
            file.display()
        );
    }
}

/// `WEAVE-runs-fault`: with no `stol` binary, the server still starts and
/// answers; the weave's row holds the fault, which names `cargo xtask
/// stol`.
#[test]
fn weave_runs_fault_with_no_stol_binary_the_server_runs_and_the_row_says_so() {
    let mut served = Served::up("served-no-binary", false, &sha256(WRITTEN), false);
    served.add();

    let row = served.row_once("deaf-one", &|row| row["fault"].is_string());

    let fault = row["fault"].as_str().unwrap_or_default();
    assert!(
        fault.starts_with("the weave deaf-one did not start: no stol binary is at ")
            && fault.ends_with("cargo xtask stol fetches it"),
        "{fault}"
    );
    served.door.close();
}

/// `WEAVE-runs-fault`: the test of a weave the server did not start shows
/// the fault.
#[test]
fn weave_runs_fault_the_servers_test_of_a_weave_it_did_not_start_shows_the_fault() {
    let mut served = Served::up("served-test", false, &sha256(WRITTEN), false);
    served.add();
    let fault = served.row_once("deaf-one", &|row| row["fault"].is_string())["fault"].clone();
    let op = SettingsOp::TestWeave {
        id: String::from("deaf-one"),
    };
    assert!(served.door.send(Intent::Settings { op }, None));

    let row = served.row_once("deaf-one", &|row| row["lastTest"].is_object());

    assert_eq!(
        (&row["lastTest"]["ok"], &row["lastTest"]["text"]),
        (&json!(false), &fault)
    );
    served.door.close();
}

/// `WEAVE-runs-same-weave`: in the server, a weave at the port that is not
/// the weave the file holds is a fault on the row, and the child is
/// stopped.
#[test]
fn weave_runs_same_weave_in_the_server_another_weave_at_the_port_is_a_fault() {
    let mut served = Served::up("served-other", true, &sha256(b"another"), false);
    served.add();

    let row = served.row_once("deaf-one", &|row| row["fault"].is_string());

    assert_eq!(
        (runs_from_threading(&served.data, "deaf-one"), &row["fault"]),
        (
            false,
            &json!("the weave deaf-one did not start: another weave answers at this port")
        )
    );
    served.door.close();
}

/// `WEAVE-adapter`, `WEAVE-runs-start`: a session that keeps a tape has no
/// adapter, and starts no weave: the weave is added, and no threading is
/// written for it.
#[test]
fn weave_runs_start_a_session_that_keeps_a_tape_starts_no_weave() {
    let mut served = Served::up("served-tape", true, &sha256(WRITTEN), true);
    served.add();

    let row = served.row_once("deaf-one", &|row| row["runs"].is_object());

    served.door.close();
    assert_eq!(
        (
            &row["fault"],
            threading::path(&served.data, "deaf-one").exists()
        ),
        (&Value::Null, false)
    );
}

// What an earlier run left behind, and the requests that stop the program.

/// Starts the stand-in for the weave `id` under `data` as an earlier run
/// would have, notes it as the supervisor does, and gives its process once
/// it says it is ready, with the run that started it ended: its standard
/// input has closed. The stand-in's own word of its process id is removed,
/// so the next one to say it is a later start's.
fn earlier_run(stol: &Path, data: &Path, id: &str) -> (common::StandIn, String) {
    fs::create_dir_all(threading::folder(data, id)).expect("the weave's folder");
    let threading = threading::path(data, id);
    let mut child = common::started_as_stol(stol, &threading);
    let said = pid_of(data, id);
    fs::remove_file(threading::folder(data, id).join("pid")).expect("the old id");
    leftover::write(&threading, child.id()).expect("the process is noted");
    child.input_closes();
    (child, said)
}

/// Whether the process `id`, as a script's `sh` gave it, is gone within
/// `limit`.
fn ends_within(id: &str, limit: Duration) -> bool {
    let began = Instant::now();
    while alive(id) {
        if began.elapsed() >= limit {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
    true
}

/// `WEAVE-left`: on its own thread the runner first stops what an earlier
/// run of the data folder left behind, and only then starts the weave: the
/// old process is gone when the new one says its id.
#[test]
fn weave_left_the_runner_stops_what_an_earlier_run_left_before_it_starts_a_weave() {
    let mut bench = Bench::new("runs-left");
    bench.add_running("calm-mine", 7841);
    let runner = bench.runner();
    let (mut old, old_said) = earlier_run(&bench.stand_in(), &bench.data, "calm-mine");

    let runs = start(runner).expect("the thread starts");

    let new = pid_of(&bench.data, "calm-mine");
    let ended = old.try_wait();
    assert_eq!(
        (ended.and_then(|status| status.code()), alive(&new)),
        (Some(0), true)
    );
    assert_ne!(new, old_said);
    runs.stop();
}

/// `WEAVE-left`: a process left behind that could not be stopped is told
/// to the root, in words for the log, before any look. The stand-in does
/// not stop when asked, and the system refuses to end it. On the real
/// clock: the two waits of a stop pass.
#[test]
fn weave_left_a_process_that_could_not_be_stopped_is_told_to_the_root() {
    let bench = Bench::new("runs-left-told");
    let runner = bench.runner_over(
        Supervisor::new(
            bench.stand_in(),
            Box::new(Real),
            Box::new(Sleep),
            Arc::new(|_| None),
        )
        .stopping(Box::new(Refuses)),
    );
    let (old, _said) = earlier_run(&bench.stand_in(), &bench.data, "deaf-old");

    let runs = start(runner).expect("the thread starts");
    runs.stop();

    assert_eq!(
        bench.told(),
        [vec![format!(
            "the weave deaf-old an earlier run left behind, process {}, was not stopped",
            old.id()
        )]]
    );
}

/// A port nothing listens at now.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free port")
        .port()
}

/// The built program, started on the data folder of `served` at `port`,
/// once it listens there and its weave `id` has said its process id.
fn hub(served: &Served, port: u16, id: &str) -> (std::process::Child, String) {
    // The design-loop weave's place: a fixture built here, not read from the
    // tree (`WEAVE-builtin`).
    let design_loop = thread_flow_testkit::scaffold::design_loop_place(
        &served.scratch.join("a-place-that-holds-the-weave"),
    );
    let child = stoppable(env!("CARGO_BIN_EXE_thread-flow-hub"))
        .args(["--data", &served.data.display().to_string()])
        .args([
            "--folder",
            &served.scratch.join("work").display().to_string(),
        ])
        .args(["--port", &port.to_string()])
        .env("THREAD_FLOW_TOKEN", "a-runs-test-token-0123456789abcdef")
        .env("THREAD_FLOW_DESIGN_LOOP", &design_loop)
        .env_remove("THREAD_FLOW_MODEL")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the program starts");
    let weave = pid_of(&served.data, id);
    let began = Instant::now();
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(began.elapsed() < WAIT, "the program never listened");
        thread::sleep(Duration::from_millis(5));
    }
    (child, weave)
}

/// A server's data folder that holds the weave `id` as one Thread Flow
/// runs, with no program running on it: the weave was added through the
/// settings intent, and the server that added it has stopped.
fn holding_a_weave(test: &str, id: &str) -> Served {
    let mut served = Served::running(test);
    served.add_as(id);
    served.row_once(id, &|row| row["runs"].is_object());
    served.child_of(id);
    served.door.close();
    fs::remove_file(threading::folder(&served.data, id).join("pid")).expect("the old id");
    served
}

/// `WEAVE-stop-signal`, `WEAVE-stop`: the program asked to stop as a person
/// asks it on its system (`thread_flow_testkit::program::ask_to_stop`) stops
/// the weave it runs before it ends, and ends well. The built program, a
/// real request, and a real process. Each other request a system sends is
/// heard by the same wait, whose tests are the system part's
/// (`crates/system/tests/asked_to_stop.rs`).
#[test]
fn weave_stop_signal_the_program_asked_to_stop_stops_its_weaves_and_ends_well() {
    let served = holding_a_weave("served-asked", "calm-one");
    let (mut program, weave) = hub(&served, free_port(), "calm-one");

    ask_to_stop(&program).expect("the request is sent");

    let ended = common::within("the program ends", move || program.wait());
    assert_eq!(
        (ended.expect("the program ended").code(), gone(&weave)),
        (Some(0), true)
    );
}

/// `WEAVE-left`, the server's form of `WEAVE-left-test`: a program that is
/// killed leaves running a `stol` that does not stop when its standard
/// input closes; the next start on the same data folder stops that process
/// before it starts the weave again.
#[test]
fn weave_left_a_start_after_a_kill_stops_the_stol_the_killed_program_left() {
    let served = holding_a_weave("served-killed", "deaf-one");
    let (mut program, left) = hub(&served, free_port(), "deaf-one");
    program.kill().expect("the program is killed");
    program.wait().expect("the program was killed");
    let was_left = alive(&left);
    fs::remove_file(threading::folder(&served.data, "deaf-one").join("pid")).expect("the old id");

    let again = run::open(&options(&served.scratch, false), &FileSlot::default()).expect("opens");

    let new = served.child_of("deaf-one");
    assert_eq!((was_left, gone(&left), alive(&new)), (true, true, true));
    again.close();
}
