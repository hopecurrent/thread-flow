// SPDX-License-Identifier: LicenseRef-Proprietary
//! The assignment: the durable link between a card and the doer that owns it,
//! and the one [`Wait`] that says the work is not running and what it waits on.
//!
//! An assignment is derived from the entries, exactly as a task is
//! (`ASG-derived`). The entries hold no assignment table, so a restart cannot
//! disagree with the ledger.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;
use std::time::{Duration, SystemTime};

use crate::entry::{Change, Entry};
use crate::graph::TaskId;
use crate::task::Doer;

/// The largest name a wait may carry, in bytes of UTF-8.
pub const NAME_BYTES: usize = 200;

/// The largest rule text, in bytes of UTF-8 (`PRAC-rule`).
pub const RULE_BYTES: usize = 2_000;

/// Why dispatch chose an assignment, or why it could not. A reason is a
/// [`Rule`]: a person can read it and the ledger keeps it (`DSP-reason`).
pub type Reason = Rule;

/// A role in the orchestration: what part the assignment plays for a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    /// The card's doer.
    Doer,
    /// The character that shapes a card with the person.
    CardMaker,
    /// The character that explains a card.
    Explainer,
    /// The character that says what matters now and what waits.
    Dealer,
    /// The character that keeps a routine's steps in order.
    Moderator,
    /// The character that only watches a card.
    Watcher,
}

impl Role {
    /// The role as a store keeps it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Doer => "doer",
            Role::CardMaker => "card-maker",
            Role::Explainer => "explainer",
            Role::Dealer => "dealer",
            Role::Moderator => "moderator",
            Role::Watcher => "watcher",
        }
    }

    /// The role a store's name gives, when it is one of these.
    #[must_use]
    pub fn named(name: &str) -> Option<Role> {
        Some(match name {
            "doer" => Role::Doer,
            "card-maker" => Role::CardMaker,
            "explainer" => Role::Explainer,
            "dealer" => Role::Dealer,
            "moderator" => Role::Moderator,
            "watcher" => Role::Watcher,
            _ => return None,
        })
    }
}

/// The rule that chose the assignment, readable and auditable
/// (`design/outcomes.md`: every decision names its rule).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize)]
pub struct Rule(String);

impl Rule {
    /// A rule of 1 to [`RULE_BYTES`] bytes with no control character.
    ///
    /// # Errors
    ///
    /// [`Bad`] when the text is empty, too long, or holds a control character.
    pub fn new(text: String) -> Result<Rule, Bad> {
        if text.is_empty() {
            return Err(Bad("a rule is not empty"));
        }
        if text.len() > RULE_BYTES {
            return Err(Bad("a rule is too long"));
        }
        if text.chars().any(char::is_control) {
            return Err(Bad("a rule has a control character"));
        }
        Ok(Rule(text))
    }

    /// The rule's text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A value the assignment record refuses, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bad(pub &'static str);

impl fmt::Display for Bad {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl Error for Bad {}

/// What a waiting card waits on. There are exactly three cases for the person,
/// and no fourth for code (`ASG-wait`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum WaitOn {
    /// A run, a build, a CI job, or a script the dispatcher can poll.
    Work {
        /// The run or job to poll.
        run: String,
    },
    /// A person: a reviewer, the owner, or someone outside.
    Person {
        /// Who is expected to act.
        who: String,
    },
    /// The world, with no id to poll: a deadline only.
    World {
        /// What the wait is about.
        what: String,
    },
}

impl WaitOn {
    /// The name the wait carries: the run, the person, or the world.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            WaitOn::Work { run } => run,
            WaitOn::Person { who } => who,
            WaitOn::World { what } => what,
        }
    }

    /// Which of the three cases it is.
    #[must_use]
    pub fn kind(&self) -> WaitKind {
        match self {
            WaitOn::Work { .. } => WaitKind::Work,
            WaitOn::Person { .. } => WaitKind::Person,
            WaitOn::World { .. } => WaitKind::World,
        }
    }

    /// Checks that the wait says what it waits on.
    ///
    /// # Errors
    ///
    /// [`Bad`] when the name is empty, over [`NAME_BYTES`], or holds a control
    /// character.
    pub fn check(&self) -> Result<(), Bad> {
        let name = self.name();
        if name.is_empty() {
            return Err(Bad("a wait says what it waits on"));
        }
        if name.len() > NAME_BYTES {
            return Err(Bad("a wait's name is too long"));
        }
        if name.chars().any(char::is_control) {
            return Err(Bad("a wait's name has a control character"));
        }
        Ok(())
    }
}

