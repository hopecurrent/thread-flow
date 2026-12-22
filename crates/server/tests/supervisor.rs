// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The supervisor of the `stol` processes Thread Flow starts
//! (`crates/server/src/supervisor.rs`): `WEAVE-start`, `WEAVE-stop`,
//! `WEAVE-stop-bound`, `WEAVE-stop-test`, `WEAVE-left`, `WEAVE-left-test`, `WEAVE-token`,
//! `WEAVE-env`, and `WEAVE-start-env`,
//! `specs/11-weaves.md`.
//!
//! No test here starts the real `stol` or reaches the network. The process
//! is a small shell script that stands in for `stol`, made a program by the
//! test kit (`thread_flow_testkit::program`): it is started as `stol` is,
//! with `--stop-with-stdin --host` and the threading, and writes what it was
//! handed beside the threading. The time is a clock of the test's own, so
//! thirty seconds pass at once; only the tests that say so use the real
//! clock.

mod common;

use common::{AnswersHealth, HealthOnly, Refuses, Scratch, WAIT, runs, runs_with};
use rstest::rstest;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use thread_flow_domain::resource::Source;
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::Clock;
use thread_flow_ports::weave::{Health, Reason, Running, WeaveError};
use thread_flow_server::disk::DiskFiles;
use thread_flow_server::leftover::{self, Note};
use thread_flow_server::registry::Env;
use thread_flow_server::supervisor::{
    ANSWER_WITHIN, ASK_EVERY, ASK_TO_STOP, ASKS_MOST, AppModel, Fault, KILL_WITHIN, LOOKS_MOST,
    Pause, SAID_BYTES, STOP_WITHIN, Sleep, Start, Supervisor, Why,
};
use thread_flow_server::threading::{self, Run};
use thread_flow_server::weave_runs::wanted;
use thread_flow_service::resources::{Registry, SettingValue, WeaveBody, WeaveRuns, WeaveSetting};
use thread_flow_system::kept_names;
use thread_flow_testkit::program::{gone, program};
use thread_flow_testkit::weave::FakeWeave;

// The stand-ins for `stol`. Each is handed `--stop-with-stdin --host
// THREADING`, and `here` is the threading's folder. Each ends by itself in
// the end, so a test that fails before its process is stopped leaves none
// behind for long.

/// Says what it was handed, says it is ready, and then waits to be ended:
/// it never reads its standard input, so closing it asks nothing. It waits
/// as itself, as `stol` does: a `sh` that gave its process over to `sleep`
/// by `exec` would leave a command line that names no threading, and the
/// system would not know it again as the weave's process (`WEAVE-left`).
const WAITS: &str = r#"here=$(dirname "$3")
printf '%s\n' "$*" > "$here/args"
printf '%s\n' "${STAND_IN_TOKEN-unset}" > "$here/token"
printf 'a record\n' >> "$here/records.journal"
: > "$here/ready"
sleep 600
"#;

/// Ends by itself when asked to stop, as `stol --stop-with-stdin` does
/// once its standard input closes, and says it was asked.
const POLITE: &str = r#"here=$(dirname "$3")
: > "$here/ready"
cat > /dev/null
: > "$here/asked"
exit 0
"#;

/// Does not stop when asked, and starts a process that does not either; it
/// says that process's id, as its `sh` gave it, in `child`.
const DEAF: &str = r#"here=$(dirname "$3")
sleep 120 &
echo $! > "$here/child"
: > "$here/ready"
wait $!
"#;

/// Ends at once with a status and words on its standard error.
const ENDS: &str = r#"echo "the weave has a fault" >&2
exit 3
"#;

/// Ends at once as a release of `stol` older than `--stop-with-stdin` ends
/// when it is handed that option: words on its standard error that name
/// it, and the status 2.
const OLDER: &str = r#"echo "error: unexpected argument '--stop-with-stdin' found" >&2
exit 2
"#;

/// Ends at once after more words than a fault keeps.
const SAYS_MUCH: &str = r#"head -c 5000 /dev/zero | tr '\0' 'a' >&2
echo "the end" >&2
exit 3
"#;

/// Writes the stand-in `body` in `scratch` as a program, and gives the
/// place the system starts it by.
fn stand_in(scratch: &Scratch, body: &str) -> PathBuf {
    program(scratch.join("stand-in"), body)
}

/// The start of the weave `id` in a folder of its own in `scratch`, with
/// the token variable `token_env`.
fn start_of(scratch: &Scratch, id: &str, token_env: Option<&str>) -> Start {
    fs::create_dir_all(scratch.join(id)).expect("the weave's folder");
    Start {
        id: id.to_owned(),
        threading: scratch.join(id).join("threading.json"),
        running: Running::at("http://127.0.0.1:1", token_env),
        settings: Vec::new(),
        model: None,
    }
}

/// A clock of the test's own, which is also the wait: a wait moves the
/// clock on and takes a thousandth of a second, so that a signal the system
/// was just sent has landed a few looks later.
#[derive(Clone)]
struct Quick(Arc<Mutex<SystemTime>>);

impl Quick {
    fn new() -> Quick {
        Quick(Arc::new(Mutex::new(SystemTime::UNIX_EPOCH)))
    }

    /// How far the clock has moved.
    fn passed(&self) -> Duration {
        self.now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .expect("the clock only moves on")
    }
}

impl Clock for Quick {
    fn now(&self) -> SystemTime {
        *self.0.lock().expect("the clock")
    }
}

impl Pause for Quick {
    fn pause(&self, by: Duration) {
        *self.0.lock().expect("the clock") += by;
        thread::sleep(Duration::from_millis(1));
    }
}

/// The real clock.
struct Real;

impl Clock for Real {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

/// An environment that holds nothing.
fn no_env() -> Env {
    Arc::new(|_| None)
}

/// An environment that holds `value` under every name.
fn env_of(value: &str) -> Env {
    let value = value.to_owned();
    Arc::new(move |_| Some(value.clone()))
}

/// A supervisor of `stol` on the test's clock.
fn quick(stol: PathBuf, time: &Quick, env: Env) -> Supervisor {
    Supervisor::new(stol, Box::new(time.clone()), Box::new(time.clone()), env)
}

/// A supervisor of `stol` on the real clock.
fn real(stol: PathBuf) -> Supervisor {
    Supervisor::new(stol, Box::new(Real), Box::new(Sleep), no_env())
}

/// What a health call answers when the weave runs.
fn health() -> Health {
    Health {
        build: String::from("0.1.0"),
        weavecode: String::from("0.1"),
        name: String::from("stand-in"),
        sha256: "0".repeat(64),
    }
}

/// A running weave for a stand-in: its health waits, in real time, until
/// the stand-in says it is ready, counts the ask, and then answers what the
/// test set. It serves no other call.
struct Stub {
    ready: PathBuf,
    answer: Result<Health, Reason>,
    asked: AtomicUsize,
}

impl Stub {
    /// A stub for the stand-in started by `start`, answering `answer`.
    fn of(start: &Start, answer: Result<Health, Reason>) -> HealthOnly<Stub> {
        HealthOnly(Stub {
            ready: start.threading.with_file_name("ready"),
            answer,
            asked: AtomicUsize::new(0),
        })
    }

    fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }
}

impl AnswersHealth for Stub {
    fn health(&self, _at: &Running) -> Result<Health, WeaveError> {
        let began = Instant::now();
        while !self.ready.exists() {
            assert!(began.elapsed() < WAIT, "the stand-in never said ready");
            thread::sleep(Duration::from_millis(2));
        }
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.answer
            .clone()
            .map_err(|reason| WeaveError::new(reason, "the stub"))
    }
}

/// A fake weave that no one reaches.
fn unreachable() -> FakeWeave {
    let fake = FakeWeave::following(b"{}");
    fake.trouble(Reason::Unreachable);
    fake
}

