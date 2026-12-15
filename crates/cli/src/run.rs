// SPDX-License-Identifier: LicenseRef-Proprietary
//! Running one command against a store: steps 8 and 9 of `CLI-order`, and
//! everything a run prints about tasks (`specs/02-cli.md`,
//! sections 2.1, 2.4, and 2.5; `specs/01-domain.md`, section 2.1).
//!
//! # How things print
//!
//! - A **task number** prints in digits, as [`TaskId::number`] gives it.
//! - A **state** prints as `requested`, `countered`, `promised`,
//!   `reported-done`, `accepted`, `declined`, `withdrawn`, `released`, or
//!   `lapsed`.
//! - A **doer**, a **requester**, and a **caller** each print as `person`,
//!   or as the character's name.
//! - A **mark** prints as `check`, `larger-task`, or `person`.
//! - A **kind of link** prints as `part-of` or `waits-on`.
//! - A **move** prints as its subcommand: `promise`, `decline`, `release`,
//!   `withdraw`, `accept`, `reject`, `counter`, or `done`. A
//!   [`Change::Counter`] is `counter`, a [`Change::ReportDone`] is `done`,
//!   and a [`Change::Make`] is the name of its move, with
//!   [`thread_flow_domain::commitment::Move::ReportDone`] as `done`.
//! - A **text** (a task's text, an offer, a result) and a **name** (a
//!   doer's, a requester's, a caller's) print on one line, in the output
//!   and in every message: a backslash as `\\`; a line break, a tab, and a
//!   carriage return as a backslash and the letter `n`, `t`, or `r`; and
//!   every other control character ([`char::is_control`]) as `\u{1b}`,
//!   with its own code between the braces in hexadecimal, in lower case
//!   and with no zeros in front, so U+0000 is `\u{0}` and U+007F is
//!   `\u{7f}`.
//! - A **path** and a **reason** (PATH and REASON in the store's messages)
//!   print each control character in the same way, and a backslash as
//!   itself.
//!
//! # The messages of a refused change
//!
//! Each is the whole error message, without `thread-flow: ` in front.
//!
//! - **No such task.** In a graph with tasks:
//!   `there is no task 9; the tasks are 0 to 8`, where 8 is the largest
//!   number the graph has, so `0 to 0` with one task. In a graph with none:
//!   `there is no task 9; the store has no task yet, and add WHAT makes the
//!   first`.
//! - **A doer's move from another caller** (`CLI-who`):
//!   `task 1 is haiku's to promise, and this run is as person; next --doer
//!   person lists the tasks that are yours`, with the doer, the move, and
//!   the caller twice.
//! - **A move, a counter, or a report that does not apply**, on a task that
//!   has not ended: `task 1 is promised, so promise does not apply; ` and
//!   then the sentence for the task's state:
//!   - `from requested the doer may promise, decline or counter, and the
//!     requester may withdraw`
//!   - `from countered the requester may accept or withdraw`
//!   - `from promised the doer may done or release, and the requester may
//!     withdraw`
//!   - `from reported-done the requester may accept or reject`
//! - **A move, a counter, or a report on a task that has ended:**
//!   `task 1 is accepted, and no move applies to a task that has ended`.
//! - **A link from a task to itself:** `task 2 cannot wait on itself`, or
//!   `task 2 cannot be part of itself`.
//! - **A link the graph already has:** `task 2 already waits-on task 1`, or
//!   `task 2 already part-of task 0`.
//! - **A second larger task:** `task 2 is already part of task 0, and a
//!   task is part of one larger task`, where 0 is the larger task that task
//!   2 has.
//! - **A link that would close a cycle:**
//!   `task 1 waits-on 2 would close a cycle`, or
//!   `task 1 part-of 2 would close a cycle`.
//! - **A plain move that is a counter** ([`Refused::NoTerms`]), which only a
//!   stored entry can hold: `task 3 cannot take a counter as a plain move`.
//! - **A plain move that is a report**, a [`Change::Make`] whose move is
//!   [`thread_flow_domain::commitment::Move::ReportDone`]:
//!   `task 3 cannot take a report as a plain move`. This file refuses it
//!   itself, wherever it would apply a change, a stored entry's or the
//!   command's own, because [`thread_flow_domain::entry::apply`] lets it through. A task
//!   the graph does not have comes before this reason, and so does
//!   `CLI-who` for the command's own change.
//! - **A hand-over that is not allowed** ([`Refused::NotFree`]), which only
//!   a stored entry can hold: `task 3 is promised, so hand over does not
//!   apply; a task goes to another doer only while it is requested,
//!   declined, released or lapsed`.

