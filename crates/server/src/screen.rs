// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the screen shows: from the task graph and the place the person is
//! at, the main view, the list at the side, and where each move leads. It
//! draws nothing; `src/page.rs` draws it. A *swipe* in this
//! file is one of the four moves by direction; the four arrow keys make
//! them for now.

use std::collections::BTreeSet;
use std::ops::Range;
use std::time::SystemTime;

use thread_flow_domain::assignment::AssignmentLedger;
use thread_flow_domain::commitment::State;
use thread_flow_domain::derived::{by_priority, ready};
use thread_flow_domain::entry::Writer;
use thread_flow_domain::graph::{Graph, TaskId};
use thread_flow_domain::needs::{Need, need, needs, shown};
use thread_flow_domain::task::{Doer, Task};

/// The largest count of lines in [`Screen::then`].
pub const THEN_MOST: usize = 5;

/// The largest count of lines in [`Screen::working`].
pub const WORKING_MOST: usize = 8;

/// The person's answer to a task.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Decision {
    /// Accept the work, or take the terms offered.
    Yes,
    /// Ask for a refinement of the work.
    No,
    /// The person's own words, for a question.
    Answer,
}

/// The place the person is at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum At {
    /// Nowhere yet: the screen picks the place.
    Start,
    /// In the pass, on one task that needs the person.
    Pass {
        /// The task.
        task: TaskId,
        /// The answer the person gave and has not yet confirmed by going on.
        pending: Option<Decision>,
    },
    /// In the levels, on one task.
    Levels {
        /// The task.
        task: TaskId,
    },
}

/// What a swipe does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Go to another place; nothing is written.
    Go(At),
    /// Write the person's answer to `task`, then go to `then`.
    Write {
        /// The task answered.
        task: TaskId,
        /// The answer.
        decision: Decision,
        /// The place to go to after writing.
        then: At,
    },
}

/// One swipe's move: the word the page shows for it, and what it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    /// The word, such as `Accept`.
    pub label: &'static str,
    /// What the move does.
    pub step: Step,
}

/// The move for each of the four swipes, named by the way the fingers go.
/// `None` where a swipe does nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moves {
    /// Fingers moving up.
    pub up: Option<Move>,
    /// Fingers moving down.
    pub down: Option<Move>,
    /// Fingers moving left.
    pub left: Option<Move>,
    /// Fingers moving right.
    pub right: Option<Move>,
    /// Enter, in a box for the person's words: sending the words.
    pub send: Option<Move>,
}

/// One task in the pass, with what the person needs to deal with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    /// The task.
    pub task: TaskId,
    /// Its what.
    pub what: String,
    /// What the person owes it.
    pub need: Need,
    /// Who does it: `you` for the person, else the character's model name.
    pub doer: String,
    /// For [`Need::Accept`], the task's result, when it has one. For
    /// [`Need::Counter`], the what of the terms offered
    /// ([`thread_flow_domain::commitment::Commitment::offer`]). For [`Need::Answer`],
    /// none.
    pub detail: Option<String>,
    /// The whats of the larger tasks it belongs to, from the top down, the
    /// nearest last. Empty for a task that is part of no other.
    pub path: Vec<String>,
    /// The whats of the tasks that wait on it: every task, in the order
    /// added, whose commitment has not ended and from which a path of
    /// *waits on* edges leads to this task. They are the tasks that
    /// [`thread_flow_domain::derived::waiting`] counts.
    pub waiters: Vec<String>,
}

/// One task in a list of the levels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    /// The task.
    pub task: TaskId,
    /// Its what.
    pub what: String,
    /// Where its commitment stands.
    pub state: State,
    /// Who does it, as [`Card::doer`] has it.
    pub doer: String,
    /// How many of its parts have not ended.
    pub parts: usize,
    /// What the person owes it, if anything ([`thread_flow_domain::needs::need`]).
    pub need: Option<Need>,
}

