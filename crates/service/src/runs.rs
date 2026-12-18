// SPDX-License-Identifier: LicenseRef-Proprietary
//! The runs the core has started on the model host, and what each may still
//! do. A run is one character at work on one card. The host is not trusted: a
//! step on the device happens only against a grant the permissions check
//! gave this run, so a host that skips the question gets nothing.

use crate::auditor::Pin;
use crate::permissions::Permissions;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use thread_flow_ports::folder::Place;
use thread_flow_protocol::{ActionKind, Proposal, RunState};

/// The most characters at work at once (the spec's `runtime-bounded-resources`).
pub const CHARACTERS_MOST: usize = 8;

/// The most actions one run may have waiting for the person. A run
/// that asks for more is refused the extra one.
pub const PROPOSALS_MOST: usize = 16;

/// The most model requests one run may make. A run that asks for more is
/// stopped: a model that loops needs no attacker.
pub const REQUESTS_MOST: u32 = 100;

/// The longest a run may last, by the core's own clock, the person's
/// thinking time on a proposal included.
pub const RUN_TIME_MOST: Duration = Duration::from_secs(30 * 60);

/// The id of the run on a card. A card has one session, so one run at a time.
#[must_use]
pub fn run_id(card: u64) -> String {
    format!("card-{card}")
}

/// The branch a card's work is pushed to: one branch per card, named from its
/// number and nothing a model writes (`RUN-branch`). A retry of a run finds
/// the same branch, so it makes no second one.
#[must_use]
pub fn branch(card: u64) -> String {
    format!("card-{card}")
}

/// The card whose branch `branch` is, when it is one [`branch`] writes.
#[must_use]
pub fn card_of_branch(branch: &str) -> Option<u64> {
    branch
        .strip_prefix("card-")?
        .parse()
        .ok()
        .filter(|card| self::branch(*card) == branch)
}

/// The branch a card's work is pushed to, under the name a caller may ask.
#[must_use]
pub fn branch_name(card: u64) -> String {
    branch(card)
}

/// The branch a card's work is pushed to, under the name a caller may ask.
#[must_use]
pub fn branch_for(card: u64) -> String {
    branch(card)
}

/// The branch a card's work is pushed to, under another name a caller may ask.
#[must_use]
pub fn branch_of(card: u64) -> String {
    branch(card)
}

/// The branch a card's work is pushed to, under another name a caller may ask.
#[must_use]
pub fn branch_of_card(card: u64) -> String {
    branch(card)
}

/// The commit message a run ends with: the card's number, its brief, and a
/// trailer that names the card and the run. It never carries the model's text
/// (`RUN-branch`).
#[must_use]
pub fn commit_message(card: u64, brief: &str, run: &str) -> String {
    let brief = brief.trim();
    let brief = if brief.is_empty() {
        String::from("(no brief)")
    } else {
        brief.to_owned()
    };
    format!("card {card}: {brief}\n\nThread-Flow-Card: {card}\nThread-Flow-Run: {run}")
}

/// The commit message a run ends with, under another name a caller may ask.
#[must_use]
pub fn commit_message_for(card: u64, brief: &str, run: &str) -> String {
    commit_message(card, brief, run)
}

/// The commit message a run ends with, under another name a caller may ask.
#[must_use]
pub fn commit_message_of(card: u64, brief: &str, run: &str) -> String {
    commit_message(card, brief, run)
}

/// The place a run works in, and the folder it belongs to: the branch the
/// run pushes, the gate its wait names, and the revision it opened at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct At {
    /// The folder resource the place belongs to.
    pub folder: String,
    /// The real place, and the commit it stands on.
    pub place: Place,
    /// The gate's words, joined and cut to what a wait's name holds.
    pub gate: String,
    /// The gate's words, as the runner starts them.
    pub gate_words: Vec<String>,
    /// The revision the place was opened at.
    pub rev: String,
}

