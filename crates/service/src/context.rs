// SPDX-License-Identifier: LicenseRef-Proprietary
//! The instruction builder: what the model gets for one run and one request.
//! The rules come first, then the task, cut from the graph. Nothing here
//! carries the person's name, a key, or a device's identifier
//! (`C-ai-unlinkable`).

use crate::cards;
use crate::first::Offer;
use crate::roles::Role;
use serde_json::{Value, json};
use std::time::{Duration, SystemTime};
use thread_flow_domain::commitment::State;
use thread_flow_domain::derived::level;
use thread_flow_domain::graph::{Graph, TaskId};
use thread_flow_domain::task::{Doer, Task};
use thread_flow_ports::{DoerId, DoerInfo};
use thread_flow_protocol::{AdviceView, LIMITS, LineWriter, LogLine, cut};

/// The most bytes of context a request carries before old tool results are
/// left out.
pub const CONTEXT_BYTES: usize = 400_000;

/// The most tokens of context a request carries, counting about four bytes
/// to a token. The budget is a token count because that is what a host bills
pub const CONTEXT_TOKENS: usize = CONTEXT_BYTES / BYTES_PER_TOKEN;

/// Bytes to a token, the rough count the budget stands on.
pub const BYTES_PER_TOKEN: usize = 4;

/// The most lines one tool result keeps. A longer one keeps its first lines
/// and says how many it left out, so a model that needs more asks `read` for
/// a range.
pub const TOOL_RESULT_LINES: usize = 400;

/// The messages at the end of a context that are never cut.
pub const KEPT_LAST: usize = 4;

/// What stands in for a tool result that was left out.
pub const LEFT_OUT: &str = "[left out to save room]";

/// The rules every run starts with.
pub const RULES: &str = "\
You do one task for one person, and nothing else.
Rules, which the program checks before every step you take:
- Work only on files in the working folder.
- A step the program refuses stays refused. Do not try it another way.
- When the task, or the brief, leaves a choice that is the person's, call ask with one question and end your turn. The person's answer starts you again. Ask only when going on would guess at something a person cares about.
- When you are done, answer with the result in a few plain sentences.";

/// Where a run's model runs, as its provider's profile states it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Where {
    /// A provider on this device.
    ThisDevice,
    /// A hosted provider, by the name a person reads.
    Hosted(String),
}

/// What a run is told of its model's maker, so a small model does not
/// answer to the name its training gave it (`RUN-about-itself`).
pub const NOT_ITS_MAKER: &str = "Your model's maker and product name are not your name.";

/// What a run is told about itself, which the model cannot know and would
/// otherwise guess from its training: who it is, the character's `name` when
/// it is a character's run, its `role`'s one-line work, and where its model
/// runs when the registry holds its provider (`RUN-about-itself`). It names
/// no person and no device (`C-ai-unlinkable`).
#[must_use]
pub fn about_itself(name: Option<&str>, role: Role, at: Option<&Where>) -> String {
    let name = name
        .map(|name| name.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|name| !name.is_empty());
    let who = match name {
        Some(name) => {
            format!("You are {name}, a character in Thread Flow, working for one person.")
        }
        None => String::from("You are a character in Thread Flow, working for one person."),
    };
    let part = format!("Your part is the {}, which {}.", role.name(), role.work());
    let runs = match at {
        Some(Where::ThisDevice) => {
            String::from(" Your model runs on this device, not on a company's servers.")
        }
        Some(Where::Hosted(label)) => format!(
            " Your model runs at the hosted provider {label}: what you read and write is sent there."
        ),
        None => String::new(),
    };
    format!("{who} {part}{runs} {NOT_ITS_MAKER}")
}

/// The date `now` falls on where the device is, its local time `offset`
/// seconds ahead of UTC, as RFC 3339 writes a date, and nothing else from
/// the clock: no time, no zone, no place (`RUN-today`).
#[must_use]
pub fn today(now: SystemTime, offset: i32) -> String {
    let by = Duration::from_secs(u64::from(offset.unsigned_abs()));
    let local = if offset >= 0 {
        now.checked_add(by)
    } else {
        now.checked_sub(by)
    }
    .unwrap_or(now);
    let stamp = humantime::format_rfc3339_seconds(local).to_string();
    let date = stamp
        .split_once('T')
        .map_or(stamp.as_str(), |(date, _)| date);
    format!("Today's date is {date}.")
}

