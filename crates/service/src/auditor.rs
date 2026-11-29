// SPDX-License-Identifier: LicenseRef-Proprietary
//! The auditor: a doer whose artifact is cards (`AUD-*`,
//! `design/seams/auditor.md`). It reads a folder at one revision and proposes
//! cards for the person to agree. Every proposal cites a pointer that
//! resolves, and the entry is written as the person's with the auditor as its
//! author, so the person keeps every requester's move.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use thread_flow_domain::commitment::{State, Terms, What};
use thread_flow_domain::entry::{Change, Writer};
use thread_flow_domain::evidence::{Evidence, Pointer, parse_lines};
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::task::{Doer, DoerId, DoneWhen, Needs};
pub use thread_flow_ports::ProposalDraft;
use thread_flow_ports::{Files, Source, Store};

use crate::cards;
use crate::drafts::BRIEF_BYTES;

/// The most cards one auditor run may propose (`AUD-bound`).
pub const DRAFTS_MOST: usize = 16;

/// The folder and revision one run reads. The revision is pinned once, when
/// the run starts, and every pointer the run writes carries it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    /// The folder or knowledge base the run reads.
    pub folder: String,
    /// The revision it read.
    pub rev: String,
    /// The card whose run read it, so the source hands out the same place.
    pub card: u64,
}

impl Pin {
    /// A pin at `folder` and `rev`, for no particular card.
    #[must_use]
    pub fn new(folder: &str, rev: &str) -> Pin {
        Pin {
            folder: folder.to_owned(),
            rev: rev.to_owned(),
            card: 0,
        }
    }

    /// A pin at `folder` and `rev` for `card`'s run.
    #[must_use]
    pub fn at(card: u64, folder: &str, rev: &str) -> Pin {
        Pin {
            folder: folder.to_owned(),
            rev: rev.to_owned(),
            card,
        }
    }
}

/// The revision of the source as it stands: a digest of every file the source
/// hands out, or of the folder's own name when it hands out none. It is the
/// run's pin, never a model's choice.
#[must_use]
pub fn rev_of(files: &dyn Files, source: &dyn Source, card: u64, root: &Path) -> String {
    let mut hash = fnv(b"thread-flow/evidence/rev");
    let mut any = false;
    if let Ok(found) = source.files(card, Path::new("")) {
        for rel in found {
            let Ok(place) = source.read_place(card, &rel) else {
                continue;
            };
            let Ok(size) = files.size(&place) else {
                continue;
            };
            if size > crate::core::FILE_BYTES as u64 {
                continue;
            }
            let Ok(bytes) = files.read(&place) else {
                continue;
            };
            any = true;
            hash = fnv_into(hash, rel.to_string_lossy().as_bytes());
            hash = fnv_into(hash, &bytes);
        }
    }
    if !any {
        hash = fnv_into(hash, root.to_string_lossy().as_bytes());
    }
    format!("{hash:016x}")
}

/// A stable 64-bit digest, the same on every run.
fn fnv(bytes: &[u8]) -> u64 {
    fnv_into(0xcbf2_9ce4_8422_2325, bytes)
}

fn fnv_into(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// What kind of pointer a text is, before a file path is parsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A requirement or decision id.
    Id,
    /// A command and the digest of its output.
    Command,
    /// Anything else, read as a file path.
    File,
}

/// The kind of pointer `text` is. An id has an uppercase prefix, a hyphen,
/// and a suffix of letters, digits, and hyphens. A command names its own
/// digest, so a person can run it again and compare.
fn kind_of(text: &str) -> Kind {
    if let Some((prefix, suffix)) = text.split_once('-')
        && !prefix.is_empty()
        && prefix
            .chars()
            .all(|one| one.is_ascii_uppercase() || one.is_ascii_digit())
        && !suffix.is_empty()
        && suffix
            .chars()
            .all(|one| one.is_ascii_alphanumeric() || one == '-')
    {
        return Kind::Id;
    }
    let marks = ["#sha256:", "#digest:", "cmd:", "$ "];
    if marks.iter().any(|mark| text.contains(mark)) {
        return Kind::Command;
    }
    Kind::File
}

