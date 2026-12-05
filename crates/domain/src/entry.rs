// SPDX-License-Identifier: LicenseRef-Proprietary
//! An entry: one change to an undertaking's tasks, written by one writer at
//! one time. The task graph is a view
//! built from the entries in order.

use std::time::SystemTime;

use crate::assignment::{ClaimTo, Role, Rule, WaitOn, WakeTo};
use crate::commitment::{Move, NotAllowed, NotDraft, Party, Terms, What};
use crate::evidence::Evidence;
use crate::graph::{BadEdge, Edge, Graph, Snapshot, TaskId};
use crate::practice::PracticeRef;
use crate::scripts::Scripts;
use crate::task::{Doer, DoerId, DoneWhen, Needs, NotFree, Sort, Task};
use crate::usage::ModelUse;

/// Whose log an entry is in.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Writer {
    /// The person.
    Person,
    /// One of the person's characters, by its name.
    Character(String),
}

/// How a folder's gate ended for a card's head (`GATE-run` in
/// `specs/03-service.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GateOutcome {
    /// The gate passed.
    Green,
    /// The gate failed, or could not run.
    Red,
}

impl GateOutcome {
    /// The outcome as the store keeps it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            GateOutcome::Green => "green",
            GateOutcome::Red => "red",
        }
    }

    /// The outcome a stored word names.
    #[must_use]
    pub fn named(word: &str) -> Option<GateOutcome> {
        match word {
            "green" => Some(GateOutcome::Green),
            "red" => Some(GateOutcome::Red),
            _ => None,
        }
    }

    /// Whether the gate passed.
    #[must_use]
    pub fn is_green(self) -> bool {
        self == GateOutcome::Green
    }
}

/// The most bytes of a gate's output an entry keeps. The rest stays outside
/// the folder, where the gate ran (`GATE-run`).
pub const GATE_LOG_BYTES: usize = 4_096;

/// The end of `output`, at most [`GATE_LOG_BYTES`], cut at a character's edge.
#[must_use]
pub fn gate_log(output: &str) -> String {
    if output.len() <= GATE_LOG_BYTES {
        return output.to_owned();
    }
    let mut start = output.len().saturating_sub(GATE_LOG_BYTES);
    while !output.is_char_boundary(start) {
        start = start.saturating_add(1);
    }
    format!("(the start was left out)\n{}", &output[start..])
}

