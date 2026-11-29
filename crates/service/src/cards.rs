// SPDX-License-Identifier: LicenseRef-Proprietary
//! Cards: the tasks as the screens show them, and the person's moves on them.
//! A card is one task. Every read replays the store
//! (`TASK-when`), and every write is checked against the graph before its
//! entry is added (`TASK-refused`).

use crate::sessions::rfc3339;
use std::time::SystemTime;
use thread_flow_domain::assignment::{AssignmentLedger, WaitKind};
use thread_flow_domain::commitment::{Move, Party, State, Terms, What};
use thread_flow_domain::derived::{by_priority, cost, ready, waiting};
use thread_flow_domain::entry::{Change, Entry, Writer, apply, replay};
use thread_flow_domain::graph::{Edge, Graph, TaskId};
use thread_flow_domain::needs::{Need, asked, need, needs};
use thread_flow_domain::scripts::{BadScript, Script, ScriptKind, Scripts};
use thread_flow_domain::task::{Doer, DoneWhen, Needs};
use thread_flow_domain::usage::Usage;
use thread_flow_ports::Store;
use thread_flow_ports::{DoerId, DoerInfo, PartDraft};
use thread_flow_protocol::{
    Action, AttentionKind, AttentionRow, AttentionView, CardLink, CardRow, CardView,
    CharacterSpend, CostView, DoerChoice, DraftView, ErrorKind, Failed, Fault, GateOutcome,
    GateView, HistoryKind, HistoryLine, KeySpend, LIMITS, ListView, LogLine, MergeView, NewView,
    OutsideView, Owed, Proposal, Readiness, Reporting, RunState, ScriptKindName, ScriptView,
    SpendView, StateName, Status, StatusRow, StatusView, WaitName, WaitView, Who, failed,
};

/// The tasks as they stand, built from every entry the store holds now.
#[derive(Debug)]
pub struct Board {
    /// The graph.
    pub graph: Graph,
    /// Who asked for each task, by number.
    pub asked: Vec<Writer>,
    /// When each task was added, by number.
    pub added: Vec<SystemTime>,
    /// Every entry the store holds, in order.
    pub entries: Vec<Entry>,
    /// Every card's current assignment, built from the entries alone
    /// (`ASG-derived`).
    pub assignments: AssignmentLedger,
}

fn broken(text: &str) -> Failed {
    failed(ErrorKind::BrokenStore, text)
}

/// Replays the store (`TASK-replay`).
///
/// # Errors
///
/// [`ErrorKind::BrokenStore`] when the store cannot be read, or holds an
/// entry that does not apply.
pub fn load(store: &dyn Store) -> Result<Board, Failed> {
    let entries = store.entries().map_err(|err| broken(&err.to_string()))?;
    let graph =
        replay(&entries).map_err(|(at, _)| broken(&format!("entry {at} does not apply")))?;
    let assignments = AssignmentLedger::replay(&entries)
        .map_err(|(at, _)| broken(&format!("entry {at} does not apply")))?;
    let added = entries
        .iter()
        .filter(|e| matches!(e.change, Change::Add { .. } | Change::Draft { .. }))
        .map(|e| e.at)
        .collect();
    Ok(Board {
        graph,
        asked: asked(&entries),
        added,
        entries,
        assignments,
    })
}

/// A task's state, in the protocol's words.
#[must_use]
pub fn state_name(state: State) -> StateName {
    match state {
        State::Draft => StateName::Draft,
        State::Requested => StateName::Requested,
        State::Countered => StateName::Countered,
        State::Promised => StateName::Promised,
        State::ReportedDone => StateName::ReportedDone,
        State::Accepted => StateName::Accepted,
        State::Declined => StateName::Declined,
        State::Withdrawn => StateName::Withdrawn,
        State::Released => StateName::Released,
        State::Lapsed => StateName::Lapsed,
    }
}

fn who_does(doer: &Doer) -> Who {
    match doer {
        Doer::Person => Who::Person,
        Doer::Character { model } => Who::Character {
            name: model.clone(),
        },
        Doer::Nobody => Who::Nobody,
    }
}

fn who_wrote(writer: Option<&Writer>) -> Who {
    match writer {
        Some(Writer::Character(name)) => Who::Character { name: name.clone() },
        Some(Writer::Person) | None => Who::Person,
    }
}

fn readiness(graph: &Graph, id: TaskId) -> Readiness {
    match graph.task(id) {
        Some(task) if task.commitment().state().is_ended() => Readiness::Ended,
        _ if ready(graph, id) => Readiness::Ready,
        _ => Readiness::Waits,
    }
}

fn owed_of(need: Need) -> Owed {
    match need {
        Need::Answer => Owed::Answer,
        Need::Accept => Owed::YesToWork,
        Need::Counter => Owed::YesToTerms,
        Need::Wait => Owed::Wait,
    }
}

fn link(graph: &Graph, id: TaskId) -> Option<CardLink> {
    graph.task(id).map(|task| CardLink {
        number: id.number(),
        what: task.what().as_str().to_owned(),
        state: state_name(task.commitment().state()),
    })
}

/// The side the person holds for a move, and the move, in the task model's
/// words.
fn as_move(action: Action) -> (Party, Move) {
    match action {
        Action::Promise => (Party::Performer, Move::Promise),
        Action::Decline => (Party::Performer, Move::Decline),
        Action::Release => (Party::Performer, Move::Release),
        Action::Withdraw => (Party::Requester, Move::Withdraw),
        Action::Accept => (Party::Requester, Move::Accept),
        Action::Reject => (Party::Requester, Move::Reject),
    }
}