/// What Thread Flow is, in a few plain sentences, which every run is told
/// after what it is. Each word it uses keeps the meaning `design/glossary.md`
/// gives it, which a test holds (`RUN-thread-flow`).
pub const THREAD_FLOW: &str = "Thread Flow helps one person with their work. Each piece of work is a card, and a character does it. A weave is a shared recipe for a kind of work. The person decides; a character proposes.";

/// What every run is told, whatever its role, so a model does not fill
/// what it was not shown with a guess. Its one home: no role's rules say it
/// again (`RUN-not-known`).
pub const NOT_KNOWN: &str = "State as fact only what this request or your tools show you; for anything else, say you do not know.";

/// What a run handed tools is told of how much it reads at once: the cap
/// on one tool result, which is a fact, and that old results are left out,
/// with no number for the model's room, which the run does not know when it
/// starts (`RUN-limits`).
#[must_use]
pub fn limits() -> String {
    format!(
        "A tool result keeps its first {TOOL_RESULT_LINES} lines, and old results are left out as the work grows, so read a long file in parts."
    )
}

/// What a run handed `look-up` is told of it: that it can look Thread Flow up
/// before it answers from memory (`RUN-told-look-up`).
pub const LOOK_IT_UP: &str = "Before you answer from memory about Thread Flow, its cards, weaves or weavecode, look it up with the look-up tool.";

/// What the program knows of one run and tells it before its role's rules,
/// whatever its role (`RUN-told-order`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    /// The character's name, when the run is a character's.
    pub name: Option<String>,
    /// The role the run plays.
    pub role: Role,
    /// Where its model runs, when the registry holds its provider.
    pub at: Option<Where>,
    /// What its character's tools hold that cannot work on this device.
    pub off: Vec<Off>,
    /// Whether the run is handed any tool.
    pub tools: bool,
    /// Whether the run is handed `look-up`.
    pub look_up: bool,
}

impl Told {
    /// A run of `role` that is no character's, on a provider the registry
    /// does not hold, with no tool and nothing off.
    #[must_use]
    pub fn of(role: Role) -> Told {
        Told {
            name: None,
            role,
            at: None,
            off: Vec::new(),
            tools: false,
            look_up: false,
        }
    }
}

/// What a run is told before its role's rules, one line each, what never
/// changes first and what changes last, so a prompt's cache holds the
/// longest start (`RUN-told-order`): what it is and where its model runs
/// (`RUN-about-itself`), what Thread Flow is (`RUN-thread-flow`), that it does
/// not assert what it was not shown (`RUN-not-known`), how much it reads at
/// once when it has tools (`RUN-limits`), that it can look Thread Flow up when it has
/// `look-up` (`RUN-told-look-up`), today's date (`RUN-today`), and what is off on this device
/// (`RUN-told-off`).
#[must_use]
pub fn told(run: &Told, now: SystemTime, offset: i32) -> String {
    let mut lines = vec![
        about_itself(run.name.as_deref(), run.role, run.at.as_ref()),
        THREAD_FLOW.to_owned(),
    ];
    lines.push(NOT_KNOWN.to_owned());
    if run.tools {
        lines.push(limits());
    }
    if run.look_up {
        lines.push(LOOK_IT_UP.to_owned());
    }
    lines.push(today(now, offset));
    lines.extend(run.off.iter().map(|one| one.line().to_owned()));
    lines.join("\n")
}

/// What a doer's run would expect to do from its character's tools and
/// cannot on this device, as the program found it when it started
/// (`RUN-told-off`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Off {
    /// No sandbox is set up, so a card's scripts cannot run.
    Scripts,
}

impl Off {
    /// The one line a run is told of it, with the reason.
    #[must_use]
    pub fn line(self) -> &'static str {
        match self {
            Off::Scripts => "You cannot run scripts on this device: no sandbox is set up.",
        }
    }
}

/// The system prompt for a run. It names no place on the device: a path
/// there can hold the person's name (`C-ai-unlinkable`).
#[must_use]
pub fn system() -> String {
    format!("{RULES}\nName every file by its path from the working folder.")
}