/// What a file beside the threading of `start` holds.
fn beside(start: &Start, name: &str) -> String {
    fs::read_to_string(start.threading.with_file_name(name)).unwrap_or_default()
}

/// Whether the process the deaf stand-in of `start` started is gone, or
/// goes within a moment of being ended.
fn its_child_is_gone(start: &Start) -> bool {
    gone(&beside(start, "child"))
}

/// What the stand-in started from `start` is handed: `--stop-with-stdin`,
/// and `--host` and its threading.
fn handed(start: &Start) -> String {
    format!("--stop-with-stdin --host {}\n", start.threading.display())
}

/// A supervisor on the test's clock that has started the stand-in that
/// waits, as the weave `a` in `scratch`, with that start and its stub.
fn waiting(scratch: &Scratch) -> (Supervisor, Start, HealthOnly<Stub>) {
    let start = start_of(scratch, "a", None);
    let stub = Stub::of(&start, Ok(health()));
    let mut supervisor = quick(stand_in(scratch, WAITS), &Quick::new(), no_env());
    supervisor.start(&stub, &start).expect("the weave starts");
    (supervisor, start, stub)
}

// Start.

/// `WEAVE-start`: one process is started from the weave's threading, and
/// the weave's health is the answer.
#[test]
fn weave_start_starts_one_process_from_the_threading_and_answers_its_health() {
    let scratch = Scratch::new("supervisor-start");
    let start = start_of(&scratch, "a", None);
    let stub = Stub::of(&start, Ok(health()));
    let mut supervisor = quick(stand_in(&scratch, WAITS), &Quick::new(), no_env());
    let answer = supervisor.start(&stub, &start);
    let ids: Vec<String> = supervisor.started().into_iter().map(|one| one.0).collect();
    assert_eq!(
        (answer, ids, beside(&start, "args")),
        (Ok(health()), vec![String::from("a")], handed(&start))
    );
}

/// `WEAVE-start`, `WEAVE-token`: the token reaches the process in the
/// variable the weave names, and in no argument.
#[test]
fn weave_start_hands_the_token_only_through_the_token_variable() {
    let scratch = Scratch::new("supervisor-token");
    let start = start_of(&scratch, "a", Some("STAND_IN_TOKEN"));
    let stub = Stub::of(&start, Ok(health()));
    let mut supervisor = quick(
        stand_in(&scratch, WAITS),
        &Quick::new(),
        env_of("the-secret"),
    );
    supervisor.start(&stub, &start).expect("the weave starts");
    assert_eq!(
        (beside(&start, "token"), beside(&start, "args")),
        (String::from("the-secret\n"), handed(&start))
    );
}

/// `WEAVE-start`: a weave that names no token variable is handed none.
#[test]
fn weave_start_hands_no_token_to_a_weave_that_names_no_variable() {
    let scratch = Scratch::new("supervisor-no-token");
    let start = start_of(&scratch, "a", None);
    let stub = Stub::of(&start, Ok(health()));
    let mut supervisor = quick(
        stand_in(&scratch, WAITS),
        &Quick::new(),
        env_of("the-secret"),
    );
    supervisor.start(&stub, &start).expect("the weave starts");
    assert_eq!(beside(&start, "token"), "unset\n");
}

/// `WEAVE-start`: a weave whose token variable is not set, or is empty, is
/// a fault, and no process is started.
#[rstest]
#[case::not_set(no_env())]
#[case::empty(env_of(""))]
fn weave_start_with_no_token_in_the_variable_is_a_fault_and_starts_nothing(#[case] env: Env) {
    let scratch = Scratch::new("supervisor-token-missing");
    let start = start_of(&scratch, "a", Some("STAND_IN_TOKEN"));
    let mut supervisor = quick(stand_in(&scratch, WAITS), &Quick::new(), env);
    let answer = supervisor.start(&unreachable(), &start);
    assert_eq!(
        (answer, supervisor.started(), beside(&start, "args")),
        (
            Err(Fault {
                weave: String::from("a"),
                why: Why::NoToken(String::from("STAND_IN_TOKEN")),
            }),
            Vec::new(),
            String::new()
        )
    );
}

/// `WEAVE-start`: with no `stol` binary built, the fault says where it
/// would be.
#[test]
fn weave_start_with_no_binary_is_a_fault_that_names_its_place() {
    let scratch = Scratch::new("supervisor-not-built");
    let start = start_of(&scratch, "a", None);
    let mut supervisor = quick(scratch.join("stol"), &Quick::new(), no_env());
    let answer = supervisor.start(&unreachable(), &start);
    assert_eq!(
        answer,
        Err(Fault {
            weave: String::from("a"),
            why: Why::NotBuilt(scratch.join("stol")),
        })
    );
}

/// `WEAVE-start`: a binary the system does not start is a fault.
#[test]
fn weave_start_of_a_binary_the_system_refuses_is_a_fault() {
    let scratch = Scratch::new("supervisor-not-started");
    let start = start_of(&scratch, "a", None);
    fs::write(scratch.join("stol"), "not a program").expect("the file");
    let mut supervisor = quick(scratch.join("stol"), &Quick::new(), no_env());
    let answer = supervisor.start(&unreachable(), &start);
    assert!(matches!(
        answer,
        Err(Fault {
            why: Why::NotStarted(_),
            ..
        })
    ));
}

/// `WEAVE-start`: one process for each weave: a second start of the same
/// weave is a fault, and the first process goes on.
#[test]
fn weave_start_of_a_weave_already_started_is_a_fault() {
    let scratch = Scratch::new("supervisor-twice");
    let (mut supervisor, start, stub) = waiting(&scratch);
    let again = supervisor.start(&stub, &start);
    assert_eq!(
        (again, supervisor.started().len()),
        (
            Err(Fault {
                weave: String::from("a"),
                why: Why::AlreadyStarted,
            }),
            1
        )
    );
}

/// `WEAVE-start`: a process that ends before it answers is a fault with
/// its status and what it said. On the real clock: the process ends in a
/// moment, and the second look finds it ended.
#[test]
fn weave_start_of_a_process_that_ends_is_a_fault_with_its_status_and_its_words() {
    let scratch = Scratch::new("supervisor-ends");
    let start = start_of(&scratch, "a", None);
    let mut supervisor = real(stand_in(&scratch, ENDS));
    let answer = supervisor.start(&unreachable(), &start);
    assert_eq!(
        (answer, supervisor.started()),
        (
            Err(Fault {
                weave: String::from("a"),
                why: Why::Ended {
                    code: Some(3),
                    said: String::from("the weave has a fault"),
                },
            }),
            Vec::new()
        )
    );
}

/// `WEAVE-start`, `WEAVE-pin`: a `stol` that ends at once naming
/// `--stop-with-stdin` is a fault that says the pinned release may be older
/// than Thread Flow needs, with the tag `stol.pin` names and what it said.
/// On the real clock, as the test before.
#[test]
fn weave_start_of_a_stol_older_than_the_option_is_a_fault_that_names_the_pin() {
    let scratch = Scratch::new("supervisor-older");
    let start = start_of(&scratch, "a", None);
    let mut supervisor = real(stand_in(&scratch, OLDER));
    let tag = thread_flow_server::stol::Pin::of_the_tree()
        .expect("the tree's pin")
        .id()
        .to_owned();

    let answer = supervisor.start(&unreachable(), &start);

    assert_eq!(
        (answer, supervisor.started()),
        (
            Err(Fault {
                weave: String::from("a"),
                why: Why::Older {
                    tag,
                    said: String::from("error: unexpected argument '--stop-with-stdin' found"),
                },
            }),
            Vec::new()
        )
    );
}