/// A card the person asked for and did, reported and not yet accepted: the
/// person's own yes ends it, so whatever waits on it can start.
fn is_own_report(board: &Board, id: TaskId) -> bool {
    let asked_it = usize::try_from(id.number())
        .ok()
        .and_then(|at| board.asked.get(at));
    board.graph.task(id).is_some_and(|task| {
        task.commitment().state() == State::ReportedDone
            && task.doer() == &Doer::Person
            && asked_it == Some(&Writer::Person)
    })
}

/// The order the screens show the moves in.
const ACTIONS: [Action; 6] = [
    Action::Accept,
    Action::Reject,
    Action::Promise,
    Action::Decline,
    Action::Release,
    Action::Withdraw,
];

/// The moves the person may make on a task now: the moves `TASK-moves` allows
/// from its state, for each side the person holds.
#[must_use]
pub fn actions(board: &Board, id: TaskId) -> Vec<Action> {
    let Some(task) = board.graph.task(id) else {
        return Vec::new();
    };
    let state = task.commitment().state();
    let asked_it = usize::try_from(id.number())
        .ok()
        .and_then(|at| board.asked.get(at));
    ACTIONS
        .into_iter()
        .filter(|&action| {
            let (side, mv) = as_move(action);
            let holds = match side {
                Party::Performer => task.doer() == &Doer::Person,
                Party::Requester => asked_it == Some(&Writer::Person),
            };
            holds && state.after(side, mv).is_ok()
        })
        .collect()
}

/// The list: cards with a question from a character first, then what else needs
/// the person, then the rest that can start, then the rest that waits; ended
/// cards are counted and never shown. `run` says what the character is doing on a
/// card.
#[must_use]
pub fn list(board: &Board, run: &dyn Fn(TaskId) -> RunState, now: SystemTime) -> ListView {
    let graph = &board.graph;
    let mut order: Vec<(TaskId, Option<Owed>)> = Vec::new();
    let live: Vec<TaskId> = graph
        .ids()
        .into_iter()
        .filter(|&id| readiness(graph, id) != Readiness::Ended)
        .collect();
    for &id in &live {
        if run(id) == RunState::Asks {
            order.push((id, Some(Owed::YesToAction)));
        }
    }
    let rest = needs(graph, &board.asked, &board.assignments, now)
        .into_iter()
        .map(|(id, need)| (id, Some(owed_of(need))))
        .chain(
            by_priority(graph)
                .into_iter()
                .filter(|&id| is_own_report(board, id))
                .map(|id| (id, Some(Owed::YesToWork))),
        )
        .chain(by_priority(graph).into_iter().map(|id| (id, None)))
        .chain(live.iter().map(|&id| (id, None)));
    for (id, owed) in rest {
        if !order.iter().any(|&(seen, _)| seen == id) {
            order.push((id, owed));
        }
    }
    let total = order.len();
    let mut queued: u64 = 0;
    let cards = order
        .into_iter()
        .take(LIMITS.rows)
        .filter_map(|(id, owed)| {
            let task = graph.task(id)?;
            let state = run(id);
            let ahead = (state == RunState::Queued).then_some(queued);
            if state == RunState::Queued {
                queued = queued.saturating_add(1);
            }
            Some(CardRow {
                number: id.number(),
                what: task.what().as_str().to_owned(),
                state: state_name(task.commitment().state()),
                doer: who_does(task.doer()),
                owed,
                ready: readiness(graph, id),
                waiting: waiting(graph, id) as u64,
                run: state,
                queued_ahead: ahead,
            })
        })
        .collect();
    ListView {
        cards,
        more: total.saturating_sub(LIMITS.rows) as u64,
        ended: graph.ids().len().saturating_sub(live.len()) as u64,
        advice: thread_flow_protocol::AdviceView::default(),
        attention: AttentionView::default(),
    }
}

/// The largest card `id` belongs to, or `id` itself when it belongs to none.
/// A group is the whole of one fan-out, so the rail can say how many things
/// want the person under a single card.
fn largest(graph: &Graph, id: TaskId) -> TaskId {
    let mut top = id;
    while let Some(up) = graph.larger(top) {
        top = up;
    }
    top
}

