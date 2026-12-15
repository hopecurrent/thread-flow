// SPDX-License-Identifier: LicenseRef-Proprietary
//! The card maker's side of a draft card: what
//! the core keeps in memory about a draft, the title cut from the person's
//! first words, the checks and entries of the `draft` tool, and the draft's
//! view with its suggestion.

use crate::doers::{self, Record, Strategy, Suggestion};
use serde::{Deserialize, Serialize};
use thread_flow_domain::commitment::What;
use thread_flow_domain::entry::{Change, apply};
use thread_flow_domain::graph::{Edge, Graph, TaskId};
use thread_flow_domain::task::{Doer, Needs};
use thread_flow_ports::{DoerId, DoerInfo, PartDraft};
use thread_flow_protocol::{DoerPick, DoerSuggestion, DraftView, FilteredDoer, LIMITS, Who, cut};

/// The longest brief the `draft` tool sets, in bytes. The task model bounds
/// none for now; this keeps one tool call within what
/// a record and a screen carry.
pub const BRIEF_BYTES: usize = 20_000;

/// The most needs one `draft` call sets.
pub const NEEDS_MOST: usize = 20;

/// The most cards one `draft` call says the draft uses.
pub const USES_MOST: usize = LIMITS.waits_on;

/// The most parts one fan-out may suggest. A card that breaks into more than
/// this wants a card that holds the others.
pub const PARTS_MOST: usize = 12;

/// The most paths one part may claim.
pub const CLAIMS_MOST: usize = 8;

/// The longest one claim may be, in bytes.
pub const CLAIM_BYTES: usize = 200;

/// The card maker's side of one draft: the open question, whether it has
/// enough, the doer the person picked, and the fan-out it suggested. The core
/// writes them into the card's session after every change, so a restart brings
/// the conversation back as it stood (the owner, Nov 26, 2026: a card exists
/// from the moment the person starts one, and nothing about it may go missing).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notes {
    /// The card maker's open question.
    pub asking: Option<String>,
    /// Whether the card maker said it has enough to go on.
    pub ready: bool,
    /// The doer the person picked.
    pub picked: Option<DoerPick>,
    /// The parts the card maker suggested, as it gave them.
    pub parts: Vec<PartDraft>,
    /// The email thread the card came from, when it came from one.
    pub thread: Option<ThreadRef>,
    /// The messages the card wrote, oldest first: whether each was sent or
    /// only saved, and whether a reply answered it.
    pub sent: Vec<SentRef>,
}

/// The email thread a card came from: its account and its thread id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadRef {
    /// The mailbox account's id.
    pub account: String,
    /// The thread's external id.
    pub id: String,
    /// The message id of the thread's latest message, which a reply answers.
    pub last: String,
}

/// One message the card sent or saved, as the card keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SentRef {
    /// The message id the core generated.
    pub message_id: String,
    /// The mailbox account's id.
    pub account: String,
    /// The thread's external id, so a reply can be matched.
    pub thread: String,
    /// When it was sent or saved, RFC 3339, UTC.
    pub at: String,
    /// The message id that answered it, once one has.
    pub replied: Option<String>,
    /// The folder it was saved in, when the account could not send it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_in: Option<String>,
}

impl SentRef {
    /// Whether a reply may still come: it was sent, and none has.
    #[must_use]
    pub fn awaits_reply(&self) -> bool {
        self.saved_in.is_none() && self.replied.is_none()
    }
}

/// The title of a card made from the person's words: the first line that
/// holds anything, trimmed, cut to the text limit. Empty when the words
/// hold nothing.
#[must_use]
pub fn title_of(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    cut(line, LIMITS.text_bytes)
}

/// A doer as the protocol names it.
#[must_use]
pub fn who_of(id: &DoerId) -> Who {
    match id {
        DoerId::Person => Who::Person,
        DoerId::Character { name, .. } => Who::Character { name: name.clone() },
    }
}

/// A pick as the protocol names a doer.
#[must_use]
pub fn who_of_pick(pick: &DoerPick) -> Who {
    match pick {
        DoerPick::Person => Who::Person,
        DoerPick::Character { name } => Who::Character { name: name.clone() },
        DoerPick::Nobody => Who::Nobody,
    }
}

/// A pick as the task model's doer. A character is named by its name, as the
/// cards name it.
#[must_use]
pub fn doer_of_pick(pick: &DoerPick) -> Doer {
    match pick {
        DoerPick::Person => Doer::Person,
        DoerPick::Character { name } => Doer::Character {
            model: name.clone(),
        },
        DoerPick::Nobody => Doer::Nobody,
    }
}