/// Which of the three cases a wait is, for a view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WaitKind {
    /// A run, build, or script.
    Work,
    /// A person.
    Person,
    /// The world, with a deadline only.
    World,
}

/// The one wait a card can be in: what it waits on, since when, and when the
/// dispatcher looks again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wait {
    on: WaitOn,
    since: SystemTime,
    deadline: Option<SystemTime>,
    next_check: Option<Duration>,
}

impl Wait {
    /// A wait that says what it waits on, and has a deadline or a next check.
    ///
    /// # Errors
    ///
    /// [`Bad`] when the wait names nothing, when its name is not a
    /// [`NAME_BYTES`]-bounded text, when it has neither a deadline nor a next
    /// check, or when its next check is zero.
    pub fn new(
        on: WaitOn,
        since: SystemTime,
        deadline: Option<SystemTime>,
        next_check: Option<Duration>,
    ) -> Result<Wait, Bad> {
        on.check()?;
        if matches!(on, WaitOn::World { .. }) {
            if deadline.is_none() {
                return Err(Bad("a wait on the world has a deadline"));
            }
            if next_check.is_some() {
                return Err(Bad("a wait on the world has no next check"));
            }
        }
        if deadline.is_none() && next_check.is_none() {
            return Err(Bad("a wait needs a deadline or a next check"));
        }
        if next_check == Some(Duration::ZERO) {
            return Err(Bad("a wait's next check is longer than zero"));
        }
        Ok(Wait {
            on,
            since,
            deadline,
            next_check,
        })
    }

    /// What it waits on.
    #[must_use]
    pub fn on(&self) -> &WaitOn {
        &self.on
    }

    /// When the wait began.
    #[must_use]
    pub fn since(&self) -> SystemTime {
        self.since
    }

    /// When the wait is due, if it is.
    #[must_use]
    pub fn deadline(&self) -> Option<SystemTime> {
        self.deadline
    }

    /// How long the dispatcher waits before looking again, if it polls.
    #[must_use]
    pub fn next_check(&self) -> Option<Duration> {
        self.next_check
    }

    /// Whether the wait's deadline has passed by `now`.
    #[must_use]
    pub fn overdue(&self, now: SystemTime) -> bool {
        self.deadline.is_some_and(|deadline| now >= deadline)
    }
}

/// Where an assignment stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AssignmentState {
    /// Written, and no one has taken it.
    Offered,
    /// Taken by a doer, whose run has not started.
    Claimed,
    /// A run holds it.
    Running,
    /// Not running: it waits on `Wait` (`ASG-wait`).
    Waiting,
    /// The work ended with its result.
    Finished,
    /// The work ended without its result.
    Failed,
    /// The doer gave it back.
    Released,
    /// No doer in the cast could take it (`DSP-blocked`).
    Blocked,
}

