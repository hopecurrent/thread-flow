// SPDX-License-Identifier: LicenseRef-Proprietary
//! A task: one piece of an undertaking's work. A task carries a
//! commitment between who asked for it and who does it, and stays separate
//! from whoever does it.

use crate::commitment::{Commitment, Move, NotAllowed, NotDraft, Party, State, Terms, What};
use crate::evidence::Evidence;
use crate::practice::PracticeRef;
use crate::scripts::Scripts;
use crate::usage::Usage;

/// What checks a task's result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DoneWhen {
    /// A check the code runs.
    Check,
    /// The larger task accepts it.
    LargerTask,
    /// The person says yes.
    Person,
}

/// Who does a task.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Doer {
    /// The person.
    Person,
    /// One of the person's characters.
    Character {
        /// The model the character runs, by the name the settings give it.
        model: String,
    },
    /// No one: the task never gets done until someone takes it.
    Nobody,
}

/// Who a doer is, with the model a character runs. A card's doer carries the
/// character's name; a record that chooses a doer carries both.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum DoerId {
    /// The person.
    Person,
    /// One of the person's characters, by its name and the model it runs.
    Character {
        /// The character's name, as the cards show it.
        name: String,
        /// The model it runs, as the settings name it.
        model: String,
    },
}

impl DoerId {
    /// The doer a card holds when this one does it.
    #[must_use]
    pub fn task_doer(&self) -> Doer {
        match self {
            DoerId::Person => Doer::Person,
            DoerId::Character { name, .. } => Doer::Character {
                model: name.clone(),
            },
        }
    }

    /// A short name to show: `person`, or the character's name and model.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            DoerId::Person => String::from("person"),
            DoerId::Character { name, model } => format!("{name} ({model})"),
        }
    }

    /// The id for a card's doer. A character's model is its name, because a
    /// card carries no other name for it; nobody has no id.
    #[must_use]
    pub fn of(doer: &Doer) -> Option<DoerId> {
        match doer {
            Doer::Person => Some(DoerId::Person),
            Doer::Character { model } => Some(DoerId::Character {
                name: model.clone(),
                model: model.clone(),
            }),
            Doer::Nobody => None,
        }
    }
}

/// What sorting found about a task.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sort {
    /// Nobody has sorted it.
    NotSorted,
    /// Its steps are concrete.
    Concrete,
    /// Its steps are abstract.
    Abstract,
}

/// Why a task cannot go to another doer: its commitment stands at `state`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotFree {
    /// Where the task's commitment stands.
    pub state: State,
}

/// The most bytes in one need.
pub const NEED_BYTES: usize = 200;

/// What a task asks of its doer: each need 1 to [`NEED_BYTES`] bytes, with
/// no control character, each once.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize)]
pub struct Needs(Vec<String>);

/// A need that is empty, too long, holds a control character, or comes
/// twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadNeed(pub String);

impl Needs {
    /// The needs, when each is allowed.
    ///
    /// # Errors
    ///
    /// [`BadNeed`] with the first that is not.
    pub fn new(needs: Vec<String>) -> Result<Needs, BadNeed> {
        for (at, need) in needs.iter().enumerate() {
            let bad = need.trim().is_empty()
                || need.len() > NEED_BYTES
                || need.chars().any(char::is_control)
                || needs[..at].contains(need);
            if bad {
                return Err(BadNeed(need.clone()));
            }
        }
        Ok(Needs(needs))
    }

    /// The needs, in order.
    #[must_use]
    pub fn all(&self) -> &[String] {
        &self.0
    }
}

/// One task. Its fields are private, and piece 1 chooses them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    commitment: Commitment,
    done_when: DoneWhen,
    doer: Doer,
    sort: Sort,
    result: Option<What>,
    own_priority: Option<i64>,
    spent_ms: u64,
    usage: Usage,
    scripts: Scripts,
    brief: String,
    needs: Vec<String>,
    evidence: Option<Evidence>,
    practice: Option<PracticeRef>,
}