/// Whether the pick names a doer that exists: the person, nobody, or an
/// character a source lists.
#[must_use]
pub fn is_known(pick: &DoerPick, doers: &[DoerInfo]) -> bool {
    match pick {
        DoerPick::Person | DoerPick::Nobody => true,
        DoerPick::Character { name } => doers
            .iter()
            .any(|d| matches!(&d.who, DoerId::Character { name: n, .. } if n == name)),
    }
}

/// Chooses a doer for a card by its needs, the best by the scores. Worked
/// out afresh on every call.
#[must_use]
pub fn suggest(graph: &Graph, id: TaskId, doers: &[DoerInfo]) -> Suggestion {
    let needs: Vec<String> = graph
        .task(id)
        .map(|task| task.needs().to_vec())
        .unwrap_or_default();
    doers::choose(&needs, doers, &Record::from_graph(graph), Strategy::Best)
}

/// The doer a draft goes to when the person agrees it: the person's pick,
/// else the suggestion, else nobody.
#[must_use]
pub fn doer_to_give(
    graph: &Graph,
    id: TaskId,
    doers: &[DoerInfo],
    picked: Option<&DoerPick>,
) -> Doer {
    if let Some(pick) = picked {
        return doer_of_pick(pick);
    }
    match suggest(graph, id, doers).chosen {
        Some(info) => info.who.task_doer(),
        None => Doer::Nobody,
    }
}

/// The view of a draft for the card's view.
#[must_use]
pub fn view(
    graph: &Graph,
    id: TaskId,
    doers: &[DoerInfo],
    notes: &Notes,
    thinking: bool,
) -> DraftView {
    let found = suggest(graph, id, doers);
    DraftView {
        asking: notes.asking.clone(),
        thinking,
        suggestion: DoerSuggestion {
            doer: found
                .chosen
                .as_ref()
                .map_or(Who::Nobody, |info| who_of(&info.who)),
            reason: found.reason,
            others: found.others.iter().map(|info| who_of(&info.who)).collect(),
            filtered: found
                .filtered
                .iter()
                .map(|f| FilteredDoer {
                    doer: who_of(&f.doer.who),
                    missed: f.missed.clone(),
                })
                .collect(),
        },
        picked: notes.picked.as_ref().map(who_of_pick),
        ready: notes.ready,
        evidence: graph
            .task(id)
            .and_then(|task| task.evidence())
            .map(|one| one.as_str().to_owned()),
        parts: with_conflicts(&notes.parts),
    }
}

/// The parts with each one's collisions filled in: a path two parts of the
/// same fan-out claim. Worked out afresh, never stored, so a part the card
/// maker fixes stops being a collision at once.
#[must_use]
pub fn with_conflicts(parts: &[PartDraft]) -> Vec<PartDraft> {
    let mut out = Vec::with_capacity(parts.len());
    for (at, part) in parts.iter().enumerate() {
        let mut conflict: Vec<String> = Vec::new();
        for claim in &part.claims {
            let shared = parts
                .iter()
                .enumerate()
                .any(|(other, them)| other != at && them.claims.contains(claim));
            if shared && !conflict.contains(claim) {
                conflict.push(claim.clone());
            }
        }
        out.push(PartDraft {
            what: part.what.clone(),
            brief: part.brief.clone(),
            needs: part.needs.clone(),
            doer: part.doer.clone(),
            claims: part.claims.clone(),
            waits_on: part.waits_on.clone(),
            conflict,
        });
    }
    out
}

/// Whether a claim is a path inside the working folder: relative, folded, and
/// short enough to show. The core holds no claim to the person's disk: a
/// claim is a promise the run makes, not a permission.
fn is_claim(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= CLAIM_BYTES
        && !path.starts_with('/')
        && !path.starts_with("\\")
        && !path.split('/').any(|part| part == "..")
        && !path.chars().any(char::is_control)
}