impl AssignmentState {
    /// The state as a store keeps it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            AssignmentState::Offered => "offered",
            AssignmentState::Claimed => "claimed",
            AssignmentState::Running => "running",
            AssignmentState::Waiting => "waiting",
            AssignmentState::Finished => "finished",
            AssignmentState::Failed => "failed",
            AssignmentState::Released => "released",
            AssignmentState::Blocked => "blocked",
        }
    }

    /// The state a store's name gives, when it is one of these.
    #[must_use]
    pub fn named(name: &str) -> Option<AssignmentState> {
        Some(match name {
            "offered" => AssignmentState::Offered,
            "claimed" => AssignmentState::Claimed,
            "running" => AssignmentState::Running,
            "waiting" => AssignmentState::Waiting,
            "finished" => AssignmentState::Finished,
            "failed" => AssignmentState::Failed,
            "released" => AssignmentState::Released,
            "blocked" => AssignmentState::Blocked,
            _ => return None,
        })
    }

    /// Whether this is one of the three live states: claimed, running, waiting.
    #[must_use]
    pub fn is_live(self) -> bool {
        matches!(
            self,
            AssignmentState::Claimed | AssignmentState::Running | AssignmentState::Waiting
        )
    }

    /// Whether no change may leave this state except a new offer.
    #[must_use]
    pub fn is_ended(self) -> bool {
        matches!(
            self,
            AssignmentState::Finished | AssignmentState::Failed | AssignmentState::Released
        )
    }

    /// Whether no doer in the cast could take the card. A blocked assignment
    /// is replaced when a doer can take it, or by another blocked reason when
    /// the unmet need changes (`DSP-blocked`).
    #[must_use]
    pub fn is_blocked(self) -> bool {
        self == AssignmentState::Blocked
    }
}

/// One card's current assignment: who owns it, in what role, in what state,
/// under what rule, and, when it is waiting, on what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assignment {
    card: TaskId,
    doer: Doer,
    role: Role,
    state: AssignmentState,
    since: SystemTime,
    rule: Rule,
    wait: Option<Wait>,
}

impl Assignment {
    /// The card it is for.
    #[must_use]
    pub fn card(&self) -> TaskId {
        self.card
    }

    /// The doer that owns it.
    #[must_use]
    pub fn doer(&self) -> &Doer {
        &self.doer
    }

    /// The part it plays for the card.
    #[must_use]
    pub fn role(&self) -> Role {
        self.role
    }

    /// Where it stands.
    #[must_use]
    pub fn state(&self) -> AssignmentState {
        self.state
    }

    /// When it entered the state it stands in.
    #[must_use]
    pub fn since(&self) -> SystemTime {
        self.since
    }

    /// The rule that chose it.
    #[must_use]
    pub fn rule(&self) -> &Rule {
        &self.rule
    }

    /// The wait it is in, when it is waiting.
    #[must_use]
    pub fn wait(&self) -> Option<&Wait> {
        self.wait.as_ref()
    }
}

/// Which step of a claim a [`Claim`] permits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClaimTo {
    /// Take an offered assignment: offered to claimed.
    Claimed,
    /// Start a claimed assignment's run: claimed to running.
    Running,
}

impl ClaimTo {
    /// The step as a store keeps it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            ClaimTo::Claimed => "claimed",
            ClaimTo::Running => "running",
        }
    }

    /// The step a store's name gives, when it is one of these.
    #[must_use]
    pub fn named(name: &str) -> Option<ClaimTo> {
        Some(match name {
            "claimed" => ClaimTo::Claimed,
            "running" => ClaimTo::Running,
            _ => return None,
        })
    }
}

/// The ledger's permission to write one claim. Only
/// [`AssignmentLedger::claim`] makes one, and it is not `Copy`, so a caller
/// cannot claim twice with one value (`ASG-claim`).
#[derive(Debug, PartialEq, Eq)]
pub struct Claim {
    card: TaskId,
    to: ClaimTo,
}

impl Claim {
    /// The card it is for.
    #[must_use]
    pub fn card(&self) -> TaskId {
        self.card
    }

    /// The step it permits.
    #[must_use]
    pub fn to(&self) -> ClaimTo {
        self.to
    }
}

/// Where a waking wait goes (`ASG-wake`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WakeTo {
    /// The work goes on.
    Running,
    /// The wait was the last step, and the work is done.
    Finished,
    /// The wait ended without the work.
    Failed,
}