/// One change to the task graph. Each kind does what one function of the
/// graph or of a task does, with the same values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// A new task: `Task::new` with these values, then `Graph::add`.
    Add {
        /// The terms asked for.
        terms: Terms,
        /// What checks the result.
        done_when: DoneWhen,
        /// Who does it.
        doer: Doer,
    },
    /// An edge: `Graph::link`.
    Link {
        /// Where the edge starts.
        from: TaskId,
        /// Its kind.
        kind: Edge,
        /// Where it ends.
        to: TaskId,
    },
    /// A move on a task's commitment: `Task::make`.
    Make {
        /// The task.
        task: TaskId,
        /// Who makes the move.
        by: Party,
        /// The move.
        mv: Move,
    },
    /// The doer's counter: `Task::counter`.
    Counter {
        /// The task.
        task: TaskId,
        /// The terms offered.
        offer: Terms,
    },
    /// The doer's report, with its result: `Task::report_done`.
    ReportDone {
        /// The task.
        task: TaskId,
        /// The result.
        result: What,
    },
    /// A timer ran out: `Task::lapse`.
    Lapse {
        /// The task.
        task: TaskId,
    },
    /// The task goes to another doer: `Task::give_to`.
    GiveTo {
        /// The task.
        task: TaskId,
        /// The new doer.
        doer: Doer,
    },
    /// What sorting found: `Task::sort_as`.
    SortAs {
        /// The task.
        task: TaskId,
        /// The finding.
        sort: Sort,
    },
    /// The person's own priority: `Task::set_own_priority`.
    OwnPriority {
        /// The task.
        task: TaskId,
        /// The priority, or none.
        priority: Option<i64>,
    },
    /// Model time spent: `Task::spend`.
    Spend {
        /// The task.
        task: TaskId,
        /// The time, in milliseconds.
        ms: u64,
    },
    /// What one model request for the task used: `Task::add_usage`.
    Use {
        /// The task.
        task: TaskId,
        /// The run that made the request, as the core names runs.
        run: String,
        /// What it used.
        used: ModelUse,
    },
    /// A new task as a draft: `Task::draft`, then `Graph::add`.
    Draft {
        /// The terms drafted.
        terms: Terms,
        /// What checks the result.
        done_when: DoneWhen,
        /// Who would do it.
        doer: Doer,
        /// The pointer the draft cites, when it cites one.
        evidence: Option<Evidence>,
        /// The character that proposed it, when a character did. The entry's
        /// writer is still the person, so the person keeps every requester's
        /// move.
        author: Option<DoerId>,
    },
    /// Its brief: `Task::set_brief`.
    Brief {
        /// The task.
        task: TaskId,
        /// The brief, in place of the one it had.
        brief: String,
    },
    /// Its needs: `Task::set_needs`.
    Needs {
        /// The task.
        task: TaskId,
        /// The needs, in place of the ones it had.
        needs: Needs,
    },
    /// Its doer leaves it: `Task::drop_doer`.
    Drop {
        /// The task.
        task: TaskId,
    },
    /// The scripts its work may run: `Task::set_scripts`.
    Scripts {
        /// The task.
        task: TaskId,
        /// The scripts, in place of the ones it had.
        scripts: Scripts,
    },
    /// A draft's title changes: `Task::retitle`.
    Retitle {
        /// The task.
        task: TaskId,
        /// The new title, in place of the one it had.
        what: What,
    },
    /// The practice and routine version that made the task: `Task::set_practice`.
    Practice {
        /// The task.
        task: TaskId,
        /// The practice and routine version.
        practice: PracticeRef,
    },
    /// A card's assignment: the doer that owns it, its role, and the rule that
    /// chose it (`ASG-one`).
    Assign {
        /// The card.
        card: TaskId,
        /// The doer that owns it.
        doer: Doer,
        /// The part it plays for the card.
        role: Role,
        /// The rule that chose it.
        rule: Rule,
    },
    /// No doer could take the card, and the rule names the need nobody met
    /// (`DSP-blocked`).
    Block {
        /// The card.
        card: TaskId,
        /// Why no doer could take it.
        rule: Rule,
    },
    /// One step of a claim: offered to claimed, or claimed to running
    /// (`ASG-claim`).
    Claim {
        /// The card.
        card: TaskId,
        /// The step the claim permits.
        to: ClaimTo,
    },
    /// A card enters its one wait (`ASG-wait`).
    Wait {
        /// The card.
        card: TaskId,
        /// What it waits on.
        on: WaitOn,
        /// When the wait is due, if it is.
        deadline: Option<SystemTime>,
        /// How long before the dispatcher looks again, if it polls.
        next_check: Option<std::time::Duration>,
    },
    /// A waiting card wakes, to running, finished, or failed (`ASG-wake`).
    Wake {
        /// The card.
        card: TaskId,
        /// Where the waking goes.
        to: WakeTo,
    },
    /// A card's assignment ends with its work.
    Finish {
        /// The card.
        card: TaskId,
    },
    /// A card's assignment ends without its work.
    Fail {
        /// The card.
        card: TaskId,
    },
    /// A card's doer gives the assignment back.
    Release {
        /// The card.
        card: TaskId,
    },
    /// The folder's gate ran on the card's place, at one sha, with its output
    /// kept outside the folder (`GATE-run`).
    Gate {
        /// The card.
        card: TaskId,
        /// The folder whose gate ran.
        folder: String,
        /// The head sha the gate ran on.
        sha: String,
        /// How it ended.
        outcome: GateOutcome,
        /// The end of its output, bounded by [`GATE_LOG_BYTES`].
        log_tail: String,
    },
    /// One `(folder, branch, sha)` landed on the folder's default branch
    /// (`MERGE-once`).
    Merge {
        /// The card.
        card: TaskId,
        /// The folder the merge landed in.
        folder: String,
        /// The branch it landed on.
        branch: String,
        /// The sha that landed.
        sha: String,
    },
    /// The person undoes one of their own entries (`TASK-retract`). It is an
    /// entry of its own, and it names the entry it undoes by its place in the
    /// log, which is what the store keeps.
    Retract {
        /// The entry it undoes.
        target: EntryId,
        /// The person's reason, when they gave one.
        reason: Option<String>,
    },
}