/// What wants the person now, the thing to deal with first first: the
/// characters' questions, the work to check, the terms to answer, and the
/// person's own work. The core stores none of this; it
/// builds every row from the graph and the runs each time the view is asked
/// for.
///
/// A row ranks by kind, then by how many cards answering it frees, then by the
/// card's number, so the order holds still between two builds of the same
/// state.
#[must_use]
pub fn attention(
    board: &Board,
    run: &dyn Fn(TaskId) -> RunState,
    asks: &dyn Fn(u64) -> Vec<Proposal>,
    asked: &dyn Fn(u64) -> Option<String>,
    failed: &dyn Fn(u64) -> Option<String>,
    now: SystemTime,
) -> AttentionView {
    let graph = &board.graph;
    let mut rows: Vec<AttentionRow> = Vec::new();
    let mut working: u64 = 0;
    for id in graph.ids() {
        if graph.task(id).is_none() {
            continue;
        }
        if readiness(graph, id) == Readiness::Ended {
            // A try that failed ended the card, and the person is the one who
            // decides what happens to the work now.
            if let Some(text) = failed(id.number()) {
                rows.push(AttentionRow {
                    kind: AttentionKind::Failed,
                    card: id.number(),
                    what: graph
                        .task(id)
                        .map(|task| task.what().as_str().to_owned())
                        .unwrap_or_default(),
                    ask: None,
                    tool: None,
                    summary: Some(text),
                    unblocks: 0,
                    group: largest(graph, id).number(),
                });
            }
            continue;
        }
        let Some(what) = graph.task(id).map(|task| task.what().as_str().to_owned()) else {
            continue;
        };
        if run(id) == RunState::Working {
            working = working.saturating_add(1);
        }
        let unblocks = waiting(graph, id) as u64;
        let group = largest(graph, id).number();
        if let Some(question) = asked(id.number()) {
            rows.push(AttentionRow {
                kind: AttentionKind::Question,
                card: id.number(),
                what: what.clone(),
                ask: None,
                tool: None,
                summary: Some(question),
                unblocks,
                group,
            });
        }
        if run(id) == RunState::Asks {
            for ask in asks(id.number()) {
                rows.push(AttentionRow {
                    kind: AttentionKind::YesToAction,
                    card: id.number(),
                    what: what.clone(),
                    ask: Some(ask.ask),
                    tool: Some(ask.tool),
                    summary: Some(ask.summary),
                    unblocks,
                    group,
                });
            }
            continue;
        }
        let Some(need) = need(graph, &board.asked, &board.assignments, now, id) else {
            continue;
        };
        let kind = match need {
            Need::Accept => AttentionKind::YesToWork,
            Need::Counter => AttentionKind::YesToTerms,
            Need::Answer => AttentionKind::DoTheWork,
            Need::Wait => AttentionKind::Wait,
        };
        rows.push(AttentionRow {
            kind,
            card: id.number(),
            what,
            ask: None,
            tool: None,
            summary: None,
            unblocks,
            group,
        });
    }
    rows.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then(b.unblocks.cmp(&a.unblocks))
            .then(a.card.cmp(&b.card))
    });
    let total = rows.len();
    rows.truncate(LIMITS.attention_rows);
    AttentionView {
        rows,
        working,
        more: total.saturating_sub(LIMITS.attention_rows) as u64,
    }
}

/// What the core knows about a card's character, for the card's view.
#[derive(Clone, Debug, Default)]
pub struct Session {
    /// What the character is doing, when not idle.
    pub run: Option<RunState>,
    /// The actions waiting for the person.
    pub proposals: Vec<Proposal>,
    /// The end of the session's log.
    pub log: Vec<LogLine>,
    /// How many earlier lines the log leaves out.
    pub log_more: u64,
    /// Whether a model is explaining the card now.
    pub explaining: bool,
    /// The card maker's side, for a card in draft; any other card shows none.
    pub draft: Option<DraftView>,
    /// The question the card's character stopped on, when it asked one.
    pub asked: Option<String>,
    /// Whether the card waits for a reply from outside.
    pub waiting: bool,
    /// The last outside fact the card saw (`OUT-view`).
    pub last_event: Option<OutsideView>,
}

/// The doer events: what the doer did, or what happened to the doer.
fn is_doer_event(kind: &HistoryKind) -> bool {
    matches!(
        kind,
        HistoryKind::Declined
            | HistoryKind::Released
            | HistoryKind::HandedOver { .. }
            | HistoryKind::Dropped
            | HistoryKind::Lapsed
    )
}

/// The gate's last result for `card`, from the entries alone (`GATE-run`).
fn gate_of(entries: &[Entry], card: u64) -> Option<GateView> {
    entries.iter().rev().find_map(|entry| match &entry.change {
        Change::Gate {
            card: about,
            folder,
            sha,
            outcome,
            log_tail,
        } if about.number() == card => Some(GateView {
            folder: folder.clone(),
            sha: sha.clone(),
            outcome: if outcome.is_green() {
                GateOutcome::Green
            } else {
                GateOutcome::Red
            },
            log_tail: log_tail.clone(),
        }),
        _ => None,
    })
}

/// The merge that landed `card`'s sha, from the entries alone
/// (`MERGE-once`).
fn merge_of(entries: &[Entry], card: u64) -> Option<MergeView> {
    entries.iter().rev().find_map(|entry| match &entry.change {
        Change::Merge {
            card: about,
            folder,
            branch,
            sha,
        } if about.number() == card => Some(MergeView {
            folder: folder.clone(),
            branch: branch.clone(),
            sha: sha.clone(),
        }),
        _ => None,
    })
}