use std::collections::HashMap;
use std::io;
use std::time::SystemTime;

use crate::command::Command;
use thread_flow_domain::commitment::{Move, NotAllowed, Party, State};
use thread_flow_domain::derived;
use thread_flow_domain::entry::{Change, Entry, Refused, Writer, apply};
use thread_flow_domain::graph::{BadEdge, Edge, Graph, TaskId};
use thread_flow_domain::task::{Doer, DoneWhen, NotFree};
use thread_flow_domain::usage::{ModelCall, Usage};
use thread_flow_ports::Store;

/// What a run that worked prints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Printed {
    /// The output, for standard output: its lines joined by `\n`, with no
    /// line break after the last, and empty when there is no line.
    pub output: String,
    /// The note, for standard error, without `thread-flow: ` in front; none
    /// when the run has nothing to tell.
    pub note: Option<String>,
}

/// Why a run did not do what its command asked. Each holds the whole error
/// message, without `thread-flow: ` in front.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failed {
    /// The tasks' rules refused the command, at step 9 of `CLI-order`.
    Refused(String),
    /// The store failed, at step 8 of `CLI-order` or while adding the entry.
    Store(String),
}

impl Failed {
    /// The exit status: 1 for [`Failed::Refused`], 3 for [`Failed::Store`].
    #[must_use]
    pub fn status(&self) -> u8 {
        match self {
            Failed::Refused(_) => 1,
            Failed::Store(_) => 3,
        }
    }

    /// The error message it holds.
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Failed::Refused(text) | Failed::Store(text) => text.as_str(),
        }
    }
}

/// The failure of a store that did not open: [`Failed::Store`] with
/// `the store at PATH did not open: REASON; tell the person`, where REASON
/// is `why` as its `Display` prints it. PATH and REASON print as this
/// file's head says for a path and a reason, so the message is one line.
#[must_use]
pub fn did_not_open(path: &str, why: &io::Error) -> Failed {
    Failed::Store(format!(
        "the store at {} did not open: {}; tell the person",
        escape(path, false),
        escape(&why.to_string(), false)
    ))
}