impl WakeTo {
    /// The state as a store keeps it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            WakeTo::Running => "running",
            WakeTo::Finished => "finished",
            WakeTo::Failed => "failed",
        }
    }

    /// The state a store's name gives, when it is one of these.
    #[must_use]
    pub fn named(name: &str) -> Option<WakeTo> {
        Some(match name {
            "running" => WakeTo::Running,
            "finished" => WakeTo::Finished,
            "failed" => WakeTo::Failed,
            _ => return None,
        })
    }
}

/// Why a change to an assignment does not apply. A refused change changes
/// nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The entries have not added the card the change names.
    Unknown(TaskId),
    /// The card already has a live assignment, so an offer cannot replace it.
    AlreadyLive(TaskId),
    /// A claim to claimed needs an offered assignment.
    AlreadyClaimed(TaskId),
    /// A claim to running needs a claimed assignment.
    AlreadyRunning(TaskId),
    /// A wait needs a running assignment.
    NotRunning(TaskId),
    /// A waking needs a waiting assignment.
    NotWaiting(TaskId),
    /// The assignment waits, and only a waking leaves it.
    Waiting(TaskId),
    /// The assignment has ended.
    Ended(TaskId),
    /// A value the record refuses.
    Value(Bad),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Unknown(card) => write!(f, "card {} has no assignment", card.number()),
            Refused::AlreadyLive(card) => {
                write!(f, "card {} already has a live assignment", card.number())
            }
            Refused::AlreadyClaimed(card) => {
                write!(f, "card {} is already claimed", card.number())
            }
            Refused::AlreadyRunning(card) => {
                write!(f, "card {} is already running", card.number())
            }
            Refused::NotRunning(card) => write!(f, "card {} is not running", card.number()),
            Refused::NotWaiting(card) => write!(f, "card {} is not waiting", card.number()),
            Refused::Waiting(card) => {
                write!(
                    f,
                    "card {} waits, and only a waking leaves it",
                    card.number()
                )
            }
            Refused::Ended(card) => write!(f, "card {} has ended", card.number()),
            Refused::Value(bad) => write!(f, "{bad}"),
        }
    }
}

impl Error for Refused {}

/// Every card's current assignment, built from the entries alone
/// (`ASG-derived`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssignmentLedger {
    assignments: BTreeMap<u64, Assignment>,
}

impl AssignmentLedger {
    /// A ledger with no assignment.
    #[must_use]
    pub fn new() -> AssignmentLedger {
        AssignmentLedger::default()
    }

    /// Builds the ledger from the entries in order. It stops at the first
    /// assignment change that does not apply, giving that entry's place,
    /// counted from 0, with the reason (`ASG-derived`).
    ///
    /// # Errors
    ///
    /// `(place, why)` for the first entry that does not apply.
    pub fn replay(entries: &[Entry]) -> Result<AssignmentLedger, (usize, Refused)> {
        let mut ledger = AssignmentLedger::new();
        let mut cards: BTreeSet<u64> = BTreeSet::new();
        let mut next = 0;
        for (place, entry) in entries.iter().enumerate() {
            if matches!(entry.change, Change::Add { .. } | Change::Draft { .. }) {
                cards.insert(next);
                next += 1;
            }
            ledger
                .apply_known(&entry.change, entry.at, Some(&cards))
                .map_err(|why| (place, why))?;
        }
        Ok(ledger)
    }

    /// One card's current assignment, when it has one.
    #[must_use]
    pub fn assignment(&self, card: TaskId) -> Option<&Assignment> {
        self.assignments.get(&card.number())
    }

    /// Every assignment, in card order.
    pub fn assignments(&self) -> impl Iterator<Item = &Assignment> {
        self.assignments.values()
    }

    /// The wait the card is in, when it is waiting.
    #[must_use]
    pub fn wait(&self, card: TaskId) -> Option<&Wait> {
        self.assignment(card)
            .filter(|assignment| assignment.state == AssignmentState::Waiting)
            .and_then(Assignment::wait)
    }