/// What an entry did, as a kind, with the cards it is about. `state` is the
/// task's state before the entry, which tells accepting terms from accepting
/// work. A move that is no entry of a store (a counter as a bare move) is
/// `None`.
fn kind_of(change: &Change, state: Option<State>) -> Option<(Vec<u64>, HistoryKind)> {
    let one = |task: &TaskId, kind| Some((vec![task.number()], kind));
    if change.is_assignment() {
        return None;
    }
    match change {
        Change::Add { .. } => Some((Vec::new(), HistoryKind::Added)),
        // A finding is the core's own record about the card; the card's log
        // already carries the fault in its own line, so the history says
        // nothing twice.
        Change::Finding { .. } => None,
        Change::Draft { .. } => Some((Vec::new(), HistoryKind::Drafted)),
        Change::Link { from, kind, to } => Some((
            vec![from.number(), to.number()],
            HistoryKind::Linked {
                other: 0,
                uses: *kind == Edge::WaitsOn,
            },
        )),
        Change::Make { task, mv, .. } => {
            let kind = match mv {
                Move::Promise => HistoryKind::Promised,
                Move::Decline => HistoryKind::Declined,
                Move::Counter => return None,
                Move::Withdraw => HistoryKind::Withdrawn,
                Move::Release => HistoryKind::Released,
                Move::ReportDone => HistoryKind::ReportedDone {
                    result: String::new(),
                },
                Move::Accept if state == Some(State::Countered) => HistoryKind::AcceptedTerms,
                Move::Accept => HistoryKind::Accepted,
                Move::Reject => HistoryKind::Rejected,
                Move::Ask => HistoryKind::Asked,
            };
            one(task, kind)
        }
        Change::Counter { task, offer } => one(
            task,
            HistoryKind::Countered {
                offer: offer.what.as_str().to_owned(),
            },
        ),
        Change::ReportDone { task, result } => one(
            task,
            HistoryKind::ReportedDone {
                result: result.as_str().to_owned(),
            },
        ),
        Change::Lapse { task } => one(task, HistoryKind::Lapsed),
        Change::GiveTo { task, doer } => one(
            task,
            HistoryKind::HandedOver {
                doer: who_does(doer),
            },
        ),
        Change::SortAs { task, .. } => one(task, HistoryKind::Sorted),
        Change::OwnPriority { task, priority } => one(
            task,
            HistoryKind::Priority {
                priority: *priority,
            },
        ),
        Change::Spend { task, ms } => one(task, HistoryKind::Spent { ms: *ms }),
        // A request's use counts in the card's cost, not its history.
        Change::Use { .. } => None,
        Change::Brief { task, .. } => one(task, HistoryKind::Brief),
        Change::Needs { task, .. } => one(task, HistoryKind::Needs),
        Change::Drop { task } => one(task, HistoryKind::Dropped),
        Change::Scripts { task, .. } => one(task, HistoryKind::Scripts),
        Change::Retitle { task, .. } => one(task, HistoryKind::Retitled),
        // The practice and routine version a card records is metadata about
        // the card, not a change the person reads in its history.
        Change::Practice { .. } => None,
        // An assignment change is the assignment ledger's, and the early return
        // above already took it.
        _ => None,
    }
}

/// Every entry about one card, oldest first, as lines: the newest `most` of
/// them, and the count of earlier ones left out. The entries are replayed in
/// order, so each entry knows its card's number and state; an entry that does
/// not apply ends the replay (the board's own load refuses such a store).
#[must_use]
pub fn history(entries: &[Entry], number: u64, most: usize) -> (Vec<HistoryLine>, u64) {
    let mut graph = Graph::new();
    let mut lines = Vec::new();
    for entry in entries {
        let state = match &entry.change {
            Change::Make { task, .. } => graph.task(*task).map(|t| t.commitment().state()),
            _ => None,
        };
        let fresh = graph.ids().len() as u64;
        if apply(&mut graph, &entry.change).is_err() {
            break;
        }
        let Some((about, mut event)) = kind_of(&entry.change, state) else {
            continue;
        };
        let mine = match &entry.change {
            Change::Add { .. } | Change::Draft { .. } => fresh == number,
            Change::Link { .. } => {
                if let [from, to] = about[..] {
                    if let HistoryKind::Linked { other, uses } = &mut event {
                        *other = if from == number { to } else { from };
                        *uses = *uses && from == number;
                    }
                    from == number || to == number
                } else {
                    false
                }
            }
            _ => about.first() == Some(&number),
        };
        if !mine {
            continue;
        }
        if let (HistoryKind::ReportedDone { result }, Change::Make { task, .. }) =
            (&mut event, &entry.change)
        {
            *result = graph
                .task(*task)
                .and_then(|t| t.result())
                .map(|r| r.as_str().to_owned())
                .unwrap_or_default();
        }
        lines.push(HistoryLine {
            at: rfc3339(entry.at),
            who: who_wrote(Some(&entry.writer)),
            doer_event: is_doer_event(&event),
            event,
        });
    }
    let more = lines.len().saturating_sub(most);
    (lines.split_off(more), more as u64)
}