/// `WEAVE-start`: a fault keeps only the end of what the process said. On
/// the real clock, as the test before.
#[test]
fn weave_start_fault_keeps_only_the_end_of_what_the_process_said() {
    let scratch = Scratch::new("supervisor-says-much");
    let start = start_of(&scratch, "a", None);
    let mut supervisor = real(stand_in(&scratch, SAYS_MUCH));
    let answer = supervisor.start(&unreachable(), &start);
    let Err(Fault {
        why: Why::Ended { said, .. },
        ..
    }) = answer
    else {
        panic!("the process ended: {answer:?}");
    };
    assert_eq!(
        (said.len(), said.ends_with("aaathe end")),
        (SAID_BYTES - 1, true)
    );
}

/// `WEAVE-start`: health is asked until thirty seconds pass; a weave that
/// has not answered by then is stopped and is a fault.
#[test]
fn weave_start_asks_health_for_thirty_seconds_then_stops_the_process_and_faults() {
    let scratch = Scratch::new("supervisor-no-answer");
    let start = start_of(&scratch, "a", None);
    let stub = Stub::of(&start, Err(Reason::Unreachable));
    let time = Quick::new();
    let mut supervisor = quick(stand_in(&scratch, DEAF), &time, no_env());
    let answer = supervisor.start(&stub, &start);
    assert_eq!(
        (answer, supervisor.started(), stub.asked()),
        (
            Err(Fault {
                weave: String::from("a"),
                why: Why::NoAnswer {
                    last: Reason::Unreachable,
                    said: String::new(),
                },
            }),
            Vec::new(),
            121
        )
    );
    assert!(time.passed() >= ANSWER_WITHIN);
}

/// `WEAVE-start`: the asks are a quarter of a second apart, so thirty
/// seconds hold 121 of them.
#[test]
fn weave_start_asks_every_quarter_of_a_second() {
    assert_eq!(
        (ANSWER_WITHIN, ASK_EVERY),
        (Duration::from_secs(30), Duration::from_millis(250))
    );
}

/// `WEAVE-start`: a weave that answers late, within the thirty seconds, is
/// started.
#[test]
fn weave_start_goes_on_asking_until_the_weave_answers() {
    let scratch = Scratch::new("supervisor-late");
    let start = start_of(&scratch, "a", None);
    let fake = unreachable();
    let time = Quick::new();
    let calm = fake.clone();
    let late = time.clone();
    let mut supervisor = Supervisor::new(
        stand_in(&scratch, WAITS),
        Box::new(time.clone()),
        Box::new(CalmsAt {
            time: late,
            at: Duration::from_secs(29),
            fake: calm,
        }),
        no_env(),
    );
    let answer = supervisor.start(&fake, &start);
    assert_eq!(
        (answer.is_ok(), time.passed(), supervisor.started().len()),
        (true, Duration::from_secs(29), 1)
    );
}

/// A wait on the test's clock that ends a fake weave's trouble once the
/// clock has moved `at`.
struct CalmsAt {
    time: Quick,
    at: Duration,
    fake: FakeWeave,
}

impl Pause for CalmsAt {
    fn pause(&self, by: Duration) {
        self.time.pause(by);
        if self.time.passed() >= self.at {
            self.fake.calm();
        }
    }
}

/// Says its whole environment, one `NAME=value` a line, says it is ready,
/// and then waits to be ended, as [`WAITS`] does.
const SAYS_ENV: &str = r#"here=$(dirname "$3")
env > "$here/env"
: > "$here/ready"
sleep 600
"#;

/// The start of the weave `a` in `scratch`, with the token variable
/// `STAND_IN_TOKEN` and `settings`.
fn start_with(scratch: &Scratch, settings: Vec<WeaveSetting>) -> Start {
    Start {
        settings,
        ..start_of(scratch, "a", Some("STAND_IN_TOKEN"))
    }
}

/// The environment the stand-in said, one `NAME=value` a line, once the
/// weave `a` in `scratch` has started with the token variable
/// `STAND_IN_TOKEN` and `settings`, every secret and the token being
/// `the-secret`.
fn said_env(scratch: &Scratch, settings: Vec<WeaveSetting>) -> String {
    said_env_of(scratch, &start_with(scratch, settings))
}

/// The environment the stand-in said once `start` has started, every
/// secret and the token being `the-secret`.
fn said_env_of(scratch: &Scratch, start: &Start) -> String {
    let stub = Stub::of(start, Ok(health()));
    let mut supervisor = quick(
        stand_in(scratch, SAYS_ENV),
        &Quick::new(),
        env_of("the-secret"),
    );
    supervisor.start(&stub, start).expect("the weave starts");
    beside(start, "env")
}

/// The start of the run `run` of `data`, started on the test's clock by a
/// stand-in that says its environment, every secret and the token being
/// `the-secret`.
fn run_with_says_env(scratch: &Scratch, data: &Path, run: &Run) -> Start {
    let start = Start::of(data, run);
    let stub = Stub::of(&start, Ok(health()));
    let mut supervisor = quick(
        stand_in(scratch, SAYS_ENV),
        &Quick::new(),
        env_of("the-secret"),
    );
    supervisor
        .run(&mut DiskFiles, &stub, data, run)
        .expect("the weave starts");
    start
}

/// Whether `said` holds the line `line`.
fn holds(said: &str, line: &str) -> bool {
    said.lines().any(|one| one == line)
}

/// `WEAVE-start-env`, `WEAVE-env`: the process gets the names this system
/// keeps, the token, and the weave's settings, typed and secret; nothing
/// else of the server's environment reaches it.
#[test]
fn weave_start_env_the_process_gets_the_kept_names_the_token_and_its_settings() {
    let scratch = Scratch::new("supervisor-env");

    let said = said_env(
        &scratch,
        vec![
            WeaveSetting::typed("SERVICE_URL", "http://127.0.0.1:8080/v1"),
            WeaveSetting::secret("SERVICE_KEY", "STAND_IN_SECRET"),
        ],
    );

    for line in [
        "SERVICE_URL=http://127.0.0.1:8080/v1",
        "SERVICE_KEY=the-secret",
        "STAND_IN_TOKEN=the-secret",
    ] {
        assert!(holds(&said, line), "{line} in {said}");
    }
    let names: Vec<&str> = said
        .lines()
        .filter_map(|line| line.split_once('=').map(|(name, _)| name))
        .collect();
    assert!(names.contains(&"PATH"), "{said}");
    // Cargo gives the test these; the weave must not see them.
    assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
    assert!(
        !names.iter().any(|name| name.starts_with("CARGO_")),
        "{said}"
    );
}