/// Runs one command, and gives what to print.
///
/// **Step 8, the graph.** It asks the store for its entries exactly once
/// ([`Store::entries`]). A store that fails there is [`Failed::Store`] with
/// `the store failed: REASON; tell the person`, where REASON is the error as
/// its `Display` prints it, printed as a reason. It then builds the graph: starting from a graph
/// with no task, it applies each entry's change in order
/// ([`thread_flow_domain::entry::apply`]). A change that does not apply is
/// [`Failed::Store`] with `entry 12 of the store does not apply: REASON; no
/// run can work until someone repairs the store; tell the person`. The
/// entry's number is its place in the store, counted from 0. REASON is the
/// message this file's head gives that refusal, for the graph as it stood
/// before that entry, up to and without its first `;`, or all of it when it
/// has none.
///
/// **Step 9, a [`Command::Write`].** The first of these that holds decides:
///
/// 1. The change names a task the graph does not have: [`Failed::Refused`]
///    with the message for no such task. A link names the task it runs from
///    first. An add names no task.
/// 2. The change is a doer's move, and the caller's name is not the name of
///    the task's doer, byte for byte: [`Failed::Refused`] with the message
///    of `CLI-who`. The doer's moves are a [`Change::Make`] by
///    [`thread_flow_domain::commitment::Party::Performer`], a [`Change::Counter`], and a
///    [`Change::ReportDone`]. Every other change may come from any caller.
/// 3. The change does not apply to the graph: [`Failed::Refused`] with that
///    refusal's message.
///
/// A refused change asks the store for nothing more. A change that applies
/// is added to the store as exactly one entry ([`Store::append`]), with
/// `caller` as its writer, `now` as its time, and the change. A store that
/// fails there is [`Failed::Store`] with
/// `the store failed: REASON; tell the person`. The output is then one line
/// and there is no note:
///
/// - for an add, `task 7: requested`, with the new task's number;
/// - for a move, a counter, or a report, `task 3: promised`, with the
///   task's new state;
/// - for a link, `task 2: part-of 0` or `task 2: waits-on 1`.
///
/// **[`Command::Show`]** adds nothing to the store. A task the graph does
/// not have is [`Failed::Refused`] with the message for no such task. The
/// output has these lines, in this order, and there is no note:
///
/// ```text
/// task 2: TEXT
/// state: reported-done
/// doer: sonnet
/// requester: person
/// done when: person
/// level: 1
/// ready: yes
/// offer: TEXT
/// result: TEXT
/// part of 0: TEXT
/// waits on 1, accepted, result: TEXT
/// waits on 4, requested, what: TEXT
/// has part 5, requested, what: TEXT
/// has part 6, accepted, result: TEXT
/// ```
///
/// The requester is the writer of the entry whose add made the task. The
/// level is [`thread_flow_domain::derived::level`], and `ready` is `yes` or `no` by
/// [`thread_flow_domain::derived::ready`]. The `offer` line is there only while the
/// state is `countered`, with the offer's text. The `result` line is there
/// only when the task has a result. A `part of` line stands for each larger
/// task up to the top, the nearest first, with that task's number and text.
/// A `waits on` line stands for each task this one waits on, in the order
/// linked, with that task's number, its state, and then `result: ` and its
/// result when it has one, or else `what: ` and its text. A `has part` line
/// stands for each task that is part of this one, in the order linked, in
/// the same form.
///
/// **[`Command::Next`]** adds nothing to the store. Its lines are the ready
/// tasks in the order of [`thread_flow_domain::derived::by_priority`], each as
/// `3 promised haiku: TEXT`: the number, the state, the doer, a colon, and
/// the text. With a doer, only that doer's tasks count. The output holds the
/// first `limit` lines. The note is:
///
/// - `no task is ready` when there is no line and no doer was given;
/// - `no task is ready for haiku` when there is no line and a doer was
///   given, with that doer;
/// - `4 more tasks are ready; --limit 24 shows them all` when the lines are
///   more than the limit and 1,000 at most, with the count left out and then
///   the count of every line;
/// - `201 more tasks are ready; the largest --limit is 1000` when the lines
///   are more than the limit and more than 1,000, with the count left out;
/// - none in every other case.
pub fn run(
    command: &Command,
    caller: &Writer,
    now: SystemTime,
    store: &mut dyn Store,
) -> Result<Printed, Failed> {
    let entries = store.entries().map_err(|why| store_failed(&why))?;
    let built = build(&entries)?;
    match command {
        Command::Write(change) => write_change(built, change, caller, now, store),
        Command::Show(id) => Ok(Printed {
            output: show_lines(&built, *id)?,
            note: None,
        }),
        Command::Next { doer, limit } => Ok(next_lines(&built, doer.as_ref(), *limit)),
        Command::Usage => {
            let calls = store
                .calls(SystemTime::UNIX_EPOCH)
                .map_err(|why| store_failed(&why))?;
            Ok(Printed {
                output: usage_lines(&calls, &built, now),
                note: None,
            })
        }
    }
}

/// The graph the entries build, and the writer of each task's add.
struct Built {
    graph: Graph,
    requesters: HashMap<TaskId, Writer>,
}

/// Builds the graph from the entries in order, or says which entry does not apply.
fn build(entries: &[Entry]) -> Result<Built, Failed> {
    let mut graph = Graph::new();
    let mut requesters = HashMap::new();
    for (place, entry) in entries.iter().enumerate() {
        if let Err(reason) = try_apply(&mut graph, &entry.change) {
            return Err(Failed::Store(format!(
                "entry {place} of the store does not apply: {}; no run can work until someone repairs the store; tell the person",
                first_clause(&reason)
            )));
        }
        if matches!(entry.change, Change::Add { .. } | Change::Draft { .. })
            && let Some(id) = graph.ids().last().copied()
        {
            requesters.insert(id, entry.writer.clone());
        }
    }
    Ok(Built { graph, requesters })
}