/// One card, opened.
///
/// # Errors
///
/// [`ErrorKind::NoSuchCard`] when the graph has no such task.
pub fn card(
    board: &Board,
    number: u64,
    session: Session,
    now: SystemTime,
) -> Result<CardView, Failed> {
    let graph = &board.graph;
    let id = TaskId::numbered(number);
    let task = graph
        .task(id)
        .ok_or_else(|| failed(ErrorKind::NoSuchCard, &number.to_string()))?;
    let at = usize::try_from(number).ok();
    let mut lineage = Vec::new();
    let mut over = graph.larger(id);
    while let Some(larger) = over {
        lineage.extend(graph.task(larger).map(|t| t.what().as_str().to_owned()));
        over = graph.larger(larger);
    }
    let owed = if session.proposals.is_empty() {
        needs(graph, &board.asked, &board.assignments, now)
            .into_iter()
            .find(|&(t, _)| t == id)
            .map(|(_, need)| owed_of(need))
            .or_else(|| is_own_report(board, id).then_some(Owed::YesToWork))
    } else {
        Some(Owed::YesToAction)
    };
    let (history, history_more) = history(&board.entries, number, LIMITS.log_lines);
    let state = task.commitment().state();
    let reporting = if task.doer() == &Doer::Person
        && matches!(state, State::Requested | State::Promised)
        && ready(graph, id)
    {
        Reporting::Result
    } else {
        Reporting::None
    };
    let parts = graph
        .parts(id)
        .into_iter()
        .filter_map(|part| {
            let task = graph.task(part)?;
            Some(CardLink {
                number: part.number(),
                what: task.what().as_str().to_owned(),
                state: state_name(task.commitment().state()),
            })
        })
        .collect();
    Ok(CardView {
        attention: AttentionView::default(),
        parts,
        asked: session.asked,
        waiting: session.waiting,
        number,
        what: task.what().as_str().to_owned(),
        state: state_name(state),
        doer: who_does(task.doer()),
        requester: who_wrote(at.and_then(|at| board.asked.get(at))),
        result: task.result().map(|r| r.as_str().to_owned()),
        offer: task
            .commitment()
            .offer()
            .map(|o| o.what.as_str().to_owned()),
        added: at
            .and_then(|at| board.added.get(at))
            .map(|&t| rfc3339(t))
            .unwrap_or_default(),
        lineage,
        waits_on: graph
            .waits_on(id)
            .into_iter()
            .filter_map(|t| link(graph, t))
            .collect(),
        waited_by: graph
            .waiting_on(id)
            .into_iter()
            .filter_map(|t| link(graph, t))
            .collect(),
        owed,
        ready: readiness(graph, id),
        actions: actions(board, id),
        reporting,
        run: session.run.unwrap_or(RunState::Idle),
        proposals: session.proposals,
        scripts: scripts_of(task.scripts()),
        log: session.log,
        log_more: session.log_more,
        explaining: session.explaining,
        history,
        history_more,
        brief: task.brief().to_owned(),
        needs: task.needs().to_vec(),
        branch: None,
        head: None,
        gate: gate_of(&board.entries, number),
        merge: merge_of(&board.entries, number),
        wait: status_wait(board, id),
        last_event: session.last_event.clone(),
        event: session.last_event,
        evidence: task.evidence().map(|one| one.as_str().to_owned()),
        draft: session.draft.filter(|_| state == State::Draft),
        cost: Some(cost(graph, id))
            .filter(|spent| spent.requests > 0)
            .map(|spent| cost_view(&spent)),
    })
}

/// The new-card form: every card that has not ended may be waited on, the
/// first [`thread_flow_protocol::Limits::rows`] of them.
#[must_use]
pub fn new_view(board: &Board, character: RunState) -> NewView {
    let graph = &board.graph;
    NewView {
        attention: AttentionView::default(),
        text_bytes: LIMITS.text_bytes as u64,
        candidates: graph
            .ids()
            .into_iter()
            .filter(|&id| readiness(graph, id) != Readiness::Ended)
            .filter_map(|id| link(graph, id))
            .take(LIMITS.rows)
            .collect(),
        waits_on_most: LIMITS.waits_on as u64,
        character,
    }
}

fn what(text: &str) -> Result<What, Failed> {
    What::new(text).map_err(|err| failed(ErrorKind::BadText, &err.to_string()))
}

/// Checks one change against the graph, then adds its entry (`TASK-refused`).
/// The graph is left as the store now stands.
///
/// # Errors
///
/// [`ErrorKind::Refused`] when the change does not apply, and nothing is
/// written; [`ErrorKind::BrokenStore`] when the store refuses the entry.
pub fn write(
    store: &mut dyn Store,
    graph: &mut Graph,
    writer: Writer,
    at: SystemTime,
    change: Change,
) -> Result<(), Failed> {
    let mut next = graph.clone();
    apply(&mut next, &change)
        .map_err(|refused| failed(ErrorKind::Refused, &format!("{refused:?}")))?;
    store
        .append(&Entry { writer, at, change })
        .map_err(|err| broken(&err.to_string()))?;
    *graph = next;
    Ok(())
}

/// Writes a card that tries again what another card tried, as the same work
/// for the same doer with its brief and its needs, part of the same larger
/// card. The failed card stays as the record of its try.
///
/// # Errors
///
/// [`ErrorKind::BadText`] for a text `TASK-terms` refuses, and
/// [`ErrorKind::BrokenStore`] when the store fails.
pub fn add_like(
    store: &mut dyn Store,
    now: SystemTime,
    what_text: &str,
    doer: Doer,
    brief: &str,
    needs: &[String],
    parent: Option<TaskId>,
) -> Result<u64, Failed> {
    let mut board = load(store)?;
    let id = TaskId::numbered(board.graph.ids().len() as u64);
    let add = Change::Add {
        terms: Terms {
            what: what(what_text)?,
            by: None,
        },
        done_when: DoneWhen::Person,
        doer,
    };
    write(store, &mut board.graph, Writer::Person, now, add)?;
    if !brief.is_empty() {
        let change = Change::Brief {
            task: id,
            brief: brief.to_owned(),
        };
        write(store, &mut board.graph, Writer::Person, now, change)?;
    }
    if !needs.is_empty() {
        let needs = Needs::new(needs.to_vec()).map_err(|bad| failed(ErrorKind::BadText, &bad.0))?;
        let change = Change::Needs { task: id, needs };
        write(store, &mut board.graph, Writer::Person, now, change)?;
    }
    if let Some(larger) = parent {
        let link = Change::Link {
            from: id,
            kind: Edge::PartOf,
            to: larger,
        };
        write(store, &mut board.graph, Writer::Person, now, link)?;
    }
    Ok(id.number())
}