impl Change {
    /// The tasks the change changes, for `apply` and for a retraction telling
    /// whether a later entry moved past one (`TASK-retract`). An add and a
    /// draft change no task the graph already has. A link changes the tasks at
    /// both of its ends. A retraction names an entry, and which task that
    /// entry changed is the log's to say, not this change's.
    #[must_use]
    pub fn tasks(&self) -> Vec<TaskId> {
        match self {
            Change::Add { .. } | Change::Draft { .. } | Change::Retract { .. } => Vec::new(),
            Change::Make { task, .. }
            | Change::Counter { task, .. }
            | Change::ReportDone { task, .. }
            | Change::Lapse { task }
            | Change::GiveTo { task, .. }
            | Change::SortAs { task, .. }
            | Change::OwnPriority { task, .. }
            | Change::Spend { task, .. }
            | Change::Use { task, .. }
            | Change::Scripts { task, .. }
            | Change::Brief { task, .. }
            | Change::Needs { task, .. }
            | Change::Drop { task }
            | Change::Retitle { task, .. }
            | Change::Practice { task, .. }
            | Change::Assign { card: task, .. }
            | Change::Block { card: task, .. }
            | Change::Claim { card: task, .. }
            | Change::Wait { card: task, .. }
            | Change::Wake { card: task, .. }
            | Change::Finish { card: task }
            | Change::Fail { card: task }
            | Change::Release { card: task }
            | Change::Gate { card: task, .. }
            | Change::Merge { card: task, .. } => vec![*task],
            Change::Link { from, to, .. } => vec![*from, *to],
        }
    }

    /// Whether the change is about a card's assignment rather than its task.
    /// An assignment change changes no task and no link.
    #[must_use]
    pub fn is_assignment(&self) -> bool {
        matches!(
            self,
            Change::Assign { .. }
                | Change::Block { .. }
                | Change::Claim { .. }
                | Change::Wait { .. }
                | Change::Wake { .. }
                | Change::Finish { .. }
                | Change::Fail { .. }
                | Change::Release { .. }
        )
    }
}

/// One entry in a writer's log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Whose log it is in.
    pub writer: Writer,
    /// When the writer wrote it.
    pub at: SystemTime,
    /// What it changes.
    pub change: Change,
}

/// Why a change does not apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The change names a task the graph does not have. A [`Change::Link`]
    /// never gives this reason; its unknown task comes back inside
    /// [`Refused::Edge`].
    Unknown(TaskId),
    /// The graph refused the edge.
    Edge(BadEdge),
    /// The task's commitment refused the move, the counter, or the report.
    Move(NotAllowed),
    /// A [`Change::Make`] carried [`Move::Counter`]. A counter carries terms,
    /// so it is a [`Change::Counter`]. An unknown task comes before this
    /// reason.
    NoTerms,
    /// The task could not go to another doer.
    NotFree(NotFree),
    /// The task is not a draft, so its title does not change.
    NotDraft(NotDraft),
    /// A character proposed a draft with no evidence (`TASK-evidence`).
    NoEvidence,
    /// The change is a retraction, and `TASK-retract` does not allow it.
    NoRetract(NoRetract),
}

