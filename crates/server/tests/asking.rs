// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The loop that reads a waiting card's record (`src/asking.rs`;
//! `specs/11-weaves.md`, section 2.5: `WEAVE-ask-again`, `WEAVE-ask-backoff`,
//! `WEAVE-ask-trouble`, `WEAVE-ask-gone`, `WEAVE-ask-moving`, and their test
//! requirement `WEAVE-ask-test`).
//!
//! The time is a fake clock's, the running weave is the port's fake, and the
//! weave's states have made-up names (`WEAVE-no-names`). No test opens a
//! socket.

use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime};

use rstest::rstest;
use serde_json::json;
use thread_flow_ports::weave::{Fields, Health, Post, Reason, Record, Running, Weave};
use thread_flow_ports::{Clock, WeaveError};
use thread_flow_server::asking::{Asking, Schedule, read, start};
use thread_flow_service::fakes::FixedClock;
use thread_flow_service::weave_reading::Rest;
use thread_flow_service::weaves::{RecordRead, Rested, Seen, Sent, Waiting};
use thread_flow_testkit::weave::{Call, FakeWeave};

const CARD: u64 = 5;

/// A weave of made-up states: two a record moves through, and one it rests
/// in.
const WRITTEN: &[u8] = br#"{
  "weavecode": 0.1,
  "start": "larch",
  "state": {
    "larch": { "why": "It dries.", "move": [{ "completed": "elm" }] },
    "elm": { "move": [{ "completed": "rowan" }] },
    "rowan": { "why": "It is planed.", "rests": "finished" }
  }
}"#;

/// The same weave after someone changed it: it no longer has the state the
/// record is in.
const REWRITTEN: &[u8] = br#"{"weavecode":0.1,"start":"pine","state":{"pine":{}}}"#;

/// The fake clock, behind the handle the asking takes.
struct Hands(Arc<FixedClock>);

impl Clock for Hands {
    fn now(&self) -> SystemTime {
        self.0.now()
    }
}

/// The port the asking reads through: the fake, with a gate a test can shut
/// so a read of a record stays in flight, and a weave as written a test can
/// put in place of the fake's.
#[derive(Clone)]
struct Stand {
    fake: FakeWeave,
    entered: mpsc::Sender<()>,
    gate: Arc<Mutex<Option<mpsc::Receiver<()>>>>,
    written: Arc<Mutex<Option<Vec<u8>>>>,
}

impl Weave for Stand {
    fn record(&self, at: &Running, id: &str) -> Result<Record, WeaveError> {
        self.entered.send(()).expect("the test listens");
        let gate = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        gate.iter()
            .for_each(|shut| shut.recv().expect("the gate opens"));
        self.fake.record(at, id)
    }

    fn post(&self, at: &Running, post: &Post) -> Result<String, WeaveError> {
        self.fake.post(at, post)
    }

    fn weave(&self, at: &Running) -> Result<Vec<u8>, WeaveError> {
        let served = self.fake.weave(at)?;
        let other = self.written.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(other.clone().unwrap_or(served))
    }

    fn health(&self, at: &Running) -> Result<Health, WeaveError> {
        self.fake.health(at)
    }

    fn records(&self, at: &Running, state: &str) -> Result<Vec<Record>, WeaveError> {
        self.fake.records(at, state)
    }

    fn patch(&self, at: &Running, id: &str, patch: &Fields) -> Result<Record, WeaveError> {
        self.fake.patch(at, id, patch)
    }
}

/// One asking over the fake and a fake clock, with one card that waits on
/// one record since the clock's first time.
struct Bench {
    asking: Arc<Asking>,
    fake: FakeWeave,
    clock: Arc<FixedClock>,
    waits: Arc<Mutex<Vec<Waiting>>>,
    told: Arc<Mutex<Vec<RecordRead>>>,
    written: Arc<Mutex<Option<Vec<u8>>>>,
    entered: mpsc::Receiver<()>,
    open: mpsc::Sender<()>,
    record: String,
}

fn at() -> Running {
    Running::at("http://127.0.0.1:7755", None)
}

fn fields() -> Fields {
    let mut fields = Fields::new();
    fields.insert(String::from("grain"), json!("straight"));
    fields
}