/// The short word beside a line of the list at the side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    /// The task needs the person.
    Need(Need),
    /// The task can go on, and this doer has it ([`Card::doer`]).
    Doer(String),
    /// The task cannot go on yet.
    Waits,
}

/// One line of the list at the side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// The task.
    pub task: TaskId,
    /// Its what.
    pub what: String,
    /// The word beside it.
    pub note: Note,
}

/// The main view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Main {
    /// The graph has no task.
    Empty,
    /// The pass: the task the person is on, and the tasks equally important
    /// that share the view with it.
    Pass {
        /// The tasks in the view, in the pass's order.
        cards: Vec<Card>,
        /// The place in `cards` of the task the person is on.
        current: usize,
        /// The person's answer to that task, not yet written.
        pending: Option<Decision>,
    },
    /// The levels: the task the person is on, among the tasks beside it.
    Levels {
        /// The whats of the larger tasks the list belongs to, as
        /// [`Card::path`] has them for the task the person is on.
        path: Vec<String>,
        /// The task the person is on and the tasks beside it that have not
        /// ended, the ones that need the person first.
        list: Vec<Tile>,
        /// The place in `list` of the task the person is on.
        current: usize,
        /// The parts of the task the person is on that have not ended, the
        /// ones that need the person first.
        parts: Vec<Tile>,
    },
}

/// Everything the page draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    /// The place the person is at, after the rules of [`screen`].
    pub at: At,
    /// The main view.
    pub main: Main,
    /// The first part of the list at the side: tasks that need the person
    /// and are not in the main view.
    pub then: Vec<Line>,
    /// How many more such tasks the list leaves out.
    pub then_more: usize,
    /// The second part: tasks that have not ended and need nothing from
    /// the person.
    pub working: Vec<Line>,
    /// How many more such tasks the list leaves out.
    pub working_more: usize,
    /// Where each swipe leads.
    pub moves: Moves,
}