/// Runs a write: the caller's checks, then the change, then the entry it adds.
fn write_change(
    built: Built,
    change: &Change,
    caller: &Writer,
    now: SystemTime,
    store: &mut dyn Store,
) -> Result<Printed, Failed> {
    let Built { mut graph, .. } = built;
    check_caller(&graph, change, caller)?;
    let added = graph.ids().len();
    try_apply(&mut graph, change).map_err(Failed::Refused)?;
    let entry = Entry {
        writer: caller.clone(),
        at: now,
        change: change.clone(),
    };
    store.append(&entry).map_err(|why| store_failed(&why))?;
    Ok(Printed {
        output: written_line(&graph, change, added),
        note: None,
    })
}

/// The checks of steps 1 and 2 of a write: the task exists, and a doer's move comes from the doer.
fn check_caller(graph: &Graph, change: &Change, caller: &Writer) -> Result<(), Failed> {
    let Some(id) = named(change) else {
        return Ok(());
    };
    let Some(task) = graph.task(id) else {
        return Err(Failed::Refused(no_such_task(graph, id)));
    };
    match doer_verb(change) {
        Some(verb) if doer_name(task.doer()) != writer_name(caller) => {
            Err(Failed::Refused(who_refusal(id, task.doer(), verb, caller)))
        }
        _ => Ok(()),
    }
}

/// The one line a change prints once it is in the store.
fn written_line(graph: &Graph, change: &Change, added: usize) -> String {
    match change {
        Change::Add { .. } => format!("task {added}: requested"),
        Change::Link { from, kind, to } => format!(
            "task {}: {} {}",
            from.number(),
            edge_word(*kind),
            to.number()
        ),
        _ => named(change)
            .map(|id| format!("task {}: {}", id.number(), state_text(graph, id)))
            .unwrap_or_default(),
    }
}

/// The message of a change the graph refused, for the graph as it stood.
fn refusal_text(graph: &Graph, change: &Change, why: Refused) -> String {
    match (why, change) {
        (Refused::Unknown(id), _) => no_such_task(graph, id),
        (Refused::Edge(bad), Change::Link { from, kind, to }) => {
            edge_refusal(graph, *from, *kind, *to, bad)
        }
        (
            Refused::Move(not),
            Change::Make { task, .. }
            | Change::Counter { task, .. }
            | Change::ReportDone { task, .. },
        ) => move_refusal(*task, not),
        (Refused::NoTerms, Change::Make { task, .. }) => {
            format!(
                "task {} cannot take a counter as a plain move",
                task.number()
            )
        }
        (Refused::NotFree(not), Change::GiveTo { task, .. }) => not_free_refusal(*task, not),
        (Refused::NotDraft(not), Change::Retitle { task, .. }) => format!(
            "task {} is {}, so it keeps its title; only a draft is retitled",
            task.number(),
            state_name(not.state)
        ),
        _ => String::new(),
    }
}

/// The message for a link the graph refused.
fn edge_refusal(graph: &Graph, from: TaskId, kind: Edge, to: TaskId, bad: BadEdge) -> String {
    let (f, t, word) = (from.number(), to.number(), edge_word(kind));
    match bad {
        BadEdge::Unknown(id) => no_such_task(graph, id),
        BadEdge::Itself => match kind {
            Edge::PartOf => format!("task {f} cannot be part of itself"),
            Edge::WaitsOn => format!("task {f} cannot wait on itself"),
        },
        BadEdge::Twice => format!("task {f} already {word} task {t}"),
        BadEdge::SecondLarger => {
            let up = graph.larger(from).unwrap_or(from).number();
            format!("task {f} is already part of task {up}, and a task is part of one larger task")
        }
        BadEdge::Cycle => format!("task {f} {word} {t} would close a cycle"),
    }
}

/// The message for a move the commitment refused.
fn move_refusal(task: TaskId, not: NotAllowed) -> String {
    let (n, state) = (task.number(), state_name(not.from));
    if not.from.is_ended() {
        return format!("task {n} is {state}, and no move applies to a task that has ended");
    }
    let verb = move_word(not.mv);
    format!(
        "task {n} is {state}, so {verb} does not apply; {}",
        from_sentence(not.from)
    )
}

/// The message for a hand-over the task's state does not allow.
fn not_free_refusal(task: TaskId, not: NotFree) -> String {
    let (n, state) = (task.number(), state_name(not.state));
    format!(
        "task {n} is {state}, so hand over does not apply; a task goes to another doer only while it is requested, declined, released or lapsed"
    )
}