/// A bench over `fake`, whose card waits on the record `record`; `shut`
/// says whether a read of a record waits at the gate.
fn bench_over(fake: FakeWeave, record: &str, shut: bool) -> Bench {
    let clock = Arc::new(FixedClock::at_the_first_build());
    let waits = Arc::new(Mutex::new(vec![Waiting {
        card: CARD,
        sent: Sent {
            weave: String::from("mill"),
            record: record.to_owned(),
        },
        at: at(),
        since: clock.now(),
    }]));
    let told = Arc::new(Mutex::new(Vec::new()));
    let (entered_tx, entered) = mpsc::channel();
    let (open, gate) = mpsc::channel();
    let written = Arc::new(Mutex::new(None));
    let stand = Stand {
        fake: fake.clone(),
        entered: entered_tx,
        gate: Arc::new(Mutex::new(shut.then_some(gate))),
        written: Arc::clone(&written),
    };
    let (asked, heard) = (Arc::clone(&waits), Arc::clone(&told));
    let asking = Asking::new(
        Box::new(move || asked.lock().unwrap_or_else(PoisonError::into_inner).clone()),
        Box::new(stand),
        Box::new(Hands(Arc::clone(&clock))),
        Box::new(move |read| {
            heard
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(read)
        }),
    );
    Bench {
        asking: Arc::new(asking),
        fake,
        clock,
        waits,
        told,
        written,
        entered,
        open,
        record: record.to_owned(),
    }
}

/// A bench whose card waits on a record the fake holds in the weave's start.
fn bench_with(shut: bool) -> Bench {
    let fake = FakeWeave::following(WRITTEN);
    let record = fake
        .post(&at(), &Post::to_start(fields(), "card-5-send-0"))
        .expect("the post");
    bench_over(fake, &record, shut)
}

fn bench() -> Bench {
    bench_with(false)
}

impl Bench {
    /// Moves the clock on one second at a time for `seconds`, making every
    /// read that comes due, and answers the seconds, counted from the first
    /// of them, at which a read was made.
    fn reads_over(&self, seconds: u64) -> Vec<u64> {
        (1..=seconds)
            .filter(|_| {
                self.clock.tick(Duration::from_secs(1));
                let due = self.asking.due();
                due.iter().for_each(|ask| self.asking.ask(ask));
                !due.is_empty()
            })
            .collect()
    }

    fn told(&self) -> Vec<Seen> {
        self.told
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|read| read.seen.clone())
            .collect()
    }

    fn gets(&self) -> usize {
        self.fake
            .calls()
            .iter()
            .filter(|call| matches!(call, Call::Record(_)))
            .count()
    }

    fn fetches(&self) -> usize {
        self.fake
            .calls()
            .iter()
            .filter(|call| matches!(call, Call::Weave))
            .count()
    }

    fn nobody_waits(&self) {
        self.waits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// Starts the one read that is due two seconds into the wait on a
    /// thread of its own, and comes back once the read is at the gate.
    fn read_in_flight(&self) -> thread::JoinHandle<()> {
        self.clock.tick(Duration::from_secs(2));
        let asking = Arc::clone(&self.asking);
        let ask = self.asking.due().remove(0);
        let reading = thread::spawn(move || asking.ask(&ask));
        self.entered
            .recv_timeout(Duration::from_secs(10))
            .expect("the read reaches the gate");
        reading
    }
}

fn moving(state: &str, why: Option<&str>) -> Seen {
    Seen::Moving {
        state: state.to_owned(),
        why: why.map(str::to_owned),
    }
}

fn reason_of(seen: &Seen) -> Option<String> {
    match seen {
        Seen::Trouble { reason, .. } => Some(reason.clone()),
        _ => None,
    }
}

/// `WEAVE-ask-test`, `WEAVE-ask-backoff`: with a fake clock, the first read
/// comes two seconds after the wait is entered, and the time to the next
/// doubles after each read that shows no change, up to sixty seconds.
#[test]
fn weave_ask_test_the_reads_of_one_waiting_card_come_at_the_backoffs_times() {
    let bench = bench();

    let times = bench.reads_over(190);

    assert_eq!(times, [2, 6, 14, 30, 62, 122, 182]);
}