impl At {
    /// The place's root, when its location is a path on this device.
    #[must_use]
    pub fn root(&self) -> Option<PathBuf> {
        self.place.root.path().map(Path::to_path_buf)
    }
}

/// The card a character's run id names, when it is one of the core's. An
/// explanation's run id names no character's run.
#[must_use]
pub fn card_of(run: &str) -> Option<u64> {
    match parse_run(run)? {
        RunName::Card(card) => Some(card),
        RunName::Explain(_) | RunName::Draft(_) => None,
    }
}

/// The question id a card's gate answers. It is not a model run's id, so a
/// gate's end is never mistaken for a script a character started.
#[must_use]
pub fn gate_question(card: u64) -> u64 {
    u64::MAX.saturating_sub(card)
}

/// The id of the run that explains a card. It has no tools, runs beside the
/// card's character, and never mixes with it.
#[must_use]
pub fn explain_id(card: u64) -> String {
    format!("explain-{card}")
}

/// The card an explanation's run id names, when it is one of the core's.
#[must_use]
pub fn explain_of(run: &str) -> Option<u64> {
    match parse_run(run)? {
        RunName::Explain(card) => Some(card),
        RunName::Card(_) | RunName::Draft(_) => None,
    }
}

/// The id of the card maker's run on a draft card. It runs on the card's
/// session, so the conversation is the card's, and it never mixes with the
/// card's character.
#[must_use]
pub fn draft_id(card: u64) -> String {
    format!("draft-{card}")
}

/// The card a card maker's run id names, when it is one of the core's.
#[must_use]
pub fn draft_of(run: &str) -> Option<u64> {
    match parse_run(run)? {
        RunName::Draft(card) => Some(card),
        RunName::Card(_) | RunName::Explain(_) => None,
    }
}

/// What a run id names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunName {
    /// A character's run on a card, `card-N`.
    Card(u64),
    /// An explanation of a card, `explain-N`.
    Explain(u64),
    /// The card maker's run on a draft card, `draft-N`.
    Draft(u64),
}

impl RunName {
    /// The card the run works on.
    #[must_use]
    pub fn card(self) -> u64 {
        match self {
            RunName::Card(card) | RunName::Explain(card) | RunName::Draft(card) => card,
        }
    }
}

/// What a run id names, when it is the form [`run_id`], [`explain_id`] or
/// [`draft_id`] writes: `card-01` is no run of the core's, though it reads as
/// a number.
#[must_use]
pub fn parse_run(run: &str) -> Option<RunName> {
    let (number, make): (&str, fn(u64) -> RunName) = if let Some(n) = run.strip_prefix("card-") {
        (n, RunName::Card)
    } else if let Some(n) = run.strip_prefix("draft-") {
        (n, RunName::Draft)
    } else {
        (run.strip_prefix("explain-")?, RunName::Explain)
    };
    number
        .parse::<u64>()
        .ok()
        .filter(|card| card.to_string() == number)
        .map(make)
}

/// A class of step on the device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Looking at a file or reading it, at the weaves Thread Flow knows
    /// (`WEAVE-list-tool`), or at Thread Flow's own words (`RUN-look-up`).
    Read,
    /// Writing a file.
    Write,
    /// Sending an email reply in the card's thread.
    Email,
    /// Adding a weave, only ever on the person's yes (`WEAVE-propose-yes`).
    AddWeave,
}

/// How long a grant lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lasting {
    /// For the whole run: the permissions allow this kind alone.
    TheRun,
    /// For one step: the person allowed one proposed action.
    OneStep,
}

/// The steps a tool takes on the device; none for a tool the core does not
/// know.
#[must_use]
pub fn steps_of(tool: &str) -> &'static [Step] {
    match tool {
        "read" | "ls" | "find" | "grep" | "weaves" | "look-up" => &[Step::Read],
        "edit" | "write" | "run" => &[Step::Read, Step::Write],
        "email" => &[Step::Email],
        "add-weave" => &[Step::AddWeave],
        _ => &[],
    }
}