    /// Whether any card waits now.
    #[must_use]
    pub fn has_wait(&self) -> bool {
        self.assignments
            .values()
            .any(|assignment| assignment.state == AssignmentState::Waiting)
    }

    /// Whether the card waits on something the person should be told about:
    /// a wait on a person, or a wait on the world whose deadline has passed.
    /// A wait on work is the dispatcher's to check, not the person's.
    #[must_use]
    pub fn attention(&self, card: TaskId, now: SystemTime) -> bool {
        let Some(wait) = self.wait(card) else {
            return false;
        };
        match wait.on().kind() {
            WaitKind::Person => true,
            WaitKind::Work => false,
            WaitKind::World => wait.overdue(now),
        }
    }

    /// The one claim the ledger permits for `card`, for the step `to`.
    ///
    /// # Errors
    ///
    /// [`Refused::Unknown`] when the card has no assignment,
    /// [`Refused::AlreadyClaimed`] when a claim to claimed is not for an
    /// offered assignment, and [`Refused::AlreadyRunning`] when a claim to
    /// running is not for a claimed assignment.
    pub fn claim(&self, card: TaskId, to: ClaimTo) -> Result<Claim, Refused> {
        let assignment = self.assignment(card).ok_or(Refused::Unknown(card))?;
        match (assignment.state, to) {
            (AssignmentState::Offered, ClaimTo::Claimed)
            | (AssignmentState::Claimed, ClaimTo::Running) => Ok(Claim { card, to }),
            (_, ClaimTo::Claimed) => Err(Refused::AlreadyClaimed(card)),
            (_, ClaimTo::Running) => Err(Refused::AlreadyRunning(card)),
        }
    }

    /// Applies one change. A change that is not about an assignment changes
    /// nothing.
    ///
    /// # Errors
    ///
    /// [`Refused`] for a change that does not apply; the ledger is unchanged.
    pub fn apply(&mut self, change: &Change, at: SystemTime) -> Result<(), Refused> {
        self.apply_known(change, at, None)
    }