/// `WEAVE-start-env`, `WEAVE-env`: a weave's settings and its token
/// variable reach its process as the names it wrote, with no prefix, case
/// change, or other transform. The names are the six the `design-loop`
/// weave (`weave-design-loop`, `lib/settings` and `lib/ask-model`) reads:
/// five settings and its token.
#[test]
fn weave_start_env_the_design_loop_names_are_the_names_its_process_gets() {
    let scratch = Scratch::new("supervisor-env-design-loop");
    let data = scratch.join("data");
    let file = scratch.join("design-loop.stol.json");
    fs::write(&file, b"{}").expect("the weave's file");
    let body = WeaveBody {
        id: String::from("design-loop"),
        name: String::from("Design loop"),
        address: String::from("http://127.0.0.1:4251"),
        token_env: Some(String::from("STOL_TOKEN")),
        source: Source::User,
        runs: Some(WeaveRuns {
            file: file.display().to_string(),
            port: 4251,
        }),
        settings: vec![
            WeaveSetting::typed("DESIGN_LOOP_SERVICE", "plain"),
            WeaveSetting::typed("OPENROUTER_URL", "http://127.0.0.1:11434/v1"),
            WeaveSetting::typed(
                "DESIGN_LOOP_MODEL",
                "mistralai/mistral-small-3.2-24b-instruct",
            ),
            WeaveSetting::typed("DESIGN_LOOP_REASONING", "low"),
            WeaveSetting::typed("DESIGN_LOOP_DATA", "/var/lib/design-loop"),
        ],
    };
    // The registry takes the weave as written, and the start of a run keeps
    // each name and each value as they are.
    let mut store = MemoryStore::new();
    let mut registry = Registry::default();
    registry
        .add_weave(&mut store, body, SystemTime::UNIX_EPOCH)
        .expect("the weave is added");
    let mut runs = wanted(&registry, &AppModel::None);
    assert_eq!(runs.len(), 1, "{runs:?}");
    let run = runs.remove(0);
    let start = run_with_says_env(&scratch, &data, &run);

    let said = beside(&start, "env");
    for line in [
        "DESIGN_LOOP_SERVICE=plain",
        "OPENROUTER_URL=http://127.0.0.1:11434/v1",
        "DESIGN_LOOP_MODEL=mistralai/mistral-small-3.2-24b-instruct",
        "DESIGN_LOOP_REASONING=low",
        "DESIGN_LOOP_DATA=/var/lib/design-loop",
        "STOL_TOKEN=the-secret",
    ] {
        assert!(holds(&said, line), "{line} in {said}");
    }
}

/// `WEAVE-start-env`: a setting wins over a name the system keeps.
#[test]
fn weave_start_env_a_setting_wins_over_a_kept_name() {
    let scratch = Scratch::new("supervisor-env-wins");
    let kept = kept_names()
        .iter()
        .copied()
        .find(|name| *name != "PATH")
        .expect("a kept name beside the search path");

    let said = said_env(&scratch, vec![WeaveSetting::typed(kept, "a-made-up-value")]);

    let line = format!("{kept}=a-made-up-value");
    assert!(holds(&said, &line), "{line} in {said}");
}

/// `WEAVE-start-env`, `WEAVE-env`: a secret setting whose variable is not
/// set, or is empty, is a fault that names the setting and the variable,
/// and no process is started.
#[rstest]
#[case::not_set(no_env())]
#[case::empty(env_of(""))]
fn weave_start_env_a_secret_not_set_is_a_fault_and_starts_nothing(#[case] env: Env) {
    let scratch = Scratch::new("supervisor-env-no-secret");
    let start = Start {
        settings: vec![WeaveSetting::secret("SERVICE_KEY", "STAND_IN_SECRET")],
        ..start_of(&scratch, "a", None)
    };
    let mut supervisor = quick(stand_in(&scratch, SAYS_ENV), &Quick::new(), env);

    let answer = supervisor.start(&unreachable(), &start);

    let fault = Fault {
        weave: String::from("a"),
        why: Why::NoSecret {
            setting: String::from("SERVICE_KEY"),
            from: String::from("STAND_IN_SECRET"),
        },
    };
    assert_eq!(
        fault.to_string(),
        "the weave a did not start: its setting SERVICE_KEY takes the secret STAND_IN_SECRET, \
         which is not set, or is empty"
    );
    assert_eq!(
        (answer, supervisor.started(), beside(&start, "env")),
        (Err(fault), Vec::new(), String::new())
    );
}

/// The settings `MODEL_URL` and `MODEL_NAME`, which take the address and
/// the name of the model this app uses.
fn model_settings() -> Vec<WeaveSetting> {
    vec![
        WeaveSetting {
            name: String::from("MODEL_URL"),
            value: SettingValue::ModelAddress,
        },
        WeaveSetting {
            name: String::from("MODEL_NAME"),
            value: SettingValue::ModelName,
        },
    ]
}

/// `WEAVE-start-env`: with the app's model on this device, a setting that
/// takes its address gets the base URL the program calls, and one that
/// takes its name gets the model's name.
#[test]
fn weave_start_env_a_model_on_this_device_gives_its_address_and_its_name() {
    let scratch = Scratch::new("supervisor-env-model");
    let start = Start {
        model: Some(AppModel::OnDevice {
            address: String::from("http://127.0.0.1:11434/v1"),
            name: String::from("qwen3:8b"),
        }),
        ..start_with(&scratch, model_settings())
    };

    let said = said_env_of(&scratch, &start);

    for line in ["MODEL_URL=http://127.0.0.1:11434/v1", "MODEL_NAME=qwen3:8b"] {
        assert!(holds(&said, line), "{line} in {said}");
    }
}

/// `WEAVE-start-env`: a setting that takes the app's model, with the model
/// at a hosted provider or with none, is a fault that names the setting
/// and no value, and no process is started.
#[rstest]
#[case::hosted(
    AppModel::Hosted,
    "the weave a did not start: its setting MODEL_URL takes the app's model, which is hosted, not on this device"
)]
#[case::none(
    AppModel::None,
    "the weave a did not start: its setting MODEL_URL takes the app's model, and the app has none"
)]
fn weave_start_env_a_model_not_on_this_device_is_a_fault_and_starts_nothing(
    #[case] model: AppModel,
    #[case] words: &str,
) {
    let scratch = Scratch::new("supervisor-env-hosted");
    let start = Start {
        model: Some(model),
        settings: model_settings(),
        ..start_of(&scratch, "a", None)
    };
    let mut supervisor = quick(
        stand_in(&scratch, SAYS_ENV),
        &Quick::new(),
        env_of("the-secret"),
    );

    let answer = supervisor.start(&unreachable(), &start);

    let fault = answer.expect_err("a fault");
    assert_eq!(fault.to_string(), words);
    assert_eq!(
        (supervisor.started(), beside(&start, "env")),
        (Vec::new(), String::new())
    );
}

/// `WEAVE-env`, `WEAVE-token`: a secret setting's value is in the
/// process's environment and nowhere in its threading.
#[test]
fn weave_env_a_secret_is_in_no_threading() {
    let scratch = Scratch::new("supervisor-env-threading");
    let data = scratch.join("data");
    let run = Run {
        id: String::from("a"),
        weave: scratch.join("a.stol.json"),
        port: 4250,
        token_env: Some(String::from("STAND_IN_TOKEN")),
        settings: vec![WeaveSetting::secret("SERVICE_KEY", "STAND_IN_SECRET")],
        model: None,
    };
    let start = run_with_says_env(&scratch, &data, &run);

    assert!(beside(&start, "env").contains("SERVICE_KEY=the-secret"));
    let threading = beside(&start, "threading.json");
    assert!(
        !threading.is_empty() && !threading.contains("the-secret"),
        "{threading}"
    );
}

/// `WEAVE-start`: the start of a run is its threading's place and the
/// loopback address at its port, with the name of its token's variable.
#[test]
fn weave_start_of_a_run_is_its_threading_and_its_loopback_address() {
    let run = Run {
        id: String::from("design-loop"),
        weave: PathBuf::from("/weaves/design-loop.stol.json"),
        port: 4250,
        token_env: Some(String::from("DESIGN_LOOP_TOKEN")),
        settings: Vec::new(),
        model: None,
    };
    assert_eq!(
        Start::of(Path::new("/data"), &run),
        Start {
            id: String::from("design-loop"),
            threading: PathBuf::from("/data/weaves/design-loop/threading.json"),
            running: Running::at("http://127.0.0.1:4250", Some("DESIGN_LOOP_TOKEN")),
            settings: Vec::new(),
            model: None,
        }
    );
}