/// The parts a `parts` call sets, checked as a whole: a fan-out of a size a
/// person can read, each part with work to do, its claims inside the working
/// folder, and its waits on parts before it. An overlap is not an error: the
/// view names it, so the person decides.
///
/// # Errors
///
/// A sentence for the model: which part is wrong and why.
pub fn parts_check(parts: Vec<PartDraft>) -> Result<Vec<PartDraft>, String> {
    if parts.len() > PARTS_MOST {
        return Err(format!(
            "there are {} parts, and one card may break into at most {PARTS_MOST}",
            parts.len()
        ));
    }
    let mut out: Vec<PartDraft> = Vec::with_capacity(parts.len());
    for (at, part) in parts.into_iter().enumerate() {
        let what = part.what.trim();
        if what.is_empty() {
            return Err(format!("part {at} has no work: give it a short title"));
        }
        if what.len() > LIMITS.text_bytes {
            return Err(format!(
                "part {at}'s title is {} bytes, over the most, {}",
                what.len(),
                LIMITS.text_bytes
            ));
        }
        if part.brief.len() > BRIEF_BYTES {
            return Err(format!(
                "part {at}'s brief is {} bytes, over the most, {BRIEF_BYTES}",
                part.brief.len()
            ));
        }
        if part.needs.len() > NEEDS_MOST {
            return Err(format!("part {at} has more than {NEEDS_MOST} needs"));
        }
        let needs = Needs::new(part.needs.clone())
            .map_err(|bad| format!("part {at}'s need {:?} is unusable", bad.0))?;
        if part.claims.len() > CLAIMS_MOST {
            return Err(format!("part {at} claims more than {CLAIMS_MOST} paths"));
        }
        for claim in &part.claims {
            if !is_claim(claim) {
                return Err(format!(
                    "part {at} claims {claim:?}, which is not a path inside the working folder"
                ));
            }
        }
        for &waits in &part.waits_on {
            if waits >= at as u64 {
                return Err(format!(
                    "part {at} waits on part {waits}, and a part waits only on a part before it"
                ));
            }
        }
        out.push(PartDraft {
            what: what.to_owned(),
            brief: part.brief,
            needs: needs.all().to_vec(),
            doer: part.doer.filter(|name| !name.trim().is_empty()),
            claims: part.claims,
            waits_on: part.waits_on,
            conflict: Vec::new(),
        });
    }
    Ok(out)
}

/// What a `draft` call carries.
#[derive(Clone, Debug, Default)]
pub struct Fields {
    /// The title.
    pub title: Option<String>,
    /// The brief.
    pub brief: Option<String>,
    /// The needs.
    pub needs: Option<Vec<String>>,
    /// The cards whose results the draft uses.
    pub uses: Option<Vec<u64>>,
}

/// The changes a `draft` call makes to the draft `id`, checked as a whole
/// against `graph`: a retitle, a brief, needs, and a waits-on link for each
/// card used that the draft does not use already. Nothing applies when any
/// field is wrong.
///
/// # Errors
///
/// A sentence for the model: which field is wrong and why.
pub fn changes(graph: &Graph, id: TaskId, fields: &Fields) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    if let Some(title) = &fields.title {
        let what = What::new(title.trim()).map_err(|why| format!("the title: {why}"))?;
        if what.as_str().is_empty() {
            return Err(String::from("the title: it is empty"));
        }
        out.push(Change::Retitle { task: id, what });
    }
    if let Some(brief) = &fields.brief {
        if brief.len() > BRIEF_BYTES {
            return Err(format!(
                "the brief is {} bytes, over the most, {BRIEF_BYTES}",
                brief.len()
            ));
        }
        out.push(Change::Brief {
            task: id,
            brief: brief.clone(),
        });
    }
    if let Some(needs) = &fields.needs {
        if needs.len() > NEEDS_MOST {
            return Err(format!("there are more than {NEEDS_MOST} needs"));
        }
        let needs = Needs::new(needs.clone()).map_err(|bad| {
            format!(
                "the need {:?} is empty, longer than {} bytes, holds a control character, or comes twice",
                bad.0,
                thread_flow_domain::task::NEED_BYTES
            )
        })?;
        out.push(Change::Needs { task: id, needs });
    }
    if let Some(uses) = &fields.uses {
        if uses.len() > USES_MOST {
            return Err(format!("the draft may use at most {USES_MOST} cards"));
        }
        let mut seen: Vec<u64> = Vec::new();
        for &number in uses {
            let other = TaskId::numbered(number);
            if other == id {
                return Err(String::from("the card cannot use its own result"));
            }
            if graph.task(other).is_none() {
                return Err(format!("there is no card {number}"));
            }
            if seen.contains(&number) || graph.waits_on(id).contains(&other) {
                continue;
            }
            seen.push(number);
            out.push(Change::Link {
                from: id,
                kind: Edge::WaitsOn,
                to: other,
            });
        }
    }
    if out.is_empty() && fields.uses.is_none() {
        return Err(String::from(
            "give at least one of title, brief, needs and uses",
        ));
    }
    // A link may close a cycle; find out before anything is written.
    let mut trial = graph.clone();
    for change in &out {
        apply(&mut trial, change).map_err(|why| format!("the change does not apply: {why:?}"))?;
    }
    Ok(out)
}