/// `WEAVE-ask-test`, `WEAVE-ask-tell`: each of those reads is one get of
/// the record, and the weave as written is fetched once for the wait.
#[test]
fn weave_ask_test_each_read_is_one_get_and_the_weave_is_fetched_once() {
    let bench = bench();

    bench.reads_over(190);

    assert_eq!((bench.gets(), bench.fetches()), (7, 1));
}

/// `WEAVE-ask-backoff`: when the record's state changes, the time starts
/// again at two seconds.
#[test]
fn weave_ask_backoff_a_change_of_state_starts_the_time_again_at_two_seconds() {
    let bench = bench();
    bench.reads_over(13);
    bench.fake.move_to(&bench.record, "elm");

    let times = bench.reads_over(20);

    assert_eq!(times, [1, 3, 7, 15]);
}

/// `WEAVE-ask-backoff`: when the record's fields change, the time starts
/// again at two seconds.
#[test]
fn weave_ask_backoff_a_change_of_fields_starts_the_time_again_at_two_seconds() {
    let bench = bench();
    bench.reads_over(13);
    let mut patch = Fields::new();
    patch.insert(String::from("grain"), json!("curly"));
    bench
        .fake
        .patch(&at(), &bench.record, &patch)
        .expect("the patch");

    let times = bench.reads_over(20);

    assert_eq!(times, [1, 3, 7, 15]);
}

/// `WEAVE-ask-trouble`: a read that fails counts as no change, so the time
/// goes on doubling.
#[rstest]
fn weave_ask_trouble_a_read_that_fails_counts_as_no_change(
    #[values(
        Reason::NoToken,
        Reason::Unreachable,
        Reason::TimedOut,
        Reason::Unauthorized,
        Reason::TooLarge,
        Reason::Unreadable
    )]
    reason: Reason,
) {
    let bench = bench();
    bench.reads_over(2);
    bench.fake.trouble(reason);

    let times = bench.reads_over(60);

    assert_eq!(times, [4, 12, 28, 60]);
}

/// `WEAVE-ask-trouble`: the core is told the reason of the trouble.
#[test]
fn weave_ask_trouble_the_core_is_told_the_reason() {
    let bench = bench();
    bench.fake.trouble(Reason::Unauthorized);

    bench.reads_over(2);

    assert_eq!(
        bench.told().iter().map(reason_of).collect::<Vec<_>>(),
        [Some(String::from("Unauthorized"))]
    );
}

/// `WEAVE-ask-trouble`: a weave as written that does not read is trouble,
/// and the record is not read.
#[test]
fn weave_ask_trouble_a_weave_that_does_not_read_is_trouble_and_no_record_is_read() {
    let bench = bench_over(FakeWeave::following(b"not a weave"), "r1", false);

    bench.reads_over(2);

    assert_eq!(
        bench.told().iter().map(reason_of).collect::<Vec<_>>(),
        [Some(String::from("Unreadable"))]
    );
    assert_eq!(bench.gets(), 0);
}

/// `WEAVE-ask-trouble`, `WEAVE-ask-tell`: a record in a state the weave as
/// written does not hold is trouble, and the next read fetches the weave
/// again.
#[test]
fn weave_ask_trouble_a_weave_that_changed_under_the_card_is_fetched_again() {
    let bench = bench();
    *bench.written.lock().unwrap_or_else(PoisonError::into_inner) = Some(REWRITTEN.to_vec());

    bench.reads_over(6);

    assert_eq!(
        bench.told().iter().map(reason_of).collect::<Vec<_>>(),
        [Some(String::from("Unreadable"))]
    );
    assert_eq!(bench.fetches(), 2);
}

/// `WEAVE-ask-moving`: the core is told the state's name and its `why`
/// once, and not again while the record shows the same.
#[test]
fn weave_ask_moving_the_core_is_told_a_moving_record_once_while_it_shows_the_same() {
    let bench = bench();

    bench.reads_over(190);

    assert_eq!(bench.told(), [moving("larch", Some("It dries."))]);
}