/// Who may move a commitment that stands at `state`, as the message says it.
fn from_sentence(state: State) -> &'static str {
    match state {
        State::Requested => {
            "from requested the doer may promise, decline or counter, and the requester may withdraw"
        }
        State::Countered => "from countered the requester may accept or withdraw",
        State::Promised => {
            "from promised the doer may done or release, and the requester may withdraw"
        }
        State::ReportedDone => "from reported-done the requester may accept or reject",
        _ => "",
    }
}

/// The message for a task the graph does not have.
fn no_such_task(graph: &Graph, id: TaskId) -> String {
    let count = graph.ids().len();
    let n = id.number();
    if count == 0 {
        format!("there is no task {n}; the store has no task yet, and add WHAT makes the first")
    } else {
        format!("there is no task {n}; the tasks are 0 to {}", count - 1)
    }
}

/// The message for a doer's move made by another caller.
fn who_refusal(id: TaskId, doer: &Doer, verb: &str, caller: &Writer) -> String {
    let (d, c) = (doer_name(doer), writer_name(caller));
    format!(
        "task {} is {d}'s to {verb}, and this run is as {c}; next --doer {c} lists the tasks that are yours",
        id.number()
    )
}

/// The task a change names: a link names the task it runs from, and an add names none.
fn named(change: &Change) -> Option<TaskId> {
    if matches!(change, Change::Add { .. } | Change::Draft { .. }) {
        return None;
    }
    if let Change::Link { from, .. } = change {
        return Some(*from);
    }
    other_task(change)
}

/// The task of a change that names one in its own field, and none for an add or a link.
fn other_task(change: &Change) -> Option<TaskId> {
    if change.is_assignment() {
        return None;
    }
    match change {
        Change::Spend { task, .. }
        | Change::Scripts { task, .. }
        | Change::OwnPriority { task, .. }
        | Change::SortAs { task, .. }
        | Change::GiveTo { task, .. }
        | Change::Lapse { task }
        | Change::ReportDone { task, .. }
        | Change::Counter { task, .. }
        | Change::Make { task, .. }
        | Change::Brief { task, .. }
        | Change::Needs { task, .. }
        | Change::Drop { task }
        | Change::Retitle { task, .. }
        | Change::Practice { task, .. } => Some(*task),
        Change::Add { .. } | Change::Draft { .. } | Change::Link { .. } => None,
        // An assignment change is no task change, and the early return above
        // already took it.
        _ => None,
    }
}

/// The verb a doer's move prints as, or none when the change is not a doer's move.
fn doer_verb(change: &Change) -> Option<&'static str> {
    match change {
        Change::Make {
            by: Party::Performer,
            mv,
            ..
        } => Some(move_word(*mv)),
        Change::Counter { .. } => Some("counter"),
        Change::ReportDone { .. } => Some("done"),
        _ => None,
    }
}

/// The lines `show` prints for one task, joined by line breaks.
fn show_lines(built: &Built, id: TaskId) -> Result<String, Failed> {
    let graph = &built.graph;
    let Some(task) = graph.task(id) else {
        return Err(Failed::Refused(no_such_task(graph, id)));
    };
    let ready = if derived::ready(graph, id) {
        "yes"
    } else {
        "no"
    };
    let mut lines = vec![
        format!("task {}: {}", id.number(), one_line(task.what().as_str())),
        format!("state: {}", state_name(task.commitment().state())),
        format!("doer: {}", doer_name(task.doer())),
        format!("requester: {}", requester(built, id)),
        format!("done when: {}", mark_name(task.done_when())),
        format!("level: {}", derived::level(graph, id).unwrap_or(0)),
        format!("ready: {ready}"),
    ];
    if let Some(offer) = task.commitment().offer() {
        lines.push(format!("offer: {}", one_line(offer.what.as_str())));
    }
    if let Some(result) = task.result() {
        lines.push(format!("result: {}", one_line(result.as_str())));
    }
    lines.extend(larger_lines(graph, id));
    lines.extend(
        graph
            .waits_on(id)
            .into_iter()
            .map(|other| linked_line(graph, "waits on", other)),
    );
    lines.extend(
        graph
            .parts(id)
            .into_iter()
            .map(|part| linked_line(graph, "has part", part)),
    );
    Ok(lines.join("\n"))
}