/// An action waiting for the person's yes or no.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    /// The host's question id, which the reply names.
    pub id: u64,
    /// The tool.
    pub tool: String,
    /// The kind of action.
    pub action: ActionKind,
    /// What it would do.
    pub summary: String,
    /// What the person's yes is bound to: the file's real place, or the
    /// name and the message. A yes allows this and nothing else.
    pub bound: String,
}

impl Pending {
    /// The proposal as a card's view shows it.
    #[must_use]
    pub fn proposal(&self) -> Proposal {
        Proposal {
            ask: self.id.to_string(),
            action: self.action,
            tool: self.tool.clone(),
            summary: self.summary.clone(),
        }
    }
}

/// One character at work on one card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    /// The card.
    pub card: u64,
    /// The actions waiting for the person.
    pub pending: Vec<Pending>,
    /// The permissions in force for this run's character.
    pub permissions: Permissions,
    /// The folder and revision an auditor's run pinned at its start.
    pub pin: Option<Pin>,
    /// The card's place, when its folder can host one (`RUN-forge-flow`).
    pub at: Option<At>,
    /// The cards this run has proposed so far.
    pub proposed: usize,
    /// What each weave the person declined in this run was bound to, so the
    /// character does not propose it again (`WEAVE-propose-held`).
    pub declined: Vec<String>,
    standing: Vec<Step>,
    once: Vec<(Step, String)>,
    started: Option<SystemTime>,
    requests: u32,
}

impl Run {
    /// A run with no grant and nothing waiting.
    #[must_use]
    pub fn new(card: u64) -> Run {
        Run {
            card,
            pending: Vec::new(),
            permissions: Permissions::none(),
            pin: None,
            at: None,
            proposed: 0,
            declined: Vec::new(),
            standing: Vec::new(),
            once: Vec::new(),
            started: None,
            requests: 0,
        }
    }

    /// A run on `card` that started at `now`, so its time is bounded.
    #[must_use]
    pub fn started_at(card: u64, now: SystemTime) -> Run {
        Run {
            started: Some(now),
            ..Run::new(card)
        }
    }

    /// Counts one model request against the run's bounds. Gives the reason
    /// when the run has now made more than [`REQUESTS_MOST`], or has lasted
    /// longer than [`RUN_TIME_MOST`] since [`Runs::start_at`]; the run must
    /// then stop.
    pub fn count_request(&mut self, now: SystemTime) -> Option<&'static str> {
        self.requests = self.requests.saturating_add(1);
        if self.requests > REQUESTS_MOST {
            return Some("the run made more model requests than a run may");
        }
        if self
            .lasted(now)
            .is_some_and(|lasted| lasted > RUN_TIME_MOST)
        {
            return Some("the run lasted longer than a run may");
        }
        None
    }

    /// How long the run has lasted at `now`; none for a run started with no
    /// time. A clock that went back counts as no time at all.
    fn lasted(&self, now: SystemTime) -> Option<Duration> {
        self.started
            .map(|started| now.duration_since(started).unwrap_or(Duration::ZERO))
    }

    /// The time the run has left before [`RUN_TIME_MOST`]: zero once it is
    /// up, none for a run started with no time.
    #[must_use]
    pub fn time_left(&self, now: SystemTime) -> Option<Duration> {
        self.lasted(now)
            .map(|lasted| RUN_TIME_MOST.saturating_sub(lasted))
    }

    /// Grants the steps of one allowed tool call. Reading is granted for the
    /// run either way; a step that changes something outside the run is
    /// granted for the run or for one step, as `lasting` says.
    pub fn grant(&mut self, tool: &str, lasting: Lasting) {
        for &step in steps_of(tool) {
            if step == Step::Read || lasting == Lasting::TheRun {
                if !self.standing.contains(&step) {
                    self.standing.push(step);
                }
            } else {
                self.once.push((step, String::new()));
            }
        }
    }

    /// Grants the steps of one tool call the person allowed, bound to what
    /// the person saw: reading for the run, and one step that changes
    /// something outside the run, usable only for `bound`.
    pub fn grant_once(&mut self, tool: &str, bound: &str) {
        for &step in steps_of(tool) {
            if step == Step::Read {
                if !self.standing.contains(&step) {
                    self.standing.push(step);
                }
            } else {
                self.once.push((step, bound.to_owned()));
            }
        }
    }

    /// Uses a grant for one step. False when the run holds none, and then
    /// the step must not happen.
    #[must_use]
    pub fn take(&mut self, step: Step) -> bool {
        self.take_for(step, "")
    }

    /// Uses a grant for one step on `what`: the file's real place, or the
    /// name and the message. A grant for the run covers any; a grant for one
    /// step covers what it was bound to, or anything when it was bound to
    /// nothing. False when the run holds none that fits.
    #[must_use]
    pub fn take_for(&mut self, step: Step, what: &str) -> bool {
        if self.standing.contains(&step) {
            return true;
        }
        let fits = |(granted, bound): &(Step, String)| {
            *granted == step && (bound.is_empty() || bound == what)
        };
        match self.once.iter().position(fits) {
            Some(at) => {
                self.once.remove(at);
                true
            }
            None => false,
        }
    }

    /// What the character is doing, as the screens say it.
    #[must_use]
    pub fn state(&self) -> RunState {
        if self.pending.is_empty() {
            RunState::Working
        } else {
            RunState::Asks
        }
    }
}