impl Task {
    /// A new task: its commitment requested on `terms`, no result, no own
    /// priority, and nothing spent. A task that a check the code runs is
    /// sorted concrete at once, with no model asked; any other is not sorted.
    #[must_use]
    pub fn new(terms: Terms, done_when: DoneWhen, doer: Doer) -> Task {
        let sort = if done_when == DoneWhen::Check {
            Sort::Concrete
        } else {
            Sort::NotSorted
        };
        Task {
            commitment: Commitment::request(terms),
            done_when,
            doer,
            sort,
            result: None,
            own_priority: None,
            spent_ms: 0,
            usage: Usage::default(),
            scripts: Scripts::default(),
            brief: String::new(),
            needs: Vec::new(),
            evidence: None,
            practice: None,
        }
    }

    /// What the task is: the *what* of its commitment's terms in force.
    #[must_use]
    pub fn what(&self) -> &What {
        &self.commitment.terms().what
    }

    /// The task's commitment. Who asked is its requester, and the doer is
    /// its performer.
    #[must_use]
    pub fn commitment(&self) -> &Commitment {
        &self.commitment
    }

    /// What checks its result.
    #[must_use]
    pub fn done_when(&self) -> DoneWhen {
        self.done_when
    }

    /// Who does it now.
    #[must_use]
    pub fn doer(&self) -> &Doer {
        &self.doer
    }

    /// What sorting found.
    #[must_use]
    pub fn sort(&self) -> Sort {
        self.sort
    }

    /// The short result that other tasks read, once the doer reported one.
    #[must_use]
    pub fn result(&self) -> Option<&What> {
        self.result.as_ref()
    }

    /// The person's own priority, if the person set one.
    #[must_use]
    pub fn own_priority(&self) -> Option<i64> {
        self.own_priority
    }

    /// The model time the task has cost so far, in milliseconds.
    #[must_use]
    pub fn spent_ms(&self) -> u64 {
        self.spent_ms
    }

    /// What the model requests for this task alone have used so far, every
    /// model summed; the tasks part of it keep their own.
    #[must_use]
    pub fn usage(&self) -> Usage {
        self.usage
    }

    /// The scripts its work may run.
    #[must_use]
    pub fn scripts(&self) -> &Scripts {
        &self.scripts
    }

    /// What its doer needs beyond its *what*: the intent, what done looks
    /// like, and what the doer gets. Empty until set.
    #[must_use]
    pub fn brief(&self) -> &str {
        &self.brief
    }

    /// What it asks of its doer, in order.
    #[must_use]
    pub fn needs(&self) -> &[String] {
        &self.needs
    }

    /// The pointer this card carries for what its author said about it
    /// (`TASK-evidence`).
    #[must_use]
    pub fn evidence(&self) -> Option<&Evidence> {
        self.evidence.as_ref()
    }

    /// A new task as a draft: as [`Task::new`], with its
    /// commitment in [`State::Draft`].
    #[must_use]
    pub fn draft(terms: Terms, done_when: DoneWhen, doer: Doer) -> Task {
        Task::draft_with_evidence(terms, done_when, doer, None)
    }

    /// A new task as a draft that carries `evidence`, when it has one.
    #[must_use]
    pub fn draft_with_evidence(
        terms: Terms,
        done_when: DoneWhen,
        doer: Doer,
        evidence: Option<Evidence>,
    ) -> Task {
        let mut task = Task::new(terms.clone(), done_when, doer);
        task.commitment = Commitment::draft(terms);
        task.evidence = evidence;
        task
    }

    /// `by` makes `mv` on the task's commitment, as [`Commitment::make`]
    /// does; a refused move changes nothing.
    ///
    /// # Errors
    ///
    /// [`NotAllowed`] when the commitment refuses the move.
    ///
    /// # Panics
    ///
    /// On [`Move::Counter`], as [`Commitment::make`] does.
    pub fn make(&mut self, by: Party, mv: Move) -> Result<(), NotAllowed> {
        self.commitment.make(by, mv)
    }