/// Leaves a card for later: it takes the person's own priority, one below the
/// lowest any card holds, so it orders after every card that has one
/// (`C-pass-keys`). A card that already sits last keeps its place.
///
/// # Errors
///
/// [`ErrorKind::NoSuchCard`] when the graph has no such card, and
/// [`ErrorKind::BrokenStore`] when the store fails.
pub fn later(store: &mut dyn Store, now: SystemTime, card: u64) -> Result<(), Failed> {
    let mut board = load(store)?;
    let id = TaskId::numbered(card);
    if board.graph.task(id).is_none() {
        return Err(failed(ErrorKind::NoSuchCard, &card.to_string()));
    }
    // A priority at or above zero comes first and one below zero last, so the
    // lowest that matters is zero's own.
    let lowest = board
        .graph
        .ids()
        .into_iter()
        .filter_map(|at| board.graph.task(at)?.own_priority())
        .min()
        .unwrap_or(0)
        .min(0);
    let change = Change::OwnPriority {
        task: id,
        priority: Some(lowest.saturating_sub(1)),
    };
    write(store, &mut board.graph, Writer::Person, now, change)
}

/// Writes the parts of a fan-out under `parent`, in the order given: one add
/// for each part, its brief and its needs, its `part of` edge, and a `waits
/// on` edge to each part it waits for.
///
/// A part's doer is the character its name matches, or nobody when the part
/// names none, so a part without a doer waits for a person to give it one.
///
/// # Errors
///
/// [`ErrorKind::BrokenStore`] when a write fails; the store keeps what it
/// wrote before it failed.
pub fn fan_out(
    store: &mut dyn Store,
    now: SystemTime,
    parent: TaskId,
    parts: &[PartDraft],
    doers: &[DoerInfo],
) -> Result<Vec<u64>, Failed> {
    let mut board = load(store)?;
    let mut made: Vec<TaskId> = Vec::with_capacity(parts.len());
    for part in parts {
        let id = TaskId::numbered(board.graph.ids().len() as u64);
        let doer = part
            .doer
            .as_ref()
            .and_then(|name| {
                doers.iter().find(
                    |info| matches!(&info.who, DoerId::Character { name: n, .. } if n == name),
                )
            })
            .map_or(Doer::Nobody, |info| info.who.task_doer());
        let add = Change::Add {
            terms: Terms {
                what: what(&part.what)?,
                by: None,
            },
            done_when: DoneWhen::Person,
            doer,
        };
        write(store, &mut board.graph, Writer::Person, now, add)?;
        if !part.brief.is_empty() {
            let brief = Change::Brief {
                task: id,
                brief: part.brief.clone(),
            };
            write(store, &mut board.graph, Writer::Person, now, brief)?;
        }
        if !part.needs.is_empty() {
            let needs =
                Needs::new(part.needs.clone()).map_err(|bad| failed(ErrorKind::BadText, &bad.0))?;
            let change = Change::Needs { task: id, needs };
            write(store, &mut board.graph, Writer::Person, now, change)?;
        }
        let part_of = Change::Link {
            from: id,
            kind: Edge::PartOf,
            to: parent,
        };
        write(store, &mut board.graph, Writer::Person, now, part_of)?;
        for &waits in &part.waits_on {
            let Some(&needed) = made.get(waits as usize) else {
                continue;
            };
            let link = Change::Link {
                from: id,
                kind: Edge::WaitsOn,
                to: needed,
            };
            write(store, &mut board.graph, Writer::Person, now, link)?;
        }
        made.push(id);
    }
    Ok(made.into_iter().map(TaskId::number).collect())
}

/// Starts a new card: one add, then one link for each card it waits on. The
/// person asks for it, and the person's yes checks it. Returns its number.
///
/// # Errors
///
/// [`ErrorKind::BadText`] for a text `TASK-terms` refuses;
/// [`ErrorKind::NoSuchCard`] when a card to wait on does not exist, and then
/// nothing is written; [`ErrorKind::BrokenStore`] when the store fails.
pub fn add(
    store: &mut dyn Store,
    now: SystemTime,
    text: &str,
    doer: DoerChoice,
    character: &str,
    waits_on: &[u64],
) -> Result<u64, Failed> {
    let mut board = load(store)?;
    let terms = Terms {
        what: what(text)?,
        by: None,
    };
    for &needed in waits_on {
        if board.graph.task(TaskId::numbered(needed)).is_none() {
            return Err(failed(ErrorKind::NoSuchCard, &needed.to_string()));
        }
    }
    let doer = match doer {
        DoerChoice::Person => Doer::Person,
        DoerChoice::Character => Doer::Character {
            model: character.to_owned(),
        },
    };
    let id = TaskId::numbered(board.graph.ids().len() as u64);
    let add = Change::Add {
        terms,
        done_when: DoneWhen::Person,
        doer,
    };
    write(store, &mut board.graph, Writer::Person, now, add)?;
    let mut linked = Vec::new();
    for &needed in waits_on {
        if !linked.contains(&needed) {
            linked.push(needed);
            let link = Change::Link {
                from: id,
                kind: Edge::WaitsOn,
                to: TaskId::numbered(needed),
            };
            write(store, &mut board.graph, Writer::Person, now, link)?;
        }
    }
    Ok(id.number())
}