/// Whether the model host is up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostState {
    /// Not up: not started yet, or it took no message.
    Down,
    /// Up: it said it is ready.
    Up,
}

/// Every run the core has started and not seen settle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Runs {
    live: Vec<Run>,
    /// Whether the host is up.
    pub host: HostState,
}

impl Default for Runs {
    fn default() -> Runs {
        Runs::new()
    }
}

impl Runs {
    /// No run, and the host down.
    #[must_use]
    pub fn new() -> Runs {
        Runs {
            live: Vec::new(),
            host: HostState::Down,
        }
    }

    /// The run on a card.
    #[must_use]
    pub fn on(&self, card: u64) -> Option<&Run> {
        self.live.iter().find(|run| run.card == card)
    }

    /// The run on a card, to change it.
    pub fn on_mut(&mut self, card: u64) -> Option<&mut Run> {
        self.live.iter_mut().find(|run| run.card == card)
    }

    /// How many runs are at work.
    #[must_use]
    pub fn at_work(&self) -> usize {
        self.live.len()
    }

    /// Whether another run may start.
    #[must_use]
    pub fn has_room(&self) -> bool {
        self.live.len() < CHARACTERS_MOST
    }

    /// Records a run as started. False, and nothing changes, when the card
    /// has one already or [`CHARACTERS_MOST`] are at work.
    #[must_use]
    pub fn start(&mut self, card: u64) -> bool {
        if self.on(card).is_some() || !self.has_room() {
            return false;
        }
        self.live.push(Run::new(card));
        true
    }

    /// Records a run as started at `now`, so its time is bounded. False, and
    /// nothing changes, when [`Runs::start`] would say false.
    #[must_use]
    pub fn start_at(&mut self, card: u64, now: SystemTime) -> bool {
        let started = self.start(card);
        if let Some(run) = self.on_mut(card).filter(|_| started) {
            run.started = Some(now);
        }
        started
    }

    /// Takes a card's run away, when it has one.
    pub fn end(&mut self, card: u64) -> Option<Run> {
        let at = self.live.iter().position(|run| run.card == card)?;
        Some(self.live.remove(at))
    }

    /// Takes every run away, as when the host is lost. Returns their cards.
    pub fn end_all(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.live)
            .into_iter()
            .map(|run| run.card)
            .collect()
    }
}