/// Why a retraction does not apply (`TASK-retract`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoRetract {
    /// The entry names an entry the log does not have: a place past the last
    /// entry, or the retraction's own place.
    Unknown(EntryId),
    /// The entry the person undoes was written by a character, and a person
    /// retracts only what their own answer wrote.
    NotPerson,
    /// The card moved past the entry: a later entry changed the same task, so
    /// undoing it would take that later work away too.
    MovedPast,
    /// The entry is already retracted. A retraction is undone by nothing, so a
    /// second one of the same entry does not apply.
    Already,
}

/// An entry's place in its writer's log, counted from 0, which is how the
/// store names an entry (`TASK-store`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntryId(usize);

impl EntryId {
    /// The place as a number.
    #[must_use]
    pub fn number(self) -> u64 {
        u64::try_from(self.0).unwrap_or(u64::MAX)
    }

    /// The place with this number.
    #[must_use]
    pub fn numbered(number: u64) -> EntryId {
        EntryId(usize::try_from(number).unwrap_or(usize::MAX))
    }
}

/// What a retraction needs to know about one entry: who wrote it, and the
/// graph as it stood before it.
struct Earlier {
    /// Who wrote the entry.
    writer: Writer,
    /// The graph before the entry.
    before: Snapshot,
    /// The tasks the entry changed, directly or by a link.
    tasks: Vec<TaskId>,
}

/// Undoes the entry at `target`, giving the graph as it stood before that
/// entry (`TASK-retract`). A refused retraction changes nothing.
fn retract(graph: &mut Graph, earlier: &[Earlier], target: EntryId) -> Result<(), Refused> {
    let Some(entry) = earlier.get(target.0) else {
        return Err(Refused::NoRetract(NoRetract::Unknown(target)));
    };
    if entry.writer != Writer::Person {
        return Err(Refused::NoRetract(NoRetract::NotPerson));
    }
    // Every task the entry changed stands as it did before it: the entry is
    // one the person already retracted, and a retraction is undone by nothing.
    if entry
        .tasks
        .iter()
        .all(|at| entry.before.stands_as(graph, *at))
    {
        return Err(Refused::NoRetract(NoRetract::Already));
    }
    // The card moved past the entry when a later entry changed a task this one
    // changed, and undoing this one would then take the later work away too.
    let later = &earlier[target.0.saturating_add(1)..];
    if later
        .iter()
        .any(|one| one.tasks.iter().any(|at| entry.tasks.contains(at)))
    {
        return Err(Refused::NoRetract(NoRetract::MovedPast));
    }
    graph.restore(&entry.before);
    Ok(())
}