/// Starts a new card as a draft: its title is the first line of
/// `text`, its doer nobody, and the person wrote it. Returns its number.
///
/// # Errors
///
/// [`ErrorKind::BadText`] when `text` holds nothing to make a title of;
/// [`ErrorKind::BrokenStore`] when the store fails.
pub fn draft(store: &mut dyn Store, now: SystemTime, text: &str) -> Result<u64, Failed> {
    let mut board = load(store)?;
    let terms = Terms {
        what: what(&crate::drafts::title_of(text))?,
        by: None,
    };
    let id = TaskId::numbered(board.graph.ids().len() as u64);
    let change = Change::Draft {
        terms,
        done_when: DoneWhen::Person,
        doer: Doer::Nobody,
        evidence: None,
        author: None,
    };
    write(store, &mut board.graph, Writer::Person, now, change)?;
    Ok(id.number())
}

/// Makes one of the person's moves on a card.
///
/// # Errors
///
/// [`ErrorKind::NoSuchCard`]; [`ErrorKind::Refused`] when the person does
/// not hold that side of the card, or `TASK-moves` refuses the move, and
/// then nothing is written; [`ErrorKind::BrokenStore`].
pub fn act(
    store: &mut dyn Store,
    now: SystemTime,
    number: u64,
    action: Action,
) -> Result<(), Failed> {
    let mut board = load(store)?;
    let id = TaskId::numbered(number);
    if board.graph.task(id).is_none() {
        return Err(failed(ErrorKind::NoSuchCard, &number.to_string()));
    }
    if !actions(&board, id).contains(&action) {
        return Err(failed(
            ErrorKind::Refused,
            "the card does not allow that move now",
        ));
    }
    let (by, mv) = as_move(action);
    write(
        store,
        &mut board.graph,
        Writer::Person,
        now,
        Change::Make { task: id, by, mv },
    )
}

/// Reports the person's own work on a card as done. A card still at
/// requested is promised first, so the report is one intent and two entries.
///
/// # Errors
///
/// [`ErrorKind::NoSuchCard`]; [`ErrorKind::BadText`]; [`ErrorKind::Refused`]
/// when the person does not do the card or its state does not allow a
/// report; [`ErrorKind::BrokenStore`].
pub fn report(
    store: &mut dyn Store,
    now: SystemTime,
    number: u64,
    result: &str,
) -> Result<(), Failed> {
    let mut board = load(store)?;
    let id = TaskId::numbered(number);
    let task = board
        .graph
        .task(id)
        .ok_or_else(|| failed(ErrorKind::NoSuchCard, &number.to_string()))?;
    if task.doer() != &Doer::Person {
        return Err(failed(
            ErrorKind::Refused,
            "the person does not do this card",
        ));
    }
    if !ready(&board.graph, id) {
        return Err(failed(
            ErrorKind::Refused,
            "the card waits on another, or has ended",
        ));
    }
    let result = what(result)?;
    if task.commitment().state() == State::Requested {
        let promise = Change::Make {
            task: id,
            by: Party::Performer,
            mv: Move::Promise,
        };
        write(store, &mut board.graph, Writer::Person, now, promise)?;
    }
    write(
        store,
        &mut board.graph,
        Writer::Person,
        now,
        Change::ReportDone { task: id, result },
    )
}

/// A task's scripts, as the card shows them.
#[must_use]
pub fn scripts_of(scripts: &Scripts) -> Vec<ScriptView> {
    scripts
        .all()
        .iter()
        .map(|script| ScriptView {
            name: script.name().to_owned(),
            kind: match script.kind() {
                ScriptKind::Local => ScriptKindName::Local,
                ScriptKind::Build => ScriptKindName::Build,
            },
            words: script.words().to_vec(),
        })
        .collect()
}