/// What the screen shows at the place `at`. `asked` says who asked for each
/// task ([`thread_flow_domain::needs::asked`]). Below, *the needs* are
/// [`thread_flow_domain::needs::needs`] of the graph, and *the first top task* is the
/// first task added that is part of no other.
///
/// # The place
///
/// The place given is kept when it still holds, by these rules:
///
/// - [`At::Pass`] holds when its task is among the needs. Its pending
///   answer stays only where the task's need takes it: `Yes` on
///   [`Need::Accept`] and on [`Need::Counter`], `No` on [`Need::Accept`]
///   only, and `Answer` on [`Need::Answer`] only. Any other pending answer
///   becomes `None`.
/// - [`At::Levels`] holds when the graph has its task.
///
/// A place that does not hold counts as [`At::Start`]. From [`At::Start`]
/// the place is the pass on the first of the needs, with no pending answer;
/// or, when nothing needs the person, the levels on the first top task; or,
/// when the graph has no task, [`At::Start`] itself. [`Screen::at`] is the
/// place after these rules.
///
/// # The main view
///
/// - At [`At::Start`]: [`Main::Empty`].
/// - In the pass: the cards of the needs at the places
///   [`thread_flow_domain::needs::shown`] gives for the task's place, in order;
///   `current` is the task's place among those cards; `pending` is the
///   pending answer.
/// - In the levels, the person does not search. *The tasks shown* of a set of tasks are the ones whose
///   commitment has not ended, in this order: first the ones among the
///   needs, in the needs' order; then the others that can go on, in the
///   order of [`thread_flow_domain::derived::by_priority`]; then the ones that cannot,
///   in the order added.
/// - `list` holds the tasks shown of the parts of the task's larger task,
///   or, for a task that is part of no other, the tasks shown of every
///   task that is part of no other. When the task the person is on has
///   ended, it stands in `list` all the same, after every task shown.
///   `current` is the task's place in `list`. `parts` holds the tasks
///   shown of the task's own parts.
///
/// # The list at the side
///
/// - `then` holds the needs that are not among the cards, in the needs'
///   order, each with [`Note::Need`]. Outside the pass that is every one
///   of the needs.
/// - `working` holds every task whose commitment has not ended and that is
///   not among the needs: first the ones that can go on, in the order of
///   [`thread_flow_domain::derived::by_priority`], each with [`Note::Doer`]; then the
///   ones that cannot, in the order added, each with [`Note::Waits`].
/// - `then` keeps its first [`THEN_MOST`] lines and `working` its first
///   [`WORKING_MOST`]; `then_more` and `working_more` count the lines left
///   out.
///
/// # The moves
///
/// At [`At::Start`] no move does anything.
///
/// In the pass, with the task at place `i` of the needs, and with no
/// pending answer or with `Answer` pending:
///
/// - right: on [`Need::Accept`] and [`Need::Counter`], `Accept`, going to
///   the same task with `Yes` pending; on [`Need::Answer`], nothing.
/// - left: on [`Need::Accept`], `Refine`, going to the same task with `No`
///   pending; on any other need, nothing.
/// - down: going to the pass on the task at place `i + 1` with no pending
///   answer, or, from the last place, to the levels on the first top
///   task. Its word is `Next` when the task at place `i + 1` is among the
///   cards of the main view, and `Later` in every other case.
/// - send: on [`Need::Answer`], `Send`, a [`Step::Write`] of `Answer` to
///   the task, then to [`At::Start`]; on any other need, nothing.
/// - up: `Previous`, going to the pass on the task at place `i - 1` with no
///   pending answer; from the first place, nothing.
///
/// In the pass with `Yes` or `No` pending:
///
/// - send: nothing.
/// - the swipe that would give the other answer is `Take back`, going to
///   the same task with no pending answer: left when `Yes` is pending,
///   right when `No` is pending. The swipe on the pending answer's own
///   side does nothing.
/// - down: `Next`, a [`Step::Write`] of the pending answer to the task,
///   then to the pass on the task at place `i + 1` with no pending answer,
///   or, from the last place, to [`At::Start`].
/// - up: `Previous`, a [`Step::Write`] of the pending answer to the task,
///   then to the pass on the task at place `i - 1` with no pending answer;
///   from the first place, nothing.
///
/// In the levels:
///
/// - send: nothing.
/// - up: `Up`, going to the task before it in `list`; from the first,
///   nothing.
/// - down: `Down`, going to the task after it in `list`; from the last,
///   nothing.
/// - right: `Parts`, going to the first task of `parts`; with `parts`
///   empty, nothing.
/// - left: `Larger`, going to its larger task. From a task that is part of
///   no other, `Needs you`, going to the pass with no pending answer, on
///   this task when it is among the needs and else on the first of the
///   needs; when nothing needs the person, nothing.
#[must_use]
pub fn screen(graph: &Graph, asked: &[Writer], at: At) -> Screen {
    let list = needs(
        graph,
        asked,
        &AssignmentLedger::new(),
        SystemTime::UNIX_EPOCH,
    );
    let at = place(graph, &list, at);
    let range = pass_range(graph, &list, at);
    let (then, then_more) = cut(then_lines(graph, &list, &range), THEN_MOST);
    let (working, working_more) = cut(working_lines(graph, &list), WORKING_MOST);
    Screen {
        at,
        main: main_view(graph, asked, &list, at, &range),
        then,
        then_more,
        working,
        working_more,
        moves: moves(graph, &list, at),
    }
}

/// The place: the given one when it still holds, else the start's.
fn place(graph: &Graph, list: &[(TaskId, Need)], at: At) -> At {
    match at {
        At::Pass { task, pending } => match list.iter().find(|&&(t, _)| t == task) {
            Some(&(_, need)) => At::Pass {
                task,
                pending: pending.filter(|&d| keeps(need, d)),
            },
            None => start_place(graph, list),
        },
        At::Levels { task } if graph.task(task).is_some() => At::Levels { task },
        _ => start_place(graph, list),
    }
}