/// `WEAVE-ask-moving`: the core is told each state the record is seen in.
#[test]
fn weave_ask_moving_the_core_is_told_each_state_the_record_is_seen_in() {
    let bench = bench();
    bench.reads_over(2);
    bench.fake.move_to(&bench.record, "elm");

    bench.reads_over(4);

    assert_eq!(
        bench.told(),
        [moving("larch", Some("It dries.")), moving("elm", None)]
    );
}

/// `WEAVE-ask-again`: a record in a resting state is told with its kind of
/// rest, its `why`, and its fields.
#[test]
fn weave_ask_again_the_core_is_told_a_record_at_rest_with_its_fields() {
    let bench = bench();
    bench.fake.move_to(&bench.record, "rowan");

    bench.reads_over(2);

    assert_eq!(
        bench.told(),
        [Seen::Resting(Rested {
            state: String::from("rowan"),
            rest: Some(Rest::Finished),
            why: Some(String::from("It is planed.")),
            fields: fields(),
        })]
    );
}

/// `WEAVE-ask-gone`, `WEAVE-ask-tell`: a record no longer held is told as gone, for the card
/// and the two ids of its wait.
#[test]
fn weave_ask_gone_the_core_is_told_a_record_no_longer_held() {
    let bench = bench();
    bench.fake.let_go(&bench.record);

    bench.reads_over(2);

    assert_eq!(
        *bench.told.lock().unwrap_or_else(PoisonError::into_inner),
        [RecordRead {
            card: CARD,
            weave: String::from("mill"),
            record: bench.record.clone(),
            seen: Seen::Gone,
        }]
    );
}

/// `WEAVE-ask-again`: with no card waiting, nothing is read.
#[test]
fn weave_ask_again_no_record_is_read_that_no_card_waits_on() {
    let bench = bench();
    bench.nobody_waits();

    bench.reads_over(190);

    assert_eq!(bench.fake.calls().split_off(1), []);
}

/// `WEAVE-ask-again`: once the card's wait ends, its record is read no
/// more.
#[test]
fn weave_ask_again_a_record_is_read_no_more_once_its_wait_ends() {
    let bench = bench();
    bench.reads_over(2);
    bench.nobody_waits();

    let times = bench.reads_over(190);

    assert_eq!(times, Vec::<u64>::new());
}

/// `WEAVE-ask-again`: a card sent again waits on another record, and that
/// one is read from two seconds after its own wait was entered.
#[test]
fn weave_ask_again_a_new_wait_of_the_same_card_starts_its_own_times() {
    let bench = bench();
    bench.reads_over(30);
    let since = bench.clock.now();
    bench
        .waits
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter_mut()
        .for_each(|wait| {
            wait.sent.record = String::from("another");
            wait.since = since;
        });

    let times = bench.reads_over(10);

    assert_eq!(times, [2, 6]);
}

/// `WEAVE-answer`, `WEAVE-ask-backoff`: a patch that carries a person's
/// answer enters the wait on the same record again, and the time starts
/// again at two seconds from then, though the schedule never saw the card
/// stop waiting.
#[test]
fn weave_answer_a_wait_entered_again_on_the_same_record_starts_at_two_seconds() {
    let bench = bench();
    bench.reads_over(30);
    let since = bench.clock.now();
    bench
        .waits
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter_mut()
        .for_each(|wait| wait.since = since);

    let times = bench.reads_over(10);

    assert_eq!(times, [2, 6]);
}

/// `WEAVE-answer`: a record that still rests as it did before the patch is
/// told to the core again, since the wait is another wait.
#[test]
fn weave_answer_a_record_at_rest_again_after_a_patch_is_told_again() {
    let bench = bench();
    bench.fake.move_to(&bench.record, "rowan");
    bench.reads_over(2);
    let since = bench.clock.now();
    bench
        .waits
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter_mut()
        .for_each(|wait| wait.since = since);

    bench.reads_over(2);

    assert_eq!(bench.told().len(), 2);
}

/// `WEAVE-ask-test`, `WEAVE-ask-again`: with a slow fake, a card whose read
/// is in flight gets no second read, however late the clock says it is.
#[test]
fn weave_ask_test_a_slow_read_in_flight_keeps_a_second_from_starting() {
    let bench = bench_with(true);
    let reading = bench.read_in_flight();
    bench.clock.tick(Duration::from_secs(600));

    let second = bench.asking.due().len();

    bench.open.send(()).expect("the gate opens");
    reading.join().expect("the read ends");
    assert_eq!((second, bench.gets()), (0, 1));
}