/// The name of the writer who added task `id`, or none for a task the graph lacks.
fn requester(built: &Built, id: TaskId) -> String {
    built
        .requesters
        .get(&id)
        .map(writer_name)
        .unwrap_or_default()
}

/// The `part of` lines of task `id`, nearest first, up to the top.
fn larger_lines(graph: &Graph, id: TaskId) -> Vec<String> {
    let mut lines = Vec::new();
    let mut up = graph.larger(id);
    while let Some(at) = up {
        lines.push(format!("part of {}: {}", at.number(), text_of(graph, at)));
        up = graph.larger(at);
    }
    lines
}

/// A `waits on` or `has part` line: the task's number, its state, and its result or its text.
fn linked_line(graph: &Graph, head: &str, other: TaskId) -> String {
    let tail = match graph.task(other).and_then(|t| t.result()) {
        Some(result) => format!("result: {}", one_line(result.as_str())),
        None => format!("what: {}", text_of(graph, other)),
    };
    format!(
        "{head} {}, {}, {tail}",
        other.number(),
        state_text(graph, other)
    )
}

/// The lines and note `next` prints, for the doer given or every doer.
fn next_lines(built: &Built, doer: Option<&Doer>, limit: usize) -> Printed {
    let graph = &built.graph;
    let lines: Vec<String> = derived::by_priority(graph)
        .into_iter()
        .filter_map(|id| {
            let task = graph
                .task(id)
                .filter(|t| doer.is_none_or(|d| t.doer() == d))?;
            Some(format!(
                "{} {} {}: {}",
                id.number(),
                state_name(task.commitment().state()),
                doer_name(task.doer()),
                one_line(task.what().as_str())
            ))
        })
        .collect();
    let total = lines.len();
    let note = if total == 0 {
        Some(match doer {
            None => "no task is ready".to_string(),
            Some(d) => format!("no task is ready for {}", doer_name(d)),
        })
    } else if total > limit {
        let left = total - limit;
        if total > 1000 {
            Some(format!(
                "{left} more tasks are ready; the largest --limit is 1000"
            ))
        } else {
            Some(format!(
                "{left} more tasks are ready; --limit {total} shows them all"
            ))
        }
    } else {
        None
    };
    let output = lines.into_iter().take(limit).collect::<Vec<_>>().join("\n");
    Printed { output, note }
}

/// The text of task `id` on one line, or none for a task the graph lacks.
fn text_of(graph: &Graph, id: TaskId) -> String {
    graph
        .task(id)
        .map(|t| one_line(t.what().as_str()))
        .unwrap_or_default()
}

/// The name of task `id`'s state, or none for a task the graph lacks.
fn state_text(graph: &Graph, id: TaskId) -> &'static str {
    graph
        .task(id)
        .map_or("", |t| state_name(t.commitment().state()))
}

/// A text or a name on one line, with its backslashes doubled.
fn one_line(text: &str) -> String {
    escape(text, true)
}

/// Each character of `text` as it prints: a control character by its escape, and
/// a backslash doubled only when `double` says so.
fn escape(text: &str, double: bool) -> String {
    text.chars().map(|ch| escape_char(ch, double)).collect()
}

/// One character as it prints on one line.
fn escape_char(ch: char, double: bool) -> String {
    match ch {
        '\\' if double => String::from("\\\\"),
        '\n' => String::from("\\n"),
        '\t' => String::from("\\t"),
        '\r' => String::from("\\r"),
        _ if ch.is_control() => format!("\\u{{{:x}}}", u32::from(ch)),
        _ => ch.to_string(),
    }
}

/// The store failed for `why`: the message, with the reason printed as a reason.
fn store_failed(why: &io::Error) -> Failed {
    Failed::Store(format!(
        "the store failed: {}; tell the person",
        escape(&why.to_string(), false)
    ))
}

/// Applies a change, or says why not: a plain report is refused first, and the graph
/// is left as it was.
fn try_apply(graph: &mut Graph, change: &Change) -> Result<(), String> {
    if let Some(reason) = plain_report_refusal(graph, change) {
        return Err(reason);
    }
    apply(graph, change).map_err(|why| refusal_text(graph, change, why))
}