/// The pointer the run writes for `raw`: the run's folder and revision fill
/// in what the model left out, and a revision the model chose must be the
/// run's or the pointer is refused (`AUD-rev`).
///
/// # Errors
///
/// Words naming the pointer when it does not fit or names another revision.
pub fn pointer(pin: &Pin, raw: &str) -> Result<Evidence, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(String::from(
            "the proposal cites no evidence; give a pointer a person can open",
        ));
    }
    match kind_of(raw) {
        Kind::Id | Kind::Command => {
            return Evidence::new(raw).map_err(|err| format!("{err}: {raw}"));
        }
        Kind::File => {}
    }
    let (folder, path, rev, start, end) = match Pointer::parse(raw) {
        Some(pointer) => (
            (!pointer.folder.is_empty()).then_some(pointer.folder),
            pointer.path,
            Some(pointer.rev),
            pointer.start,
            pointer.end,
        ),
        None => {
            let (path, start, end) = lines_of(raw);
            (None, path, None, start, end)
        }
    };
    if let Some(rev) = &rev
        && rev != &pin.rev
    {
        return Err(format!(
            "the pointer {raw:?} names the revision {rev}, and the run read {}",
            pin.rev
        ));
    }
    if let Some(named) = &folder
        && !named.is_empty()
        && !pin.folder.is_empty()
        && named != &pin.folder
    {
        return Err(format!(
            "the pointer {raw:?} names the folder {named}, and the run read {}",
            pin.folder
        ));
    }
    let folder = folder.unwrap_or_else(|| pin.folder.clone());
    let (start, end) = match (start, end) {
        (Some(start), Some(end)) => (start, end),
        _ => (1, 1),
    };
    Evidence::file(&folder, &path, &pin.rev, start, end).map_err(|err| format!("{err}: {raw}"))
}

/// A raw path with an optional `:lines`, split into its path and lines.
fn lines_of(raw: &str) -> (String, Option<usize>, Option<usize>) {
    let Some((path, lines)) = raw.rsplit_once(':') else {
        return (raw.to_owned(), None, None);
    };
    if path.is_empty() {
        return (raw.to_owned(), None, None);
    }
    match parse_lines(lines) {
        Some((start, end)) => (path.to_owned(), Some(start), Some(end)),
        None => (raw.to_owned(), None, None),
    }
}

/// Whether `evidence` resolves against the folder the run read: a file the
/// source hands out at the pinned revision, with its line range in it, or an
/// id or command the folder states (`AUD-evidence`).
///
/// # Errors
///
/// Words naming the pointer and what is missing.
pub fn resolve(
    files: &dyn Files,
    source: &dyn Source,
    root: &Path,
    card: u64,
    pin: &Pin,
    evidence: &Evidence,
) -> Result<(), String> {
    let text = evidence.as_str();
    match kind_of(text) {
        Kind::Command => return Ok(()),
        Kind::Id => return resolve_id(files, source, card, text),
        Kind::File => {}
    }
    let pointer = Pointer::parse(text)
        .ok_or_else(|| format!("the evidence {text:?} is not a pointer a person can open"))?;
    if pointer.rev != pin.rev {
        return Err(format!(
            "the pointer {text:?} names the revision {}, and the run read {}",
            pointer.rev, pin.rev
        ));
    }
    let rel = Path::new(&pointer.path);
    let place = place_of(files, source, root, card, rel)
        .ok_or_else(|| format!("the pointer {text:?} names a path that is not there"))?;
    if let (Some(start), Some(end)) = (pointer.start, pointer.end) {
        if files.size(&place).unwrap_or(u64::MAX) > crate::core::FILE_BYTES as u64 {
            return Err(format!(
                "the pointer {text:?} names a file too large to read"
            ));
        }
        let bytes = files.read(&place).map_err(|err| {
            format!("the pointer {text:?} names a file that cannot be read: {err}")
        })?;
        let count = String::from_utf8_lossy(&bytes)
            .lines()
            .count()
            .max(usize::from(!bytes.is_empty()));
        if start > count || end > count {
            return Err(format!(
                "the pointer {text:?} names lines {start} to {end}, and the file has {count}"
            ));
        }
    }
    Ok(())
}

/// The real place of `rel` as the source hands it out, or from the folder
/// itself, when the source lists no files.
fn place_of(
    files: &dyn Files,
    source: &dyn Source,
    root: &Path,
    card: u64,
    rel: &Path,
) -> Option<PathBuf> {
    if let Ok(place) = source.read_place(card, rel)
        && files.size(&place).is_ok()
    {
        return Some(place);
    }
    let direct = root.join(rel);
    files.size(&direct).is_ok().then_some(direct)
}