fn keeps(need: Need, decision: Decision) -> bool {
    matches!(
        (need, decision),
        (Need::Accept, Decision::Yes | Decision::No)
            | (Need::Counter, Decision::Yes)
            | (Need::Answer, Decision::Answer)
    )
}

fn start_place(graph: &Graph, list: &[(TaskId, Need)]) -> At {
    match list.first() {
        Some(&(task, _)) => At::Pass {
            task,
            pending: None,
        },
        None => top_place(graph),
    }
}

fn top_tasks(graph: &Graph) -> Vec<TaskId> {
    graph
        .ids()
        .into_iter()
        .filter(|&t| graph.larger(t).is_none())
        .collect()
}

fn top_place(graph: &Graph) -> At {
    top_tasks(graph)
        .first()
        .map_or(At::Start, |&task| At::Levels { task })
}

fn ids_of(list: &[(TaskId, Need)]) -> Vec<TaskId> {
    list.iter().map(|&(task, _)| task).collect()
}

/// The place of `task` in `ids`. The task is always there when this is asked.
fn index_of(ids: &[TaskId], task: TaskId) -> usize {
    ids.iter().position(|&t| t == task).unwrap_or(0)
}

/// The tasks the pass shows with the place's task, when the place is in the pass.
fn pass_range(graph: &Graph, list: &[(TaskId, Need)], at: At) -> Range<usize> {
    match at {
        At::Pass { task, .. } => shown(graph, list, index_of(&ids_of(list), task)),
        _ => 0..0,
    }
}

fn cut<T>(mut items: Vec<T>, most: usize) -> (Vec<T>, usize) {
    let more = items.len().saturating_sub(most);
    items.truncate(most);
    (items, more)
}

fn main_view(
    graph: &Graph,
    asked: &[Writer],
    list: &[(TaskId, Need)],
    at: At,
    range: &Range<usize>,
) -> Main {
    match at {
        At::Start => Main::Empty,
        At::Pass { task, pending } => Main::Pass {
            cards: list[range.clone()]
                .iter()
                .filter_map(|&(t, need)| card(graph, t, need))
                .collect(),
            current: index_of(&ids_of(list), task) - range.start,
            pending,
        },
        At::Levels { task } => {
            let sibs = siblings(graph, list, task);
            Main::Levels {
                path: path(graph, task),
                list: sibs.iter().filter_map(|&t| tile(graph, asked, t)).collect(),
                current: index_of(&sibs, task),
                parts: parts_shown(graph, list, task)
                    .into_iter()
                    .filter_map(|t| tile(graph, asked, t))
                    .collect(),
            }
        }
    }
}

/// The tasks shown among `candidates`: the ones whose commitment has not
/// ended, the ones among the needs first in the needs' order, then the
/// others that can go on in the order of [`by_priority`], then the ones that
/// cannot in the order added.
fn shown_of(graph: &Graph, list: &[(TaskId, Need)], candidates: &[TaskId]) -> Vec<TaskId> {
    let mut open_here: Vec<TaskId> = candidates
        .iter()
        .copied()
        .filter(|&t| open(graph, t))
        .collect();
    open_here.sort();
    let ids = ids_of(list);
    let needing = ids.iter().copied().filter(|t| open_here.contains(t));
    let can_go_on = by_priority(graph)
        .into_iter()
        .filter(|t| open_here.contains(t) && !ids.contains(t));
    let cannot = open_here.iter().copied().filter(|&t| !ready(graph, t));
    needing.chain(can_go_on).chain(cannot).collect()
}

/// The tasks shown of the task's own parts.
fn parts_shown(graph: &Graph, list: &[(TaskId, Need)], task: TaskId) -> Vec<TaskId> {
    shown_of(graph, list, &graph.parts(task))
}