/// The message for a plain move that is a report, on a task the graph has; none otherwise.
fn plain_report_refusal(graph: &Graph, change: &Change) -> Option<String> {
    match change {
        Change::Make {
            task,
            mv: Move::ReportDone,
            ..
        } if graph.task(*task).is_some() => Some(format!(
            "task {} cannot take a report as a plain move",
            task.number()
        )),
        _ => None,
    }
}

/// The part of a message before its first `;`, or all of it when it has none.
fn first_clause(text: &str) -> &str {
    text.split_once(';').map_or(text, |(head, _)| head)
}

/// A state's name as it prints.
fn state_name(state: State) -> &'static str {
    match state {
        State::Draft => "draft",
        State::Requested => "requested",
        State::Countered => "countered",
        State::Promised => "promised",
        State::ReportedDone => "reported-done",
        State::Accepted => "accepted",
        State::Declined => "declined",
        State::Withdrawn => "withdrawn",
        State::Released => "released",
        State::Lapsed => "lapsed",
    }
}

/// A move's name, as its subcommand prints.
fn move_word(mv: Move) -> &'static str {
    match mv {
        Move::Promise => "promise",
        Move::Decline => "decline",
        Move::Counter => "counter",
        Move::Withdraw => "withdraw",
        Move::Release => "release",
        Move::ReportDone => "done",
        Move::Accept => "accept",
        Move::Reject => "reject",
        Move::Ask => "ask",
    }
}

/// A kind of link's name, as it prints.
fn edge_word(kind: Edge) -> &'static str {
    match kind {
        Edge::PartOf => "part-of",
        Edge::WaitsOn => "waits-on",
    }
}

/// A mark's name, as it prints.
fn mark_name(mark: DoneWhen) -> &'static str {
    match mark {
        DoneWhen::Check => "check",
        DoneWhen::LargerTask => "larger-task",
        DoneWhen::Person => "person",
    }
}

/// A doer's name as it prints: `person`, or the character's name.
fn doer_name(doer: &Doer) -> String {
    match doer {
        Doer::Person => String::from("person"),
        Doer::Character { model } => one_line(model),
        Doer::Nobody => String::from("nobody"),
    }
}

/// A writer's name as it prints: `person`, or the character's name.
fn writer_name(writer: &Writer) -> String {
    match writer {
        Writer::Person => String::from("person"),
        Writer::Character(name) => one_line(name),
    }
}

/// What `usage` prints: one line for each key with today's, this week's, and
/// this month's cost; one for each character's month; one for each card's own
/// cost with its parts; or `nothing was spent` when no model request was
/// recorded.
fn usage_lines(calls: &[ModelCall], built: &Built, now: SystemTime) -> String {
    let spend = thread_flow_domain::spend::of(calls, now);
    if spend.is_empty() {
        return String::from("nothing was spent");
    }
    let mut lines: Vec<String> = spend
        .keys
        .iter()
        .map(|key| {
            format!(
                "{} today: {}, this week: {}, this month: {}",
                key.key,
                dollars(&key.today),
                dollars(&key.week),
                dollars(&key.month)
            )
        })
        .collect();
    lines.extend(
        spend
            .characters
            .iter()
            .map(|one| format!("character {} this month: {}", one.name, dollars(&one.month))),
    );
    lines.extend(built.graph.ids().into_iter().filter_map(|id| {
        let spent = derived::cost(&built.graph, calls, id);
        (spent.requests > 0).then(|| {
            format!(
                "card {}: {}, {} requests",
                id.number(),
                dollars(&spent),
                spent.requests
            )
        })
    }));
    lines.join("\n")
}

/// Money for a person: four places below a dollar, where most model work
/// costs, and two at a dollar or more. `about` marks a cost that rests on a
/// list price, and a count follows when some requests have no price.
fn dollars(usage: &Usage) -> String {
    #[allow(
        clippy::cast_precision_loss,
        reason = "a display of six decimal places, where a large amount's cents do not matter"
    )]
    let usd = usage.cost.micros() as f64 / 1_000_000.0;
    let places = if usd >= 1.0 { 2 } else { 4 };
    let shown = format!("${usd:.places$}");
    let mut words = if usage.estimated.micros() > 0 {
        format!("about {shown}")
    } else {
        shown
    };
    if usage.unpriced > 0 {
        words = format!("{words}, {} with no price", usage.unpriced);
    }
    words
}