/// The system prompt for one character: the rules every run keeps, then the
/// character's own instructions.
#[must_use]
pub fn system_with(character: &str) -> String {
    format!("{}\n\n{}", system(), character.trim())
}

/// What a doer and the person have already said to each other on a card, one
/// exchange on a line, oldest first, for a later run of the same card. Empty
/// for a card nobody asked about and nobody answered.
fn said_before(exchanges: &[(String, String)]) -> String {
    exchanges
        .iter()
        .map(|(question, answer)| {
            format!("\nYou asked the person: {question}\nThe person answered: {answer}")
        })
        .collect()
}

/// The first message of a run: the task, the larger tasks over it, the
/// results of the tasks it waited on, and what the doer and the person said to
/// each other on the card before. Empty when the graph has no such task.
#[must_use]
pub fn prompt(graph: &Graph, id: TaskId, exchanges: &[(String, String)]) -> String {
    let Some(task) = graph.task(id) else {
        return String::new();
    };
    let mut text = format!("The task: {}", task.what().as_str());
    push_brief_and_needs(&mut text, task);
    if let Some(result) = task.result() {
        text.push_str(&format!(
            "\nYour earlier result, which was sent back: {}",
            result.as_str()
        ));
    }
    let mut over = Vec::new();
    let mut at = graph.larger(id);
    while let Some(larger) = at {
        if let Some(task) = graph.task(larger) {
            over.push(task.what().as_str().to_owned());
        }
        at = graph.larger(larger);
    }
    if !over.is_empty() {
        debug_assert_eq!(level(graph, id), Some(over.len()));
        text.push_str(&format!("\nIt is part of: {}", over.join(" < ")));
    }
    for needed in graph.waits_on(id) {
        if let Some(task) = graph.task(needed) {
            let result = task.result().map_or("(no result)", |r| r.as_str());
            text.push_str(&format!(
                "\nResult of \"{}\": {result}",
                task.what().as_str()
            ));
        }
    }
    text.push_str(&said_before(exchanges));
    text
}

/// The most lines of a card's session an explanation's request carries.
pub const EXPLAIN_LOG_LINES: usize = 20;

/// The rules an explanation's run starts with. It has no tools.
pub const EXPLAIN_RULES: &str = "\
You explain one card to the person who owns it, and nothing else.
You have no tools and change nothing. Answer in a few plain sentences, in this order:
what the card holds, why it exists, where it stands, and what happens next.";

/// The system prompt for an explanation. It names no place on the device.
#[must_use]
pub fn explain_system() -> String {
    String::from(EXPLAIN_RULES)
}

fn state_word(state: State) -> String {
    // The protocol's own name for the state, kebab-cased: one list of names.
    serde_json::to_value(cards::state_name(state))
        .ok()
        .and_then(|name| name.as_str().map(|name| name.replace('-', " ")))
        .unwrap_or_default()
}

fn writer_word(writer: LineWriter) -> &'static str {
    match writer {
        LineWriter::Person => "the person",
        LineWriter::Character => "the character",
        LineWriter::Tool => "a tool",
        LineWriter::Check => "Thread Flow",
        LineWriter::Fault => "a fault",
        LineWriter::Explanation => "an earlier explanation",
    }
}

/// The brief and the needs of a task, each on a line of its own, when it
/// has them.
fn push_brief_and_needs(text: &mut String, task: &Task) {
    if !task.brief().is_empty() {
        text.push_str(&format!("\nBrief: {}", task.brief()));
    }
    if !task.needs().is_empty() {
        text.push_str(&format!("\nNeeds: {}", task.needs().join("; ")));
    }
}

fn card_line(graph: &Graph, id: TaskId) -> Option<String> {
    let task = graph.task(id)?;
    let result = task
        .result()
        .map_or(String::new(), |r| format!("; result: {}", r.as_str()));
    Some(format!(
        "\"{}\" ({}{result})",
        task.what().as_str(),
        state_word(task.commitment().state())
    ))
}