/// Applies one change to the graph. A refused change changes nothing, and
/// never panics.
///
/// A retraction needs the entries that came before it, and a graph does not
/// keep them, so this function refuses every one; [`replay`] is what applies
/// a retraction (`TASK-retract`).
pub fn apply(graph: &mut Graph, change: &Change) -> Result<(), Refused> {
    // An assignment change is not a change to the tasks. The assignment ledger
    // checks it (`ASG-*` in `specs/03-service.md`), and the graph has nothing
    // to do.
    if change.is_assignment() {
        return Ok(());
    }
    if let Change::Retract { target, .. } = change {
        // Which entry a retraction undoes, who wrote it, and what came after
        // it are all in the entries, and a graph keeps none of them. A
        // retraction is refused here rather than undone on a guess, and
        // `replay` is what applies one.
        return Err(Refused::NoRetract(NoRetract::Unknown(*target)));
    }
    match change {
        Change::Add {
            terms,
            done_when,
            doer,
        } => {
            graph.add(Task::new(terms.clone(), *done_when, doer.clone()));
            return Ok(());
        }
        Change::Draft {
            terms,
            done_when,
            doer,
            evidence,
            author,
        } => {
            if matches!(author, Some(DoerId::Character { .. })) && evidence.is_none() {
                return Err(Refused::NoEvidence);
            }
            graph.add(Task::draft_with_evidence(
                terms.clone(),
                *done_when,
                doer.clone(),
                evidence.clone(),
            ));
            return Ok(());
        }
        Change::Link { from, kind, to } => {
            return graph.link(*from, *kind, *to).map_err(Refused::Edge);
        }
        _ => {}
    }
    // Every other kind that reaches here changes one task the graph has, and
    // `tasks` names it.
    let Some(id) = change.tasks().first().copied() else {
        // An add, a draft, a link, and a retraction returned above, so nothing
        // else changes no task.
        return Ok(());
    };
    let task = graph.task_mut(id).ok_or(Refused::Unknown(id))?;
    match change {
        Change::Make { by, mv, .. } => {
            if *mv == Move::Counter {
                return Err(Refused::NoTerms);
            }
            task.make(*by, *mv).map_err(Refused::Move)
        }
        Change::Counter { offer, .. } => task.counter(offer.clone()).map_err(Refused::Move),
        Change::ReportDone { result, .. } => {
            task.report_done(result.clone()).map_err(Refused::Move)
        }
        Change::GiveTo { doer, .. } => task.give_to(doer.clone()).map_err(Refused::NotFree),
        Change::Lapse { .. } => {
            task.lapse();
            Ok(())
        }
        Change::SortAs { sort, .. } => {
            task.sort_as(*sort);
            Ok(())
        }
        Change::OwnPriority { priority, .. } => {
            task.set_own_priority(*priority);
            Ok(())
        }
        Change::Spend { ms, .. } => {
            task.spend(*ms);
            Ok(())
        }
        Change::Use { used, .. } => {
            task.add_usage(&used.usage);
            Ok(())
        }
        Change::Scripts { scripts, .. } => {
            task.set_scripts(scripts.clone());
            Ok(())
        }
        Change::Brief { brief, .. } => {
            task.set_brief(brief.clone());
            Ok(())
        }
        Change::Needs { needs, .. } => {
            task.set_needs(needs.clone());
            Ok(())
        }
        Change::Drop { .. } => {
            task.drop_doer();
            Ok(())
        }
        Change::Retitle { what, .. } => task.retitle(what.clone()).map_err(Refused::NotDraft),
        Change::Practice { practice, .. } => {
            task.set_practice(practice.clone());
            Ok(())
        }
        // A gate result and a merge are records the core keeps about the
        // card, not changes to the task: every reader takes them from the log.
        Change::Gate { .. } | Change::Merge { .. } => Ok(()),
        // Every assignment change returned above, and every other kind of
        // task change returned before the task was looked up.
        _ => Ok(()),
    }
}
/// The graph that the entries build: each change applied in order, starting
/// from a graph with no task. It stops at the first change that does not
/// apply, and gives that entry's place in the list, counted from 0, with the
/// reason.
pub fn replay(entries: &[Entry]) -> Result<Graph, (usize, Refused)> {
    let mut graph = Graph::new();
    let mut earlier: Vec<Earlier> = Vec::new();
    for (place, entry) in entries.iter().enumerate() {
        let before = graph.snapshot();
        let tasks = match &entry.change {
            Change::Retract { target, .. } => {
                // A retraction changes the tasks its target changed.
                let tasks = earlier
                    .get(target.0)
                    .map(|one| one.tasks.clone())
                    .unwrap_or_default();
                retract(&mut graph, &earlier, *target).map_err(|why| (place, why))?;
                tasks
            }
            _ => {
                apply(&mut graph, &entry.change).map_err(|why| (place, why))?;
                entry.change.tasks()
            }
        };
        earlier.push(Earlier {
            writer: entry.writer.clone(),
            before,
            tasks,
        });
    }
    Ok(graph)
}