/// Whether the folder states the id `wanted` in a file it hands out. A source
/// that lists no file cannot be searched, and the id stands.
fn resolve_id(
    files: &dyn Files,
    source: &dyn Source,
    card: u64,
    wanted: &str,
) -> Result<(), String> {
    let found = source
        .files(card, Path::new(""))
        .map_err(|err| format!("the folder cannot be read: {err}"))?;
    if found.is_empty() {
        return Ok(());
    }
    for rel in found {
        let Ok(place) = source.read_place(card, &rel) else {
            continue;
        };
        if files.size(&place).unwrap_or(u64::MAX) > crate::core::FILE_BYTES as u64 {
            continue;
        }
        let Ok(bytes) = files.read(&place) else {
            continue;
        };
        if String::from_utf8_lossy(&bytes).contains(wanted) {
            return Ok(());
        }
    }
    Err(format!(
        "the evidence {wanted:?} names an id the folder does not state"
    ))
}

/// Proposes `drafts` as the person's drafts, with `author` recorded. Nothing
/// is written when any proposal is refused (`AUD-propose`, `AUD-dedupe`).
///
/// # Errors
///
/// Words naming the bound, the pointer, or the card already on the board.
#[allow(
    clippy::too_many_arguments,
    reason = "the run's edges, its pin, its author, and its proposals are the call's whole meaning; grouping them into a carrier would hide them"
)]
pub fn propose(
    store: &mut dyn Store,
    files: &dyn Files,
    source: &dyn Source,
    root: &Path,
    now: SystemTime,
    author: &DoerId,
    pin: &Pin,
    drafts: &[ProposalDraft],
) -> Result<Vec<u64>, String> {
    if drafts.len() > DRAFTS_MOST {
        return Err(format!(
            "a run proposes at most {DRAFTS_MOST} cards, and this calls for {}",
            drafts.len()
        ));
    }
    let mut board = cards::load(store).map_err(|err| err.text)?;
    let mut live: Vec<String> = board
        .graph
        .ids()
        .into_iter()
        .filter_map(|id| board.graph.task(id))
        .filter(|task| !task.commitment().state().is_ended())
        .filter_map(|task| task.evidence().map(|one| one.as_str().to_owned()))
        .collect();
    let mut checked = Vec::with_capacity(drafts.len());
    for draft in drafts {
        let what = What::new(draft.what.trim())
            .map_err(|err| format!("the title {:?}: {err}", draft.what))?;
        if what.as_str().is_empty() {
            return Err(String::from(
                "a proposal has no work: give it a short title",
            ));
        }
        if draft.brief.len() > BRIEF_BYTES {
            return Err(format!(
                "the brief for {:?} is {} bytes, over the most, {BRIEF_BYTES}",
                draft.what,
                draft.brief.len()
            ));
        }
        let needs = Needs::new(draft.needs.clone())
            .map_err(|bad| format!("the need {:?} is unusable", bad.0))?;
        let root_text = root.to_string_lossy();
        let trim = format!("{root_text}/");
        let raw = draft
            .evidence
            .trim()
            .strip_prefix(&trim)
            .unwrap_or(draft.evidence.trim());
        let evidence = pointer(pin, raw)?;
        resolve(files, source, root, pin.card, pin, &evidence)?;
        if live.iter().any(|one| one == evidence.as_str()) {
            return Err(format!("the pointer {evidence} is already on a live card"));
        }
        live.push(evidence.as_str().to_owned());
        checked.push((what, needs, evidence));
    }
    let mut made = Vec::with_capacity(checked.len());
    for (what, needs, evidence) in checked {
        let terms = Terms { what, by: None };
        let id = TaskId::numbered(board.graph.ids().len() as u64);
        let change = Change::Draft {
            terms,
            done_when: DoneWhen::Person,
            doer: Doer::Nobody,
            evidence: Some(evidence),
            author: Some(author.clone()),
        };
        cards::write(store, &mut board.graph, Writer::Person, now, change)
            .map_err(|err| err.text)?;
        if !needs.all().is_empty() {
            let change = Change::Needs {
                task: id,
                needs: needs.clone(),
            };
            cards::write(store, &mut board.graph, Writer::Person, now, change)
                .map_err(|err| err.text)?;
        }
        made.push(id.number());
    }
    Ok(made)
}

/// The author a character writes on its drafts.
#[must_use]
pub fn author_of(name: &str) -> DoerId {
    DoerId::Character {
        name: name.to_owned(),
        model: name.to_owned(),
    }
}

/// Whether a card's state lets another card with its pointer stand: an ended
/// card no longer holds its pointer against the board.
#[must_use]
pub fn live(state: State) -> bool {
    !state.is_ended()
}