/// `WEAVE-threading`, `WEAVE-start`: running a weave writes its threading
/// and starts its process from it.
#[test]
fn weave_start_run_writes_the_threading_and_starts_the_process_from_it() {
    let scratch = Scratch::new("supervisor-run");
    let data = scratch.join("data");
    let run = Run {
        id: String::from("a"),
        weave: scratch.join("a.stol.json"),
        port: 4250,
        token_env: None,
        settings: Vec::new(),
        model: None,
    };
    let start = Start::of(&data, &run);
    let stub = Stub::of(&start, Ok(health()));
    let mut supervisor = quick(stand_in(&scratch, WAITS), &Quick::new(), no_env());
    let answer = supervisor.run(&mut DiskFiles, &stub, &data, &run);
    assert_eq!(
        (
            answer,
            beside(&start, "args"),
            beside(&start, "threading.json")
        ),
        (
            Ok(health()),
            handed(&start),
            threading::of(&data, &run).expect("a threading").text()
        )
    );
}

/// `WEAVE-threading`, `WEAVE-start`: a run with no threading is a fault,
/// and no process is started.
#[test]
fn weave_start_run_with_no_threading_is_a_fault_and_starts_nothing() {
    let scratch = Scratch::new("supervisor-run-refused");
    let run = Run {
        id: String::from("a"),
        weave: scratch.join("a.stol.json"),
        port: 0,
        token_env: None,
        settings: Vec::new(),
        model: None,
    };
    let mut supervisor = quick(stand_in(&scratch, WAITS), &Quick::new(), no_env());
    let answer = supervisor.run(&mut DiskFiles, &unreachable(), &scratch.join("data"), &run);
    assert_eq!(
        (answer, supervisor.started()),
        (
            Err(Fault {
                weave: String::from("a"),
                why: Why::NoThreading(String::from(
                    "no threading: a weave's port is 1 to 65535, never 0"
                )),
            }),
            Vec::new()
        )
    );
}

/// `WEAVE-start`, `WEAVE-token`: each fault says why in words, with no
/// token in them.
#[rstest]
#[case(
    Why::AlreadyStarted,
    "the weave a did not start: it is already started"
)]
#[case(
    Why::NotBuilt(PathBuf::from("/d/stol")),
    "the weave a did not start: no stol binary is at /d/stol; cargo xtask stol fetches it"
)]
#[case(
    Why::NoThreading(String::from("no threading: why")),
    "the weave a did not start: no threading: why"
)]
#[case(
    Why::NoToken(String::from("A_TOKEN")),
    "the weave a did not start: its token variable A_TOKEN is not set, or is empty"
)]
#[case(
    Why::NotStarted(String::from("refused")),
    "the weave a did not start: the system did not start stol: refused"
)]
#[case(
    Why::NotNoted(String::from("no room")),
    "the weave a did not start: its process could not be noted for a later start, and it was stopped: no room"
)]
#[case(
    Why::Ended { code: Some(3), said: String::from("a fault") },
    "the weave a did not start: stol ended with status 3: a fault"
)]
#[case(
    Why::Ended { code: None, said: String::from("words") },
    "the weave a did not start: the system ended stol: words"
)]
#[case(
    Why::NoAnswer { last: Reason::Unreachable, said: String::from("words") },
    "the weave a did not start: its health did not answer within 30 seconds (Unreachable), and it was stopped: words"
)]
#[case(
    Why::Older { tag: String::from("v0.1.0"), said: String::from("error: unexpected argument") },
    "the weave a did not start: stol ended at once: error: unexpected argument; the stol Thread Flow pins, v0.1.0, may be older than Thread Flow needs: it must take --stop-with-stdin, so stol.pin must name a release that does"
)]
#[case(
    Why::Leaving,
    "the weave a did not start: Thread Flow began to stop before it answered"
)]
fn weave_start_fault_says_why(#[case] why: Why, #[case] words: &str) {
    let fault = Fault {
        weave: String::from("a"),
        why,
    };
    assert_eq!(fault.to_string(), words);
}

// Stop.

/// `WEAVE-stop`: a process is asked first, and one that ends when asked is
/// not killed. On the real clock: the process ends in a moment.
#[test]
fn weave_stop_asks_the_process_first_and_it_ends_by_itself() {
    let scratch = Scratch::new("supervisor-polite");
    let start = start_of(&scratch, "a", None);
    let stub = Stub::of(&start, Ok(health()));
    let mut supervisor = real(stand_in(&scratch, POLITE));
    supervisor.start(&stub, &start).expect("the weave starts");
    let process = supervisor.started().first().expect("one process").1;
    let began = Instant::now();
    let notes = supervisor.stop();
    assert_eq!(
        (
            notes,
            supervisor.started(),
            start.threading.with_file_name("asked").exists(),
            runs(process)
        ),
        (Vec::new(), Vec::new(), true, false)
    );
    assert!(began.elapsed() < ASK_TO_STOP);
}

/// `WEAVE-stop-test`, `WEAVE-stop`: with two processes that do not stop when
/// asked, every process started, and what each started, is gone within
/// ten seconds of the stop's start. With real waits and real processes;
/// the stop and this test both count by the steady clock, so a device that
/// sleeps meanwhile changes nothing (`WEAVE-stop-bound`).
#[test]
fn weave_stop_test_no_process_remains_ten_seconds_after_the_stop_began() {
    let scratch = Scratch::new("supervisor-deaf");
    let (one, two) = (
        start_of(&scratch, "one", None),
        start_of(&scratch, "two", None),
    );
    let mut supervisor = real(stand_in(&scratch, DEAF));
    supervisor
        .start(&Stub::of(&one, Ok(health())), &one)
        .expect("the first weave starts");
    supervisor
        .start(&Stub::of(&two, Ok(health())), &two)
        .expect("the second weave starts");
    let ids: Vec<u32> = supervisor.started().into_iter().map(|one| one.1).collect();
    let began = Instant::now();
    supervisor.stop();
    let took = began.elapsed();
    let left: Vec<&u32> = ids.iter().filter(|id| runs(**id)).collect();
    assert_eq!(
        (
            left,
            supervisor.started(),
            its_child_is_gone(&one),
            its_child_is_gone(&two)
        ),
        (Vec::new(), Vec::new(), true, true)
    );
    assert!(
        took >= ASK_TO_STOP && took < STOP_WITHIN,
        "it took {took:?}"
    );
}

/// `WEAVE-stop`: a start that still waits for its weave's answer when the
/// server begins to stop gives up at once, and its process is stopped with
/// the others, so a stop never waits out a start.
#[test]
fn weave_stop_a_start_told_to_leave_gives_up_at_once_and_its_process_is_stopped() {
    let scratch = Scratch::new("supervisor-leaving");
    let start = start_of(&scratch, "a", None);
    let time = Quick::new();
    let leave = Arc::new(AtomicBool::new(true));
    let mut supervisor =
        quick(stand_in(&scratch, WAITS), &time, no_env()).leaving(Arc::clone(&leave));
    let fault = supervisor.start(&unreachable(), &start);
    // The start gave up at once when no time passed before the stop: the
    // stop's own looks may move the test's clock.
    let waited = time.passed();
    let ids: Vec<u32> = supervisor.started().into_iter().map(|one| one.1).collect();
    supervisor.stop();
    let left: Vec<&u32> = ids.iter().filter(|id| runs(**id)).collect();
    assert_eq!(
        (fault, ids.len(), left, waited),
        (
            Err(Fault {
                weave: String::from("a"),
                why: Why::Leaving,
            }),
            1,
            Vec::new(),
            Duration::ZERO
        )
    );
}