/// `WEAVE-ask-test`, `WEAVE-ask-again`: the next read starts only after the
/// one in flight answered.
#[test]
fn weave_ask_test_the_next_read_starts_after_the_one_in_flight_answered() {
    let bench = bench_with(true);
    let reading = bench.read_in_flight();
    bench.open.send(()).expect("the gate opens");
    reading.join().expect("the read ends");
    bench.clock.tick(Duration::from_secs(600));

    let next = bench.asking.due().len();

    assert_eq!(next, 1);
}

/// `WEAVE-ask-again`: an answer for a card the schedule does not hold tells
/// the core nothing.
#[test]
fn weave_ask_again_an_answer_for_a_card_the_schedule_does_not_hold_tells_nothing() {
    let bench = bench();
    let waits = bench
        .waits
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let late = bench.clock.now() + Duration::from_secs(2);
    let ask = Schedule::default().due(&waits, late).remove(0);
    let answer = read(&bench.fake, &ask);

    let told = Schedule::default().answered(&ask, answer, late);

    assert_eq!(told, None);
}

/// `WEAVE-ask-again`: a read in flight when its card's wait ends is still
/// the card's one read, and the card is forgotten once it answers.
#[test]
fn weave_ask_again_a_card_whose_wait_ended_in_flight_is_forgotten_once_the_read_answers() {
    let bench = bench_with(true);
    let reading = bench.read_in_flight();
    bench.nobody_waits();
    let during = bench.asking.due().len();
    bench.open.send(()).expect("the gate opens");
    reading.join().expect("the read ends");

    let after = bench.reads_over(190);

    assert_eq!((during, after), (0, Vec::new()));
}

/// `WEAVE-ask-again`: the loop's own thread makes the read that is due and
/// tells the core, and stops when told to.
#[test]
fn weave_ask_again_the_loop_makes_the_read_that_is_due_and_tells_the_core() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .build()
        .expect("a runtime");
    let fake = FakeWeave::following(WRITTEN);
    let record = fake
        .post(&at(), &Post::to_start(fields(), "card-5-send-0"))
        .expect("the post");
    let clock = Arc::new(FixedClock::at_the_first_build());
    let wait = Waiting {
        card: CARD,
        sent: Sent {
            weave: String::from("mill"),
            record,
        },
        at: at(),
        since: clock.now(),
    };
    clock.tick(Duration::from_secs(2));
    let (tell, heard) = mpsc::channel();
    let asking = Asking::new(
        Box::new(move || vec![wait.clone()]),
        Box::new(fake),
        Box::new(Hands(clock)),
        Box::new(move |read: RecordRead| tell.send(read.seen).expect("the test listens")),
    );

    let stop = start(
        Arc::new(asking),
        runtime.handle().clone(),
        Duration::from_millis(5),
    )
    .expect("the loop starts");

    let seen = heard.recv_timeout(Duration::from_secs(10));
    stop.stop();
    assert_eq!(seen, Ok(moving("larch", Some("It dries."))));
}

/// `WEAVE-ask-again`: a loop told to stop ends, and lets go of the asking it
/// held, so nothing it would read with outlives it.
#[test]
fn weave_ask_again_a_loop_told_to_stop_ends_and_lets_go_of_the_asking() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .build()
        .expect("a runtime");
    let (held, gone) = mpsc::channel::<()>();
    let asking = Asking::new(
        Box::new(move || {
            let _held = &held;
            Vec::new()
        }),
        Box::new(FakeWeave::following(WRITTEN)),
        Box::new(Hands(Arc::new(FixedClock::at_the_first_build()))),
        Box::new(|_read: RecordRead| ()),
    );
    let stop = start(
        Arc::new(asking),
        runtime.handle().clone(),
        Duration::from_millis(5),
    )
    .expect("the loop starts");

    stop.stop();

    assert_eq!(
        gone.recv_timeout(Duration::from_secs(10)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
}