/// The request that asks for an explanation of a card: what it holds (its
/// work, brief, needs, state and doer), the cards it is part of, the cards
/// whose results it uses and the cards that use its result, and the end of
/// its session. Empty when the graph has no such card.
#[must_use]
pub fn explain_prompt(graph: &Graph, id: TaskId, log: &[LogLine]) -> String {
    let Some(task) = graph.task(id) else {
        return String::new();
    };
    let doer = match task.doer() {
        Doer::Person => String::from("the person"),
        Doer::Character { .. } => String::from("the person's character"),
        Doer::Nobody => String::from("nobody yet"),
    };
    let mut text = format!(
        "Explain this card.\nThe card: {}\nState: {}\nDone by: {doer}",
        task.what().as_str(),
        state_word(task.commitment().state())
    );
    push_brief_and_needs(&mut text, task);
    if let Some(result) = task.result() {
        text.push_str(&format!("\nResult: {}", result.as_str()));
    }
    let mut over = Vec::new();
    let mut at = graph.larger(id);
    while let Some(larger) = at {
        if let Some(line) = card_line(graph, larger) {
            over.push(line);
        }
        at = graph.larger(larger);
    }
    if !over.is_empty() {
        text.push_str(&format!("\nIt is part of: {}", over.join(" < ")));
    }
    for (heading, ids) in [
        ("It uses the result of", graph.waits_on(id)),
        ("Its result is used by", graph.waiting_on(id)),
        ("Its parts", graph.parts(id)),
    ] {
        for other in ids {
            if let Some(line) = card_line(graph, other) {
                text.push_str(&format!("\n{heading}: {line}"));
            }
        }
    }
    if !log.is_empty() {
        text.push_str("\nThe end of its session:");
        for line in log {
            text.push_str(&format!("\n- {}: {}", writer_word(line.writer), line.text));
        }
    }
    text
}

/// The rules the dealer's one sentence follows. It has no tools, and it may
/// only speak beside the advice the ledger gave, never change it.
pub const ADVICE_RULES: &str = "\
You put one piece of advice into words for the person who owns the board, and nothing else.
You have no tools and change nothing. The order, the legal moves, the rules, and the waits in the
request are the ledger's; you may not reorder, add, or remove a card, and you may not name a move
that is not there. Write one short, plain sentence about the card first in the advice: what to do
now, or what it waits on.";

/// The system prompt for the dealer's sentence. It names no place on the
/// device.
#[must_use]
pub fn advice_system() -> String {
    String::from(ADVICE_RULES)
}

/// The request that asks the dealer to put its advice into one sentence. It
/// names the top card, every card's place, rule, move, and wait, and nothing a
/// model may change.
#[must_use]
pub fn advice_prompt(graph: &Graph, id: TaskId, advice: &AdviceView) -> String {
    let Some(top) = graph.task(id) else {
        return String::new();
    };
    let mut text = format!(
        "Put this advice into one sentence.\nThe card first: {}\nState: {}\nDone by: {}",
        top.what().as_str(),
        state_word(top.commitment().state()),
        match top.doer() {
            Doer::Person => "the person",
            Doer::Character { .. } => "the person's character",
            Doer::Nobody => "nobody yet",
        }
    );
    push_brief_and_needs(&mut text, top);
    text.push_str("\nThe advice, in the ledger's order:");
    for row in &advice.rows {
        let action = row.action.map_or(String::from("no move"), |action| {
            serde_json::to_value(action)
                .ok()
                .and_then(|value| value.as_str().map(str::to_owned))
                .unwrap_or_else(|| String::from("a move"))
        });
        let wait = row.wait.as_ref().map_or_else(String::new, |wait| {
            let until = wait
                .until
                .as_ref()
                .map_or(String::new(), |at| format!(" until {at}"));
            format!("; waits on {}{until}", wait.what)
        });
        text.push_str(&format!(
            "\n{}. card {}: {}; rule {}; {}{wait}",
            row.order, row.card, row.what, row.rule, action
        ));
    }
    text.push_str(
        "\nWrite the sentence. Do not restate the list, and do not name a move the list does not give.",
    );
    text
}

/// The most open cards the card maker's instructions list; the rest are
/// counted.
pub const DRAFT_CARDS_MOST: usize = 100;