/// `WEAVE-stop`: one weave is stopped by itself, as when the person removes
/// it, and the others go on.
#[test]
fn weave_stop_of_one_weave_stops_that_process_and_leaves_the_others() {
    let scratch = Scratch::new("supervisor-one");
    let (one, two) = (
        start_of(&scratch, "one", None),
        start_of(&scratch, "two", None),
    );
    let mut supervisor = quick(stand_in(&scratch, WAITS), &Quick::new(), no_env());
    supervisor
        .start(&Stub::of(&one, Ok(health())), &one)
        .expect("the first weave starts");
    supervisor
        .start(&Stub::of(&two, Ok(health())), &two)
        .expect("the second weave starts");
    let first = supervisor.started().first().expect("the first process").1;
    let notes = supervisor.stop_one("one");
    let still: Vec<String> = supervisor.started().into_iter().map(|one| one.0).collect();
    assert_eq!(
        (notes, runs(first), still),
        (Vec::new(), false, vec![String::from("two")])
    );
}

/// `WEAVE-stop`: stopping a weave that is not started stops nothing.
#[test]
fn weave_stop_of_a_weave_that_is_not_started_stops_nothing() {
    let scratch = Scratch::new("supervisor-none");
    let (mut supervisor, _start, _stub) = waiting(&scratch);
    let notes = supervisor.stop_one("absent");
    assert_eq!((notes, supervisor.started().len()), (Vec::new(), 1));
}

/// `WEAVE-stop`: a stopped weave keeps its records in its data file.
#[test]
fn weave_stop_leaves_the_records_in_the_data_file() {
    let scratch = Scratch::new("supervisor-records");
    let (mut supervisor, start, _stub) = waiting(&scratch);
    supervisor.stop();
    assert_eq!(beside(&start, threading::RECORDS), "a record\n");
}

/// `WEAVE-stop`: a supervisor that is dropped stops what it started.
#[test]
fn weave_stop_happens_when_the_supervisor_is_dropped() {
    let scratch = Scratch::new("supervisor-drop");
    let (supervisor, _start, _stub) = waiting(&scratch);
    let process = supervisor.started().first().expect("one process").1;
    drop(supervisor);
    assert!(!runs(process));
}

/// `WEAVE-stop`: a stop with nothing started does nothing.
#[test]
fn weave_stop_with_nothing_started_does_nothing() {
    let time = Quick::new();
    let mut supervisor = quick(PathBuf::from("/nowhere/stol"), &time, no_env());
    assert_eq!(
        (supervisor.stop(), time.passed()),
        (Vec::new(), Duration::ZERO)
    );
}

/// `WEAVE-stop`, `WEAVE-stop-bound`: asking and killing fit in the ten
/// seconds, and each wait has a count of looks that ends it whatever a
/// clock says.
#[test]
fn weave_stop_asks_for_half_of_the_ten_seconds() {
    assert_eq!(
        (ASK_TO_STOP, KILL_WITHIN, STOP_WITHIN, LOOKS_MOST),
        (
            Duration::from_secs(5),
            Duration::from_secs(5),
            Duration::from_secs(10),
            200
        )
    );
}

/// A wall clock that leaps ten minutes each time it is read, as a device's
/// does when it sleeps.
struct Leaps(Mutex<SystemTime>);

impl Clock for Leaps {
    fn now(&self) -> SystemTime {
        let mut now = self.0.lock().expect("the clock");
        *now += Duration::from_secs(600);
        *now
    }
}

/// `WEAVE-stop-bound`: the stop counts its five seconds by the steady clock: a
/// wall clock that leaps, as it does when the device sleeps, does not cut
/// short the time a process has to end by itself. On the real wait, with a
/// real process.
#[test]
fn weave_stop_counts_by_the_steady_clock_whatever_the_wall_clock_says() {
    let scratch = Scratch::new("supervisor-leaps");
    let start = start_of(&scratch, "a", None);
    let mut supervisor = Supervisor::new(
        stand_in(&scratch, DEAF),
        Box::new(Leaps(Mutex::new(SystemTime::UNIX_EPOCH))),
        Box::new(Sleep),
        no_env(),
    );
    supervisor
        .start(&Stub::of(&start, Ok(health())), &start)
        .expect("the weave starts");
    let began = Instant::now();

    let notes = supervisor.stop();

    let took = began.elapsed();
    assert_eq!(notes, Vec::<String>::new());
    assert!(
        took >= ASK_TO_STOP && took < STOP_WITHIN,
        "it took {took:?}"
    );
}

/// `WEAVE-stop-bound`: on a clock of the test's own, where no time passes, a
/// process that does not stop when asked is still ended, with everything
/// it started: the count of looks ends the wait.
#[test]
fn weave_stop_ends_a_process_that_does_not_stop_when_asked_by_the_count_of_looks() {
    let scratch = Scratch::new("supervisor-deaf-quick");
    let start = start_of(&scratch, "a", None);
    let mut supervisor = quick(stand_in(&scratch, DEAF), &Quick::new(), no_env());
    supervisor
        .start(&Stub::of(&start, Ok(health())), &start)
        .expect("the weave starts");
    let process = supervisor.started().first().expect("one process").1;

    let notes = supervisor.stop();

    assert_eq!(
        (notes, runs(process), its_child_is_gone(&start)),
        (Vec::new(), false, true)
    );
}