/// The scripts the card shows, as the task model holds them.
///
/// # Errors
///
/// [`ErrorKind::BadText`] with the reason, for a script or a list that
/// `TASK-scripts` refuses.
pub fn scripts_from(views: &[ScriptView]) -> Result<Scripts, Failed> {
    let bad = |why: BadScript| failed(ErrorKind::BadText, &why.to_string());
    let scripts = views
        .iter()
        .map(|view| {
            let kind = match view.kind {
                ScriptKindName::Local => ScriptKind::Local,
                ScriptKindName::Build => ScriptKind::Build,
            };
            Script::new(&view.name, kind, view.words.clone())
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(bad)?;
    Scripts::new(scripts).map_err(bad)
}

/// Puts `scripts` in place of a card's scripts, as the person's entry.
///
/// # Errors
///
/// [`ErrorKind::NoSuchCard`], or the store's failure.
pub fn set_scripts(
    store: &mut dyn Store,
    now: SystemTime,
    number: u64,
    scripts: Scripts,
) -> Result<(), Failed> {
    let mut board = load(store)?;
    let id = TaskId::numbered(number);
    if board.graph.task(id).is_none() {
        return Err(failed(ErrorKind::NoSuchCard, &number.to_string()));
    }
    write(
        store,
        &mut board.graph,
        Writer::Person,
        now,
        Change::Scripts { task: id, scripts },
    )
}

/// The scripts of the newest card before `number` that has any: what a new
/// card starts with.
#[must_use]
pub fn latest_scripts(board: &Board, number: u64) -> Option<Scripts> {
    (0..number).rev().find_map(|n| {
        let scripts = board.graph.task(TaskId::numbered(n))?.scripts();
        (!scripts.is_empty()).then(|| scripts.clone())
    })
}

/// The one wait a card is in, as a card or status view shows it.
#[must_use]
pub fn wait_view(board: &Board, id: TaskId) -> Option<WaitView> {
    status_wait(board, id)
}

/// Where a card stands, in one word. `run` says what the character is doing on
/// it; `failed` whether its last run ended in a failure.
fn status_wait(board: &Board, id: TaskId) -> Option<WaitView> {
    let wait = board.assignments.wait(id)?;
    Some(WaitView {
        on: match wait.on().kind() {
            WaitKind::Work => WaitName::Work,
            WaitKind::Person => WaitName::Person,
            WaitKind::World => WaitName::World,
        },
        what: wait.on().name().to_owned(),
        since: rfc3339(wait.since()),
        deadline: wait.deadline().map(rfc3339),
    })
}

fn status_of(
    board: &Board,
    id: TaskId,
    run: &dyn Fn(TaskId) -> RunState,
    failed: &dyn Fn(TaskId) -> bool,
    now: SystemTime,
) -> Option<Status> {
    let graph = &board.graph;
    let task = graph.task(id)?;
    Some(match task.commitment().state() {
        State::Accepted => Status::Finished,
        State::Withdrawn => Status::Withdrawn,
        State::Released if failed(id) => Status::Failed,
        State::Released | State::Declined | State::Lapsed => Status::Stopped,
        State::Draft => Status::Draft,
        _ if task.doer() == &Doer::Nobody => Status::NoDoer,
        _ => match run(id) {
            RunState::Working => Status::Working,
            RunState::Asks => Status::NeedsYou,
            RunState::Queued => Status::Queued,
            RunState::NoModel | RunState::HostDown => Status::Stalled,
            RunState::Idle => {
                let owed = needs(graph, &board.asked, &board.assignments, now)
                    .iter()
                    .any(|&(at, _)| at == id)
                    || is_own_report(board, id);
                let own_work = task.doer() == &Doer::Person && ready(graph, id);
                if owed || own_work {
                    Status::NeedsYou
                } else {
                    Status::Waiting
                }
            }
        },
    })
}

/// Where a status sorts: what needs the person first, the ended last.
fn rank(status: Status) -> u8 {
    match status {
        Status::Draft | Status::NeedsYou => 0,
        Status::NoDoer => 4,
        Status::Working => 1,
        Status::Queued => 2,
        Status::Stalled => 3,
        Status::Failed => 4,
        Status::Waiting => 5,
        Status::Finished | Status::Stopped | Status::Withdrawn => 6,
    }
}

/// Every card with its status: the open ones by rank, then in the order
/// they were added; the ended ones newest first. `faults` are shown as given.
#[must_use]
pub fn status(
    board: &Board,
    run: &dyn Fn(TaskId) -> RunState,
    failed: &dyn Fn(TaskId) -> bool,
    faults: Vec<Fault>,
    now: SystemTime,
) -> StatusView {
    let graph = &board.graph;
    let mut rows: Vec<StatusRow> = graph
        .ids()
        .into_iter()
        .filter_map(|id| {
            let task = graph.task(id)?;
            Some(StatusRow {
                number: id.number(),
                what: task.what().as_str().to_owned(),
                status: status_of(board, id, run, failed, now)?,
                doer: who_does(task.doer()),
                wait: status_wait(board, id),
                gate: gate_of(&board.entries, id.number()),
                merge: merge_of(&board.entries, id.number()),
            })
        })
        .collect();
    rows.sort_by_key(|row| {
        let ended = rank(row.status) == 6;
        let order = if ended {
            u64::MAX.saturating_sub(row.number)
        } else {
            row.number
        };
        (rank(row.status), order)
    });
    let more = rows.len().saturating_sub(LIMITS.rows) as u64;
    rows.truncate(LIMITS.rows);
    StatusView {
        attention: AttentionView::default(),
        cards: rows,
        more,
        faults,
        spend: spend(&board.entries, now),
    }
}

/// A total of requests, as the screens show it.
fn cost_view(usage: &Usage) -> CostView {
    CostView {
        requests: usage.requests,
        micro_usd: usage.cost.micros(),
        estimated_micro_usd: usage.estimated.micros(),
        unpriced: usage.unpriced,
        input_tokens: usage.input_tokens,
        output_tokens: usage.output_tokens,
    }
}

/// What the models cost, for the status screen,
/// from the sum the command-line program reads too.
#[must_use]
pub fn spend(entries: &[Entry], now: SystemTime) -> SpendView {
    let spend = thread_flow_domain::spend::of(entries, now);
    SpendView {
        keys: spend
            .keys
            .into_iter()
            .map(|key| KeySpend {
                key: key.key,
                today: cost_view(&key.today),
                week: cost_view(&key.week),
                month: cost_view(&key.month),
            })
            .collect(),
        characters: spend
            .characters
            .into_iter()
            .map(|one| CharacterSpend {
                name: one.name,
                month: cost_view(&one.month),
            })
            .collect(),
    }
}