/// What a run's first message ends with when the person has answered the
/// question that stopped it: the answer is already in the session, so the
/// message says only to go on.
pub const GO_ON: &str = "\n\nGo on with the work.";

/// The rules the card maker's run starts with.
pub const DRAFT_RULES: &str = "\
You help one person turn what they say into one card, a piece of work for a doer, and nothing else.
You have eight tools, and the program checks every call:
- read: read a file in the working folder.
- ls: list a folder in the working folder.
- find: find files by a glob pattern in the working folder.
- grep: search the files in the working folder for a pattern.
- draft: set the card's title, brief, needs, and the cards whose results it uses. Give only the fields you have; each replaces what the card held.
- ask: ask the person one question. After you ask, end your turn and wait for the answer.
- parts: suggest the parts the card breaks into, so several can run at once. Give each part its work, the doer it wants, and the paths it will touch.
- ready: say the card has enough to go on.
How to work:
- Look before you ask. read, ls, find, and grep are read-only, and they show you the working folder. Do not ask the person for what a tool can find.
- Restate the work as a short title in your own words, not the person's.
- Write a brief: the intent, what done looks like, and what the doer gets.
- Write needs: short texts of what the doer must be able to do. Choose them from the capabilities the doers state below where they fit; add another only when the work asks for it.
- Place the card among the open cards below: name each card whose result this card uses.
- Ask one question at a time, and only while something a doer would need is missing. When you have enough, call draft, then ready, and stop asking. The person never has to say it is enough.
- When the work is too large for one doer, call parts with several parts that can run at once. Give each part what its own doer needs, and the paths it will touch, so two parts that would collide show as a collision before anything starts. When the parts wait on each other, a part waits only on a part before it in the list.
- Change the card only through the tools; your words are the conversation.";

/// What the card maker is told about the weaves, when there is one to choose
/// (`WEAVE-first-offer`). What each is for is the weave's own word.
const WEAVE_RULES: &str = "\
A card can go through a weave before its doer starts. A weave takes the title and the brief, works them out into a full task, and checks it; the doer then starts by itself with that task. The weaves, and what each says it is for:";

/// How the card maker chooses among the weaves it was told of.
const WEAVE_CHOICE: &str = "\
Settle this for every card, with draft: set weave to one id from this list, or to none.
- Work that changes code in a folder goes through the weave that is for such work.
- A question, a chore, or an instruction that already says exactly what to change goes to its doer with none.
- When the person says which way the card goes, do as they say.
- A card with parts goes through no weave.";

/// The weaves a card can go through first, and the one it goes through now.
fn push_weaves(text: &mut String, weaves: &[Offer], first: Option<&str>) {
    if weaves.is_empty() {
        return;
    }
    text.push_str(&format!("\n\n{WEAVE_RULES}"));
    for weave in weaves {
        let why = weave.why.as_deref().unwrap_or("it does not say");
        text.push_str(&format!(
            "\n- {} ({}): {}",
            weave.id,
            weave.name,
            cut(why, LIMITS.text_bytes)
        ));
    }
    text.push_str(&format!(
        "\n{WEAVE_CHOICE}\nThis card goes through now: {}",
        first.unwrap_or(crate::first::NONE)
    ));
}