/// `WEAVE-stop-bound`, `WEAVE-left`: a process the system does not stop does not
/// hold the stop for ever: the stop gives up after its bound and says each
/// step that was refused and that the process still runs. Its note stays,
/// and the next start of the data folder stops it.
#[test]
fn weave_stop_gives_up_on_a_process_the_system_does_not_stop_and_says_so() {
    let scratch = Scratch::new("supervisor-gives-up");
    let data = scratch.join("data");
    let start = Start {
        id: String::from("a"),
        threading: threading_under(&data, "a"),
        running: Running::at("http://127.0.0.1:1", None),
        settings: Vec::new(),
        model: None,
    };
    let mut supervisor =
        quick(stand_in(&scratch, DEAF), &Quick::new(), no_env()).stopping(Box::new(Refuses));
    supervisor
        .start(&Stub::of(&start, Ok(health())), &start)
        .expect("the weave starts");
    let process = supervisor.started().first().expect("one process").1;

    let notes = supervisor.stop();

    let noted = noted(&start.threading).map(|note| note.pid);
    let left = quick(scratch.join("stol"), &Quick::new(), no_env()).stop_left(&data);
    assert_eq!(
        (notes, supervisor.started(), noted),
        (
            vec![
                String::from("the weave a was not asked to stop: not permitted"),
                String::from("the weave a and what it started were not ended: not permitted"),
                format!("the weave a was not stopped: its process {process} still runs"),
            ],
            Vec::new(),
            Some(process)
        )
    );
    assert_eq!(left, Vec::<String>::new());
    // `stop_left` stops a process only while it can still name it by its
    // command line. A process the system has just ended is, for a moment,
    // neither running nor a zombie: on Linux `/proc/PID/cmdline` is empty
    // and `/proc/PID/exe` unreadable while `/proc/PID/stat` still says `R`,
    // so `leftover::own` cannot name it and `leftover::runs` still says it
    // runs. The stop has happened; wait, as the tests of a process left
    // behind do, for it to go.
    let began = Instant::now();
    while leftover::runs(process) {
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "the process {process} the next start stopped still runs"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

/// `WEAVE-start`: a start ends by its count of asks whatever a clock says:
/// on a clock that stands still, a weave that never answers is asked 240
/// times, and is then stopped and a fault.
#[test]
fn weave_start_ends_by_its_count_of_asks_on_a_clock_that_stands_still() {
    let scratch = Scratch::new("supervisor-asks-most");
    let start = start_of(&scratch, "a", None);
    let stub = Stub::of(&start, Err(Reason::Unreachable));
    let mut supervisor = Supervisor::new(
        stand_in(&scratch, DEAF),
        Box::new(Quick::new()),
        Box::new(Quick::new()),
        no_env(),
    );

    let answer = supervisor.start(&stub, &start);

    assert_eq!(
        (
            answer.map_err(|fault| fault.why),
            supervisor.started(),
            stub.asked(),
            ASKS_MOST
        ),
        (
            Err(Why::NoAnswer {
                last: Reason::Unreachable,
                said: String::new(),
            }),
            Vec::new(),
            240,
            240
        )
    );
}

/// `WEAVE-start`: the real wait waits.
#[test]
fn weave_start_real_wait_waits() {
    let began = Instant::now();
    Sleep.pause(Duration::from_millis(5));
    assert!(began.elapsed() >= Duration::from_millis(5));
}

/// Ends after a moment with a status and words on its standard error, so
/// the supervisor looks at least once while it still runs.
const ENDS_SOON: &str = r#"sleep 0.2
echo "the weave has a fault" >&2
exit 3
"#;

/// A wait of five milliseconds of real time, whatever is asked for, that
/// keeps when the last wait ended.
struct Marks(Arc<Mutex<Instant>>);

impl Pause for Marks {
    fn pause(&self, _by: Duration) {
        thread::sleep(Duration::from_millis(5));
        *self.0.lock().expect("the mark") = Instant::now();
    }
}

/// `WEAVE-start`: what a process that ended said is read to the pipe's end
/// and told then: the fault comes well inside the one second it waits at
/// most for words that have not ended, counted from the last wait before
/// the look that found the process ended.
#[test]
fn weave_start_fault_tells_what_an_ended_process_said_inside_the_second_it_may_wait() {
    let scratch = Scratch::new("supervisor-ends-soon");
    let start = start_of(&scratch, "a", None);
    let last_wait = Arc::new(Mutex::new(Instant::now()));
    let mut supervisor = Supervisor::new(
        stand_in(&scratch, ENDS_SOON),
        Box::new(Real),
        Box::new(Marks(Arc::clone(&last_wait))),
        no_env(),
    );

    let answer = supervisor.start(&unreachable(), &start);

    let since = last_wait.lock().expect("the mark").elapsed();
    assert_eq!(
        (answer.is_err(), since < Duration::from_secs(1)),
        (true, true),
        "the fault came {since:?} after the last wait"
    );
}

// What an earlier run left behind.

/// Waits, and says nothing.
const ONLY_WAITS: &str = "sleep 120\n";

/// The threading of the weave `id` under the data folder `data`, in its
/// folder, which is made.
fn threading_under(data: &Path, id: &str) -> PathBuf {
    fs::create_dir_all(threading::folder(data, id)).expect("the weave's folder");
    threading::path(data, id)
}

/// Starts the stand-in at `stol` as an earlier run started `stol`, and
/// waits until it says it is ready.
fn earlier_run(stol: &Path, threading: &Path) -> common::StandIn {
    let child = common::started_as_stol(stol, threading);
    common::within("the stand-in says ready", {
        let ready = threading.with_file_name("ready");
        move || {
            while !ready.exists() {
                thread::sleep(Duration::from_millis(2));
            }
        }
    });
    child
}

/// A process an earlier run left behind as the weave `a` under `data`,
/// noted as the supervisor notes one: the stand-in `body`, its process, and
/// its threading. The run that started it has ended, so its standard input
/// has closed: it was asked to stop then.
fn left_behind(scratch: &Scratch, data: &Path, body: &str) -> (common::StandIn, PathBuf) {
    let threading = threading_under(data, "a");
    let mut child = earlier_run(&stand_in(scratch, body), &threading);
    leftover::write(&threading, child.id()).expect("the process is noted");
    child.input_closes();
    (child, threading)
}

/// The note beside `threading`, when one is there and reads.
fn noted(threading: &Path) -> Option<Note> {
    fs::read(leftover::path(threading))
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
}

/// `WEAVE-left`: a started process is noted beside its threading, as
/// `process.json`: its id, and when the system says it started.
#[test]
fn weave_left_a_started_process_is_noted_beside_its_threading() {
    let scratch = Scratch::new("left-noted");
    let (supervisor, start, _stub) = waiting(&scratch);

    let note = noted(&start.threading);

    let pid = supervisor.started().first().expect("one process").1;
    assert_eq!(
        (leftover::path(&start.threading), note),
        (
            start.threading.with_file_name("process.json"),
            Some(Note {
                pid,
                started: leftover::started(pid).expect("the process runs"),
            })
        )
    );
}

/// `seconds` since the Unix epoch as `ps -o lstart` wrote a start in UTC,
/// as a note of an earlier build holds it: 1797543213 is
/// `Thu Dec 17 21:33:33 2026`. The day of the week is not read, and is
/// written as Thursday.
fn as_ps_wrote_it(seconds: u64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let at =
        humantime::format_rfc3339_seconds(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
            .to_string();
    let month: usize = at[5..7].parse().expect("a month");
    format!(
        "Thu {} {} {} {}",
        MONTHS[month - 1],
        &at[8..10],
        &at[11..19],
        &at[0..4]
    )
}

/// `WEAVE-left`: a note an earlier build wrote, with the start in the form
/// `ps -o lstart` gave it, still names its process.
#[test]
fn weave_left_a_note_with_its_start_as_ps_wrote_it_still_names_its_process() {
    let scratch = Scratch::new("left-ps-form");
    let (supervisor, start, _stub) = waiting(&scratch);
    let pid = supervisor.started().first().expect("one process").1;
    let seconds: u64 = leftover::started(pid)
        .expect("the process runs")
        .parse()
        .expect("whole seconds");
    let note = Note {
        pid,
        started: as_ps_wrote_it(seconds),
    };

    let owned = leftover::own(&note, &start.threading).map(|process| process.id());

    assert_eq!(owned, Some(pid));
}

/// `WEAVE-left`: the note goes when the process is stopped: nothing is left
/// for a later start to find.
#[test]
fn weave_left_the_note_goes_when_the_process_is_stopped() {
    let scratch = Scratch::new("left-stopped");
    let (mut supervisor, start, _stub) = waiting(&scratch);

    supervisor.stop();

    assert_eq!(noted(&start.threading), None);
}

/// `WEAVE-left`: the note goes when the process ends by itself before it
/// answers. On the real clock: the process ends in a moment.
#[test]
fn weave_left_the_note_goes_when_the_process_ends_by_itself() {
    let scratch = Scratch::new("left-ended");
    let start = start_of(&scratch, "a", None);
    let mut supervisor = real(stand_in(&scratch, ENDS));

    let answer = supervisor.start(&unreachable(), &start);

    let why = answer.expect_err("the weave did not start").why;
    assert!(matches!(why, Why::Ended { .. }), "{why:?}");
    assert_eq!(noted(&start.threading), None);
}

/// `WEAVE-left`, `WEAVE-start`: a process that ended before it could be
/// noted has nothing to note: the fault is its end, with its status, and
/// not that it was not noted. On the real clock, with a program that ends
/// at once.
#[test]
fn weave_left_a_process_that_ended_before_it_was_noted_is_a_fault_of_its_end() {
    let scratch = Scratch::new("left-ended-at-once");
    let start = start_of(&scratch, "a", None);
    let mut supervisor = real(stand_in(&scratch, "exit 0\n"));

    let answer = supervisor.start(&unreachable(), &start);

    assert_eq!(
        (answer, noted(&start.threading)),
        (
            Err(Fault {
                weave: String::from("a"),
                why: Why::Ended {
                    code: Some(0),
                    said: String::new(),
                },
            }),
            None
        )
    );
}

/// `WEAVE-left`: a process that cannot be noted is stopped, and the weave
/// did not start: no process runs that a later start could not find.
#[test]
fn weave_left_a_process_that_cannot_be_noted_is_stopped_and_is_a_fault() {
    let scratch = Scratch::new("left-not-noted");
    let start = Start {
        id: String::from("a"),
        threading: scratch.join("no-such-folder").join("threading.json"),
        running: Running::at("http://127.0.0.1:1", None),
        settings: Vec::new(),
        model: None,
    };
    let mut supervisor = quick(stand_in(&scratch, ONLY_WAITS), &Quick::new(), no_env());

    let answer = supervisor.start(&unreachable(), &start);

    assert!(matches!(
        answer.map_err(|fault| fault.why),
        Err(Why::NotNoted(_))
    ));
    assert_eq!(
        (runs_with(start.threading.as_os_str()), supervisor.started()),
        (false, Vec::new())
    );
}

/// `WEAVE-left`, `WEAVE-left-test`: a process an earlier run of this data
/// folder left behind, which ends when asked, as its standard input closed
/// with that run, is gone before any weave is started, and its note is
/// removed.
#[test]
fn weave_left_a_process_left_behind_is_asked_to_stop_and_its_note_removed() {
    let scratch = Scratch::new("left-polite");
    let data = scratch.join("data");
    let (mut child, threading) = left_behind(&scratch, &data, POLITE);
    let supervisor = quick(scratch.join("stol"), &Quick::new(), no_env());

    let refused = supervisor.stop_left(&data);

    let status = child.ends().expect("the stand-in ended");
    assert_eq!(
        (
            refused,
            status.code(),
            threading.with_file_name("asked").exists(),
            noted(&threading)
        ),
        (Vec::new(), Some(0), true, None)
    );
}

/// `WEAVE-left`, `WEAVE-left-test`: a process left behind that does not
/// stop when asked is ended, with everything it started.
#[test]
fn weave_left_a_process_left_behind_that_does_not_stop_is_ended_with_all_it_started() {
    let scratch = Scratch::new("left-deaf");
    let data = scratch.join("data");
    let (mut child, threading) = left_behind(&scratch, &data, DEAF);
    let supervisor = quick(scratch.join("stol"), &Quick::new(), no_env());

    let refused = supervisor.stop_left(&data);

    let ended = child.ends().is_some();
    let started_by_it = fs::read_to_string(threading.with_file_name("child")).unwrap_or_default();
    assert_eq!(
        (refused, ended, gone(&started_by_it), noted(&threading)),
        (Vec::new(), true, true, None)
    );
}

/// `WEAVE-left`, `WEAVE-left-test`: an id that now belongs to another
/// process is left alone, and the stale note is removed: a process that
/// started at another time than the note says, and a process whose command
/// line is not `--host` and this weave's threading.
#[rstest]
#[case::another_start_time("a", Some("0"))]
#[case::another_command_line("b", None)]
fn weave_left_an_id_that_now_belongs_to_another_process_is_left_alone(
    #[case] started_for: &str,
    #[case] noted_start: Option<&str>,
) {
    let scratch = Scratch::new(&format!("left-other-{started_for}"));
    let data = scratch.join("data");
    let threading = threading_under(&data, "a");
    let child = earlier_run(
        &stand_in(&scratch, DEAF),
        &threading_under(&data, started_for),
    );
    let note = Note {
        pid: child.id(),
        started: noted_start
            .map(str::to_owned)
            .or_else(|| leftover::started(child.id()))
            .expect("the process runs"),
    };
    fs::write(
        leftover::path(&threading),
        serde_json::to_vec(&note).expect("the note"),
    )
    .expect("the note is written");
    let supervisor = quick(scratch.join("stol"), &Quick::new(), no_env());

    let refused = supervisor.stop_left(&data);

    // A killed child the test has not asked about still holds its id: only
    // asking tells whether it still runs.
    let still = runs(child.id());
    assert_eq!(
        (refused, still, noted(&threading)),
        (Vec::new(), true, None)
    );
}

/// `WEAVE-left`: a note whose process is gone stops nothing and is removed.
#[test]
fn weave_left_a_note_whose_process_is_gone_is_removed() {
    let scratch = Scratch::new("left-gone");
    let data = scratch.join("data");
    let (child, threading) = left_behind(&scratch, &data, DEAF);
    child.end();
    let supervisor = quick(scratch.join("stol"), &Quick::new(), no_env());

    let refused = supervisor.stop_left(&data);

    assert_eq!((refused, noted(&threading)), (Vec::new(), None));
}

/// `WEAVE-left`: a note that cannot be read stops nothing and is removed.
#[test]
fn weave_left_a_note_that_cannot_be_read_is_removed() {
    let scratch = Scratch::new("left-unread");
    let data = scratch.join("data");
    let threading = threading_under(&data, "a");
    fs::write(leftover::path(&threading), "not a note").expect("the note is written");
    let supervisor = quick(scratch.join("stol"), &Quick::new(), no_env());

    let refused = supervisor.stop_left(&data);

    assert_eq!(
        (refused, leftover::path(&threading).exists()),
        (Vec::new(), false)
    );
}

/// `WEAVE-left`: a data folder with no weave's folder holds nothing left
/// behind.
#[test]
fn weave_left_a_data_folder_with_no_weaves_holds_nothing_left_behind() {
    let scratch = Scratch::new("left-none");
    let supervisor = quick(scratch.join("stol"), &Quick::new(), no_env());

    let refused = supervisor.stop_left(&scratch.join("data"));

    assert_eq!(
        (refused, leftover::notes(&scratch.join("data"))),
        (Vec::new(), Vec::new())
    );
}

/// `WEAVE-left`: a process left behind that the system does not stop is
/// said so, by its weave and its process id, and its note stays for the
/// next start.
#[test]
fn weave_left_a_process_that_is_not_stopped_is_said_so_and_its_note_stays() {
    let scratch = Scratch::new("left-refused");
    let data = scratch.join("data");
    let (child, threading) = left_behind(&scratch, &data, DEAF);
    let supervisor =
        quick(scratch.join("stol"), &Quick::new(), no_env()).stopping(Box::new(Refuses));

    let refused = supervisor.stop_left(&data);

    assert_eq!(
        (refused, noted(&threading).map(|note| note.pid)),
        (
            vec![format!(
                "the weave a an earlier run left behind, process {}, was not stopped",
                child.id()
            )],
            Some(child.id())
        )
    );
}

/// `WEAVE-left`: the notes of a data folder come in the order of the
/// weaves' ids, each with what it holds.
#[test]
fn weave_left_the_notes_come_in_the_order_of_the_ids() {
    let scratch = Scratch::new("left-order");
    let data = scratch.join("data");
    let note = Note {
        pid: 7,
        started: String::from("then"),
    };
    let text = serde_json::to_vec(&note).expect("the note");
    fs::write(leftover::path(&threading_under(&data, "b")), &text).expect("b's note");
    fs::write(leftover::path(&threading_under(&data, "a")), &text).expect("a's note");
    threading_under(&data, "none");

    let notes = leftover::notes(&data);

    assert_eq!(
        notes,
        [
            (String::from("a"), Some(note.clone())),
            (String::from("b"), Some(note))
        ]
    );
}

/// `WEAVE-left`: a process that is no longer there is not noted: the
/// system has no start time to say, and no note is written.
#[test]
fn weave_left_a_process_that_is_gone_is_not_noted() {
    let scratch = Scratch::new("left-write-gone");
    let threading = threading_under(&scratch.join("data"), "a");
    let mut ended = std::process::Command::new(stand_in(&scratch, "exit 0\n"))
        .spawn()
        .expect("the program starts");
    ended.wait().expect("the program ended");

    let written = leftover::write(&threading, ended.id());

    assert_eq!(
        (
            written.map_err(|err| err.to_string()),
            leftover::path(&threading).exists()
        ),
        (
            Err(String::from(
                "the system did not say when the process started"
            )),
            false
        )
    );
}