    /// The doer counters with other terms, as [`Commitment::counter`] does; a
    /// refused counter changes nothing.
    ///
    /// # Errors
    ///
    /// [`NotAllowed`] when the commitment refuses the counter.
    pub fn counter(&mut self, offer: Terms) -> Result<(), NotAllowed> {
        self.commitment.counter(offer)
    }

    /// A timer ran out, as [`Commitment::lapse`] has it: the task's
    /// commitment lapses, unless it has ended.
    pub fn lapse(&mut self) {
        self.commitment.lapse();
    }

    /// The doer reports the task done, with its result: the performer's
    /// [`Move::ReportDone`] on the task's commitment. A refused report
    /// changes nothing and keeps any earlier result. A later report, after a
    /// reject, puts its result in place of the earlier one.
    ///
    /// # Errors
    ///
    /// [`NotAllowed`] when the commitment refuses the report.
    pub fn report_done(&mut self, result: What) -> Result<(), NotAllowed> {
        self.commitment.make(Party::Performer, Move::ReportDone)?;
        self.result = Some(result);
        Ok(())
    }

    /// Hands the task to another doer, with a new commitment requested on the
    /// terms in force. Allowed while nobody holds the task: its commitment is
    /// requested, declined, released, or lapsed. A draft takes its new doer
    /// and stays a draft. In any other state the task stays as it was. The
    /// result, the sort, the own priority, and the time spent stay.
    ///
    /// # Errors
    ///
    /// [`NotFree`] when the commitment stands in any other state.
    pub fn give_to(&mut self, doer: Doer) -> Result<(), NotFree> {
        let state = self.commitment.state();
        if state == State::Draft {
            self.doer = doer;
            return Ok(());
        }
        if !matches!(
            state,
            State::Requested | State::Declined | State::Released | State::Lapsed
        ) {
            return Err(NotFree { state });
        }
        self.commitment = Commitment::request(self.commitment.terms().clone());
        self.doer = doer;
        Ok(())
    }

    /// Keeps what sorting found.
    pub fn sort_as(&mut self, sort: Sort) {
        self.sort = sort;
    }

    /// Sets the person's own priority, or takes it away.
    pub fn set_own_priority(&mut self, priority: Option<i64>) {
        self.own_priority = priority;
    }

    /// Adds model time, in milliseconds. The sum stops at the largest `u64`.
    pub fn spend(&mut self, ms: u64) {
        self.spent_ms = self.spent_ms.saturating_add(ms);
    }

    /// Adds what one model request used.
    pub fn add_usage(&mut self, usage: &Usage) {
        self.usage.add(usage);
    }

    /// Puts `scripts` in place of the scripts it had.
    pub fn set_scripts(&mut self, scripts: Scripts) {
        self.scripts = scripts;
    }

    /// Puts `what` in place of a draft's title (`TASK-retitle`).
    ///
    /// # Errors
    ///
    /// [`NotDraft`] when the task is not a draft; nothing changes.
    pub fn retitle(&mut self, what: What) -> Result<(), NotDraft> {
        self.commitment.retitle(what)
    }

    /// Puts `brief` in place of the brief it had.
    pub fn set_brief(&mut self, brief: String) {
        self.brief = brief;
    }

    /// Puts `needs` in place of the needs it had.
    pub fn set_needs(&mut self, needs: Needs) {
        self.needs = needs.0;
    }

    /// Puts `evidence` in place of the evidence it had, or takes it away.
    pub fn set_evidence(&mut self, evidence: Option<Evidence>) {
        self.evidence = evidence;
    }

    /// The practice and routine version that made it, when one did.
    #[must_use]
    pub fn practice(&self) -> Option<&PracticeRef> {
        self.practice.as_ref()
    }

    /// Records the practice and routine version that made it.
    pub fn set_practice(&mut self, practice: PracticeRef) {
        self.practice = Some(practice);
    }

    /// Its doer leaves it: it has no doer from now on, and a
    /// commitment that a doer held goes back to a request.
    pub fn drop_doer(&mut self) {
        if !self.commitment.state().is_ended() && self.commitment.state() != State::Draft {
            self.commitment = Commitment::request(self.commitment.terms().clone());
        }
        self.doer = Doer::Nobody;
    }
}