/// The system prompt for the card maker on a draft card: the rules, the
/// draft as it stands, the open cards, and the doers with what each says it
/// can do, and the weaves a card can go through first, with `first` the one
/// this card goes through now. It names no place on the device and no person
/// (`C-ai-unlinkable`). The person's words are the run's prompt, and the
/// session its history.
#[must_use]
pub fn draft_system(
    graph: &Graph,
    id: TaskId,
    doers: &[DoerInfo],
    weaves: &[Offer],
    first: Option<&str>,
) -> String {
    let mut text = String::from(DRAFT_RULES);
    if let Some(task) = graph.task(id) {
        text.push_str(&format!(
            "\n\nThe card now: card {}, titled \"{}\"",
            id.number(),
            task.what().as_str()
        ));
        push_brief_and_needs(&mut text, task);
        let uses: Vec<String> = graph
            .waits_on(id)
            .iter()
            .map(|other| format!("card {}", other.number()))
            .collect();
        if !uses.is_empty() {
            text.push_str(&format!("\nUses the result of: {}", uses.join(", ")));
        }
    }
    let open: Vec<TaskId> = graph
        .ids()
        .into_iter()
        .filter(|&other| other != id)
        .filter(|&other| {
            graph.task(other).is_some_and(|task| {
                let state = task.commitment().state();
                !state.is_ended() && state != State::Draft
            })
        })
        .collect();
    text.push_str("\n\nThe open cards:");
    if open.is_empty() {
        text.push_str(" none");
    }
    for &other in open.iter().take(DRAFT_CARDS_MOST) {
        if let Some(task) = graph.task(other) {
            text.push_str(&format!(
                "\n- card {}: \"{}\" ({})",
                other.number(),
                task.what().as_str(),
                state_word(task.commitment().state())
            ));
        }
    }
    if open.len() > DRAFT_CARDS_MOST {
        text.push_str(&format!(
            "\n({} more)",
            open.len().saturating_sub(DRAFT_CARDS_MOST)
        ));
    }
    text.push_str("\n\nThe doers, and what each says it can do:");
    if doers.is_empty() {
        text.push_str(" none known");
    }
    for doer in doers {
        let name = match &doer.who {
            DoerId::Person => String::from("the person"),
            DoerId::Character { name, .. } => format!("the character {name}"),
        };
        let can = if doer.meets_every_need {
            String::from("anything a person can do")
        } else if doer.capabilities.is_empty() {
            String::from("nothing stated")
        } else {
            doer.capabilities.join("; ")
        };
        text.push_str(&format!("\n- {name}: {can}"));
    }
    push_weaves(&mut text, weaves, first);
    text.push_str(&format!(
        "\n\nThe title may be 1 to {} bytes.",
        LIMITS.text_bytes
    ));
    text
}

fn size(messages: &[Value]) -> usize {
    messages.iter().map(|m| m.to_string().len()).sum()
}

/// The tokens kept free in a model's context for its answer, its reasoning
/// counted, when the host states how many the model reads.
pub const ANSWER_TOKENS: u64 = 4_000;

/// The tokens a request's messages may hold: [`CONTEXT_TOKENS`], or fewer
/// when the model has less `room`, less [`ANSWER_TOKENS`] for its answer
/// (`RUN-context`).
#[must_use]
pub fn budget(room: Option<u64>) -> usize {
    room.map_or(CONTEXT_TOKENS, |room| {
        usize::try_from(room.saturating_sub(ANSWER_TOKENS))
            .unwrap_or(usize::MAX)
            .min(CONTEXT_TOKENS)
    })
}

/// Each block takes at most one part in this many of a request's room, 1/8.
/// The owner's to set (design/notes/2026-12-18-working-memory.md, part 6).
pub const BLOCK_SHARE: usize = 8;

/// The newest turn keeps at least one part in this many of a request's room,
/// 1/2. The owner's to set (design/notes/2026-12-18-working-memory.md,
/// part 6).
pub const NEWEST_TURN_FLOOR: usize = 2;

/// The most tokens a block of passages holds however large the room, 2,000,
/// since cost and not room decides on a host that states no room. The
/// owner's to set (design/notes/2026-12-18-working-memory.md, part 6).
pub const PASSAGE_CEILING_TOKENS: usize = 2_000;

/// A block a request may carry before the newest turn
/// (design/notes/2026-12-18-working-memory.md, part 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    /// Passages of the app's own words.
    Knowledge,
    /// Passages of the character's memory.
    Character,
    /// The card's facts and memory.
    Card,
    /// The running summary of the conversation.
    Summary,
}

impl Block {
    /// Whether the block holds passages, and so keeps
    /// [`PASSAGE_CEILING_TOKENS`].
    const fn passages(self) -> bool {
        !matches!(self, Self::Summary)
    }
}

/// The tokens each block may hold within a request's room, and what is left
/// for the newest turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Shares {
    /// The app's knowledge.
    pub knowledge: usize,
    /// The character's memory.
    pub character: usize,
    /// The card's facts and memory.
    pub card: usize,
    /// The running summary.
    pub summary: usize,
    /// The newest turn: the rest of the room.
    pub newest: usize,
}