    /// Applies one change, knowing which cards the entries had added before
    /// it when `cards` is some; replay uses this so an assignment cannot name
    /// a card added later.
    fn apply_known(
        &mut self,
        change: &Change,
        at: SystemTime,
        cards: Option<&BTreeSet<u64>>,
    ) -> Result<(), Refused> {
        match change {
            Change::Assign {
                card,
                doer,
                role,
                rule,
            } => {
                self.require_card(*card, cards)?;
                self.replaceable(*card)?;
                self.assignments.insert(
                    card.number(),
                    Assignment {
                        card: *card,
                        doer: doer.clone(),
                        role: *role,
                        state: AssignmentState::Offered,
                        since: at,
                        rule: rule.clone(),
                        wait: None,
                    },
                );
                Ok(())
            }
            Change::Block { card, rule } => {
                self.require_card(*card, cards)?;
                self.replaceable(*card)?;
                self.assignments.insert(
                    card.number(),
                    Assignment {
                        card: *card,
                        doer: Doer::Nobody,
                        role: Role::Doer,
                        state: AssignmentState::Blocked,
                        since: at,
                        rule: rule.clone(),
                        wait: None,
                    },
                );
                Ok(())
            }
            Change::Claim { card, to } => {
                self.require_card(*card, cards)?;
                let assignment = self
                    .assignments
                    .get_mut(&card.number())
                    .ok_or(Refused::Unknown(*card))?;
                let state = match (assignment.state, to) {
                    (AssignmentState::Offered, ClaimTo::Claimed) => AssignmentState::Claimed,
                    (AssignmentState::Claimed, ClaimTo::Running) => AssignmentState::Running,
                    (_, ClaimTo::Claimed) => return Err(Refused::AlreadyClaimed(*card)),
                    (_, ClaimTo::Running) => return Err(Refused::AlreadyRunning(*card)),
                };
                assignment.state = state;
                assignment.since = at;
                assignment.wait = None;
                Ok(())
            }
            Change::Wait {
                card,
                on,
                deadline,
                next_check,
            } => {
                self.require_card(*card, cards)?;
                let wait =
                    Wait::new(on.clone(), at, *deadline, *next_check).map_err(Refused::Value)?;
                let assignment = self
                    .assignments
                    .get_mut(&card.number())
                    .ok_or(Refused::Unknown(*card))?;
                if assignment.state != AssignmentState::Running {
                    return Err(Refused::NotRunning(*card));
                }
                assignment.state = AssignmentState::Waiting;
                assignment.since = at;
                assignment.wait = Some(wait);
                Ok(())
            }
            Change::Wake { card, to } => {
                self.require_card(*card, cards)?;
                let assignment = self
                    .assignments
                    .get_mut(&card.number())
                    .ok_or(Refused::Unknown(*card))?;
                if assignment.state != AssignmentState::Waiting {
                    return Err(Refused::NotWaiting(*card));
                }
                assignment.state = match to {
                    WakeTo::Running => AssignmentState::Running,
                    WakeTo::Finished => AssignmentState::Finished,
                    WakeTo::Failed => AssignmentState::Failed,
                };
                assignment.since = at;
                assignment.wait = None;
                Ok(())
            }
            Change::Finish { card } => self.end(*card, cards, at, AssignmentState::Finished),
            Change::Fail { card } => self.end(*card, cards, at, AssignmentState::Failed),
            Change::Release { card } => {
                self.require_card(*card, cards)?;
                let assignment = self
                    .assignments
                    .get_mut(&card.number())
                    .ok_or(Refused::Unknown(*card))?;
                match assignment.state {
                    AssignmentState::Offered
                    | AssignmentState::Claimed
                    | AssignmentState::Running => {}
                    AssignmentState::Waiting => return Err(Refused::Waiting(*card)),
                    AssignmentState::Finished
                    | AssignmentState::Failed
                    | AssignmentState::Released => return Err(Refused::Ended(*card)),
                    AssignmentState::Blocked => return Err(Refused::Ended(*card)),
                }
                assignment.state = AssignmentState::Released;
                assignment.since = at;
                assignment.wait = None;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn end(
        &mut self,
        card: TaskId,
        cards: Option<&BTreeSet<u64>>,
        at: SystemTime,
        state: AssignmentState,
    ) -> Result<(), Refused> {
        self.require_card(card, cards)?;
        let assignment = self
            .assignments
            .get_mut(&card.number())
            .ok_or(Refused::Unknown(card))?;
        match assignment.state {
            AssignmentState::Claimed | AssignmentState::Running => {}
            AssignmentState::Waiting => return Err(Refused::Waiting(card)),
            AssignmentState::Offered => return Err(Refused::NotRunning(card)),
            AssignmentState::Finished
            | AssignmentState::Failed
            | AssignmentState::Released
            | AssignmentState::Blocked => {
                return Err(Refused::Ended(card));
            }
        }
        assignment.state = state;
        assignment.since = at;
        assignment.wait = None;
        Ok(())
    }

    /// Whether a new offer or block may replace what the card holds: nothing,
    /// an ended assignment, or a blocked one.
    fn replaceable(&self, card: TaskId) -> Result<(), Refused> {
        if let Some(before) = self.assignments.get(&card.number())
            && !before.state.is_ended()
            && !before.state.is_blocked()
        {
            return Err(Refused::AlreadyLive(card));
        }
        Ok(())
    }

    fn require_card(&self, card: TaskId, cards: Option<&BTreeSet<u64>>) -> Result<(), Refused> {
        if cards.is_some_and(|cards| !cards.contains(&card.number())) {
            return Err(Refused::Unknown(card));
        }
        Ok(())
    }
}

impl Change {
    /// The claim change the ledger's permission permits. It consumes the
    /// [`Claim`], so one permission writes one entry.
    #[must_use]
    pub fn claim(claim: Claim) -> Change {
        Change::Claim {
            card: claim.card(),
            to: claim.to(),
        }
    }
}