/// The tasks a level's list holds: those shown of the larger task's parts,
/// else of the top tasks, and the task itself last when it has ended.
fn siblings(graph: &Graph, list: &[(TaskId, Need)], task: TaskId) -> Vec<TaskId> {
    let set = match graph.larger(task) {
        Some(up) => graph.parts(up),
        None => top_tasks(graph),
    };
    let mut sibs = shown_of(graph, list, &set);
    if !open(graph, task) {
        sibs.push(task);
    }
    sibs
}

fn doer_name(task: &Task) -> String {
    match task.doer() {
        Doer::Person => "you".to_owned(),
        Doer::Character { model } => model.clone(),
        Doer::Nobody => "nobody".to_owned(),
    }
}

fn whats(graph: &Graph, ids: &[TaskId]) -> Vec<String> {
    ids.iter()
        .filter_map(|&t| graph.task(t))
        .map(|task| task.what().as_str().to_owned())
        .collect()
}

/// The whats of the larger tasks of `task`, from the top down.
fn path(graph: &Graph, task: TaskId) -> Vec<String> {
    let above: Vec<TaskId> =
        std::iter::successors(graph.larger(task), |&up| graph.larger(up)).collect();
    let mut names = whats(graph, &above);
    names.reverse();
    names
}

fn detail(task: &Task, need: Need) -> Option<String> {
    match need {
        Need::Answer => None,
        Need::Accept => task.result().map(|what| what.as_str().to_owned()),
        Need::Counter => task
            .commitment()
            .offer()
            .map(|terms| terms.what.as_str().to_owned()),
        Need::Wait => None,
    }
}

/// Whether the task's commitment has not ended.
fn open(graph: &Graph, task: TaskId) -> bool {
    graph
        .task(task)
        .is_some_and(|t| !t.commitment().state().is_ended())
}

/// Every task from which a path of waits-on edges leads to `task`.
fn waiting_chain(graph: &Graph, task: TaskId) -> BTreeSet<TaskId> {
    graph
        .waiting_on(task)
        .into_iter()
        .flat_map(|next| waiting_chain(graph, next).into_iter().chain([next]))
        .collect()
}

fn card(graph: &Graph, id: TaskId, need: Need) -> Option<Card> {
    let task = graph.task(id)?;
    let waiters: Vec<TaskId> = waiting_chain(graph, id)
        .into_iter()
        .filter(|&t| open(graph, t))
        .collect();
    Some(Card {
        task: id,
        what: task.what().as_str().to_owned(),
        need,
        doer: doer_name(task),
        detail: detail(task, need),
        path: path(graph, id),
        waiters: whats(graph, &waiters),
    })
}

fn tile(graph: &Graph, asked: &[Writer], id: TaskId) -> Option<Tile> {
    let task = graph.task(id)?;
    Some(Tile {
        task: id,
        what: task.what().as_str().to_owned(),
        state: task.commitment().state(),
        doer: doer_name(task),
        parts: graph
            .parts(id)
            .into_iter()
            .filter(|&p| open(graph, p))
            .count(),
        need: need(
            graph,
            asked,
            &AssignmentLedger::new(),
            SystemTime::UNIX_EPOCH,
            id,
        ),
    })
}

fn line(graph: &Graph, id: TaskId, note: Note) -> Option<Line> {
    let task = graph.task(id)?;
    Some(Line {
        task: id,
        what: task.what().as_str().to_owned(),
        note,
    })
}

fn then_lines(graph: &Graph, list: &[(TaskId, Need)], range: &Range<usize>) -> Vec<Line> {
    list.iter()
        .enumerate()
        .filter(|(n, _)| !range.contains(n))
        .filter_map(|(_, &(task, need))| line(graph, task, Note::Need(need)))
        .collect()
}