/// How a request's room `r` in tokens, as [`budget`] gives it, is shared
/// among the `blocks` that exist: each takes at most `r` /
/// [`BLOCK_SHARE`], a block of passages at most
/// [`PASSAGE_CEILING_TOKENS`], an absent block nothing, and the newest turn
/// the rest, never less than `r` / [`NEWEST_TURN_FLOOR`] (`RUN-context`).
#[must_use]
pub fn shares(r: usize, blocks: &[Block]) -> Shares {
    let mut shares = Shares {
        newest: r,
        ..Shares::default()
    };
    for &block in blocks {
        let mut share = r / BLOCK_SHARE;
        if block.passages() {
            share = share.min(PASSAGE_CEILING_TOKENS);
        }
        let slot = match block {
            Block::Knowledge => &mut shares.knowledge,
            Block::Character => &mut shares.character,
            Block::Card => &mut shares.card,
            Block::Summary => &mut shares.summary,
        };
        shares.newest = shares.newest.saturating_add(*slot).saturating_sub(share);
        *slot = share;
    }
    shares
}

/// The context for one request within the model's `room`: the oldest tool
/// results left out until it fits ([`before_request`]). When the host stated
/// the room and the context still does not fit, it is refused in words, so
/// the provider never cuts it without a word (`RUN-context`).
///
/// # Errors
///
/// The words for a context larger than the model reads.
pub fn fitted(messages: Vec<Value>, room: Option<u64>) -> Result<Vec<Value>, String> {
    let tokens = budget(room);
    let cut = before_request_tokens(messages, tokens);
    let need = size(&cut).div_ceil(BYTES_PER_TOKEN);
    if room.is_some() && need > tokens {
        return Err(format!(
            "the conversation is about {need} tokens, more than the {tokens} this model reads beside its instructions and room for its answer; start again in fewer words, or give the character a model that reads more"
        ));
    }
    Ok(cut)
}

/// The context for one request, with a budget in tokens.
#[must_use]
pub fn before_request_tokens(messages: Vec<Value>, tokens: usize) -> Vec<Value> {
    before_request(messages, tokens.saturating_mul(BYTES_PER_TOKEN))
}

/// The context for one request: the loop's messages, with the oldest tool
/// results left out, oldest first, until the whole fits `budget` bytes. The
/// last [`KEPT_LAST`] messages keep their content and lose only the lines a
/// result holds past [`TOOL_RESULT_LINES`]. No message is removed, so every
/// tool call keeps its result's place.
#[must_use]
pub fn before_request(mut messages: Vec<Value>, budget: usize) -> Vec<Value> {
    for message in &mut messages {
        cap_result(message);
    }
    let cuttable = messages.len().saturating_sub(KEPT_LAST);
    for at in 0..cuttable {
        if size(&messages) <= budget {
            break;
        }
        let Some(message) = messages.get_mut(at) else {
            continue;
        };
        if message.get("role").and_then(Value::as_str) == Some("toolResult")
            && let Some(object) = message.as_object_mut()
        {
            object.insert(
                "content".to_owned(),
                json!([{ "type": "text", "text": LEFT_OUT }]),
            );
        }
    }
    messages
}

/// Keeps the first [`TOOL_RESULT_LINES`] lines of a tool result, and says how
/// many it left out. Every other field stays as it was.
fn cap_result(message: &mut Value) {
    if message.get("role").and_then(Value::as_str) != Some("toolResult") {
        return;
    }
    let Some(blocks) = message.get_mut("content").and_then(Value::as_array_mut) else {
        return;
    };
    for block in blocks {
        if block.get("type").and_then(Value::as_str) != Some("text") {
            continue;
        }
        let Some(text) = block.get("text").and_then(Value::as_str) else {
            continue;
        };
        let all: Vec<&str> = text.lines().collect();
        if all.len() <= TOOL_RESULT_LINES {
            continue;
        }
        let left = all.len().saturating_sub(TOOL_RESULT_LINES);
        let mut capped = all
            .iter()
            .take(TOOL_RESULT_LINES)
            .copied()
            .collect::<Vec<_>>()
            .join("\n");
        capped.push_str(&format!(
            "\n[left out: {left} more lines; ask read for a range]"
        ));
        block["text"] = Value::String(capped);
    }
}