fn working_lines(graph: &Graph, list: &[(TaskId, Need)]) -> Vec<Line> {
    let ids = ids_of(list);
    shown_of(graph, list, &graph.ids())
        .into_iter()
        .filter(|t| !ids.contains(t))
        .filter_map(|t| {
            let note = if ready(graph, t) {
                Note::Doer(doer_name(graph.task(t)?))
            } else {
                Note::Waits
            };
            line(graph, t, note)
        })
        .collect()
}

fn pass_at(task: TaskId, pending: Option<Decision>) -> At {
    At::Pass { task, pending }
}

fn go_to(label: &'static str, at: At) -> Option<Move> {
    Some(Move {
        label,
        step: Step::Go(at),
    })
}

fn write_to(label: &'static str, task: TaskId, decision: Decision, then: At) -> Option<Move> {
    Some(Move {
        label,
        step: Step::Write {
            task,
            decision,
            then,
        },
    })
}

fn moves(graph: &Graph, list: &[(TaskId, Need)], at: At) -> Moves {
    match at {
        At::Start => Moves::default(),
        At::Pass { task, pending } => pass_moves(graph, list, task, pending),
        At::Levels { task } => levels_moves(graph, list, task),
    }
}

fn pass_moves(
    graph: &Graph,
    list: &[(TaskId, Need)],
    task: TaskId,
    pending: Option<Decision>,
) -> Moves {
    let ids = ids_of(list);
    let i = index_of(&ids, task);
    let need = list[i].1;
    let before = i
        .checked_sub(1)
        .and_then(|j| ids.get(j))
        .map(|&t| pass_at(t, None));
    let after = ids.get(i + 1).map(|&t| pass_at(t, None));
    match pending {
        Some(answer @ (Decision::Yes | Decision::No)) => {
            let back = go_to("Take back", pass_at(task, None));
            let (left, right) = match answer {
                Decision::Yes => (back, None),
                _ => (None, back),
            };
            Moves {
                up: before.and_then(|at| write_to("Previous", task, answer, at)),
                down: write_to("Next", task, answer, after.unwrap_or(At::Start)),
                left,
                right,
                send: None,
            }
        }
        _ => {
            let word = if shown(graph, list, i).contains(&(i + 1)) {
                "Next"
            } else {
                "Later"
            };
            Moves {
                up: before.and_then(|at| go_to("Previous", at)),
                down: go_to(word, after.unwrap_or_else(|| top_place(graph))),
                left: if need == Need::Accept {
                    go_to("Refine", pass_at(task, Some(Decision::No)))
                } else {
                    None
                },
                right: if need == Need::Answer {
                    None
                } else {
                    go_to("Accept", pass_at(task, Some(Decision::Yes)))
                },
                send: if need == Need::Answer {
                    write_to("Send", task, Decision::Answer, At::Start)
                } else {
                    None
                },
            }
        }
    }
}

fn levels_moves(graph: &Graph, list: &[(TaskId, Need)], task: TaskId) -> Moves {
    let sibs = siblings(graph, list, task);
    let i = index_of(&sibs, task);
    Moves {
        up: i
            .checked_sub(1)
            .and_then(|j| sibs.get(j).copied())
            .and_then(|t| go_to("Up", At::Levels { task: t })),
        down: sibs
            .get(i + 1)
            .and_then(|&t| go_to("Down", At::Levels { task: t })),
        left: match graph.larger(task) {
            Some(up) => go_to("Larger", At::Levels { task: up }),
            None => needs_you(list, task),
        },
        right: parts_shown(graph, list, task)
            .first()
            .and_then(|&p| go_to("Parts", At::Levels { task: p })),
        send: None,
    }
}

/// The swipe to the pass: on this task when it needs the person, else on the first need.
fn needs_you(list: &[(TaskId, Need)], task: TaskId) -> Option<Move> {
    let first = list.first()?.0;
    let target = if list.iter().any(|&(t, _)| t == task) {
        task
    } else {
        first
    };
    go_to("Needs you", pass_at(target, None))
}
