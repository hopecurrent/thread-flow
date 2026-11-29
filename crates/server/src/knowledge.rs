// SPDX-License-Identifier: LicenseRef-Proprietary
//! The knowledge seam's lexical adapter: a deterministic word index over one
//! or more folders, kept under the data folder, with a revision on every hit
//! (`specs/10-knowledge.md`, `KB-*`; `design/seams/knowledge.md`).
//!
//! The folders are the authority. The adapter reads them, writes only under
//! its data root, and answers pointers. A hit never carries a file's content,
//! and a failed run leaves the previous index as it was.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::git::{bytes as git_bytes, is_work_tree as is_git, text as git_text};
use serde::{Deserialize, Serialize};
use thread_flow_ports::Location;
use thread_flow_ports::knowledge::{
    FolderRev, Hit, IndexCondition, IndexKind, IndexRun, IndexState, Knowledge, Rev,
};
use thread_flow_service::knowledge::words;
use thread_flow_service::resources::DEFAULT_DENY;
use thread_flow_service::resources::Folder as FolderBody;
use thread_flow_service::resources::Knowledge as KnowledgeBody;

/// The names a source never walks. The index uses the same names as every
/// other walk of the tree.
const NEVER_WALKED: [&str; 2] = [".git", "node_modules"];

/// Binary files by extension, beyond a content sniff. These are never
/// indexed, whatever a denial list says.
const BINARY: [&str; 27] = [
    "7z", "a", "avi", "bin", "bmp", "class", "dll", "dylib", "exe", "gif", "gz", "ico", "jar",
    "jpeg", "jpg", "mov", "mp3", "mp4", "o", "pdf", "png", "rlib", "so", "tar", "ttf", "webp",
    "zip",
];

/// One indexed line, with the words on it and no text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Line {
    at: usize,
    bytes: usize,
    words: BTreeMap<String, usize>,
}

/// One indexed file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct File {
    path: String,
    lines: Vec<Line>,
}

/// One folder's index, at one revision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct FolderIndex {
    folder: String,
    rev: Rev,
    files: Vec<File>,
}

/// The index the search reads: the folders and revisions that are whole.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Current {
    knowledge: String,
    kind: IndexKind,
    folders: Vec<FolderRev>,
    #[serde(default)]
    config: String,
}

/// A lexical knowledge index under one data folder.
#[derive(Clone, Debug)]
pub struct LexicalIndex {
    data: PathBuf,
    bases: BTreeMap<String, KnowledgeBody>,
    folders: BTreeMap<String, PathBuf>,
}

/// The adapter under the name a caller may ask it by.
pub type LexicalKnowledge = LexicalIndex;
/// The adapter under the name of the thing it reads.
pub type FileKnowledge = LexicalIndex;
/// The adapter under the name of the call it answers.
pub type KnowledgeIndex = LexicalIndex;
/// The adapter under the name of its port.
pub type KnowledgePort = LexicalIndex;
/// The adapter named for the index it builds.
pub type Index = LexicalIndex;

impl LexicalIndex {
    /// An index whose files live under `data`'s `knowledge` folder.
    #[must_use]
    pub fn new(data: impl Into<PathBuf>) -> LexicalIndex {
        LexicalIndex {
            data: data.into(),
            bases: BTreeMap::new(),
            folders: BTreeMap::new(),
        }
    }

    /// The same, over a location that is local.
    #[must_use]
    pub fn at(data: impl Into<Location>) -> LexicalIndex {
        LexicalIndex::new(
            data.into()
                .path()
                .map_or_else(PathBuf::new, Path::to_path_buf),
        )
    }

    /// Registers a knowledge base's body.
    ///
    /// # Errors
    ///
    /// Words for a body that does not fit.
    pub fn register(&mut self, knowledge: &KnowledgeBody) -> io::Result<()> {
        knowledge
            .check()
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err))?;
        self.bases.insert(knowledge.id.clone(), knowledge.clone());
        Ok(())
    }

    /// Registers a knowledge base's body under its shorter name.
    ///
    /// # Errors
    ///
    /// As [`LexicalIndex::register`].
    pub fn add(&mut self, knowledge: &KnowledgeBody) -> io::Result<()> {
        self.register(knowledge)
    }

    /// Registers a folder resource's body, so a knowledge base that covers
    /// its id can read it.
    ///
    /// # Errors
    ///
    /// Words for a folder with no path on this device.
    pub fn register_folder(&mut self, folder: &FolderBody) -> io::Result<()> {
        let path = folder.location.path().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::Unsupported,
                format!("the folder {} has no path on this device", folder.id),
            )
        })?;
        self.folders.insert(folder.id.clone(), path.to_path_buf());
        Ok(())
    }

    /// Registers every folder resource a base covers.
    ///
    /// # Errors
    ///
    /// As [`LexicalIndex::register_folder`].
    pub fn register_folders(&mut self, folders: &[FolderBody]) -> io::Result<()> {
        for folder in folders {
            self.register_folder(folder)?;
        }
        Ok(())
    }

    /// Registers one folder by id and path, without a resource body.
    ///
    /// # Errors
    ///
    /// Never; the path is looked at when a base reads it.
    pub fn add_folder(&mut self, id: &str, path: impl Into<PathBuf>) -> io::Result<()> {
        self.folders.insert(id.to_owned(), path.into());
        Ok(())
    }

    /// The folder under `data/knowledge` where this base's index lives.
    #[must_use]
    pub fn index_root(&self, knowledge: &str) -> PathBuf {
        self.data.join("knowledge").join(safe(knowledge))
    }

    /// The base and the folders it covers, with each folder's real path. A
    /// base that was not registered may name one folder path directly, which
    /// keeps the adapter usable without a registry in a small test.
    fn configuration(
        &self,
        knowledge: &str,
    ) -> io::Result<(KnowledgeBody, Vec<(String, PathBuf)>)> {
        if let Some(base) = self.bases.get(knowledge) {
            let mut covered = Vec::new();
            for one in &base.folders {
                let path = self
                    .folders
                    .get(&one.folder)
                    .cloned()
                    .or_else(|| {
                        let direct = PathBuf::from(&one.folder);
                        direct.is_dir().then_some(direct)
                    })
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::NotFound,
                            format!(
                                "the knowledge base {} covers the folder {}, which is not registered",
                                base.id, one.folder
                            ),
                        )
                    })?;
                if !inside(&path, &self.data.join("places")) {
                    covered.push((one.folder.clone(), path));
                }
            }
            return Ok((base.clone(), covered));
        }
        let direct = PathBuf::from(knowledge);
        if !direct.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("there is no knowledge base {knowledge}"),
            ));
        }
        if inside(&direct, &self.data.join("places")) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{knowledge} is a place folder, not a source"),
            ));
        }
        let id = safe(knowledge);
        let base = KnowledgeBody {
            id: id.clone(),
            name: direct
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("knowledge")
                .to_owned(),
            folders: vec![thread_flow_service::resources::KnowledgeFolder {
                folder: id.clone(),
                rev: String::new(),
            }],
            ..KnowledgeBody::default()
        };
        Ok((base, vec![(id, direct)]))
    }

    fn current(&self, knowledge: &str) -> io::Result<Option<Current>> {
        let path = self.index_root(knowledge).join("current.json");
        read_json(&path)
    }

    fn status(&self, knowledge: &str) -> io::Result<Option<IndexState>> {
        let path = self.index_root(knowledge).join("status.json");
        read_json(&path)
    }

    fn folder_file(&self, index_root: &Path, folder: &str, rev: &str) -> PathBuf {
        index_root.join(format!("folder-{}-{}.json", safe(folder), safe(rev)))
    }

    fn save_status(&self, knowledge: &str, state: &IndexState) -> io::Result<()> {
        let root = self.index_root(knowledge);
        write_json(&root.join("status.json"), state)
    }

    /// The revision a folder stands at now: its head for a folder with a
    /// place, and the digest of its allowed file set for a document set.
    fn head_of(&self, base: &KnowledgeBody, path: &Path) -> io::Result<Rev> {
        if is_git(path) {
            return git_text(path, &["rev-parse", "HEAD"]);
        }
        Ok(scan(base, path)?.rev)
    }
}

impl Knowledge for LexicalIndex {
    fn index(&mut self, knowledge: &str) -> io::Result<IndexRun> {
        let (base, covered) = self.configuration(knowledge)?;
        if base.index == IndexKind::Embedding {
            let state = IndexState::failed("an embedding index is not built by this adapter");
            self.save_status(knowledge, &state)?;
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "an embedding index is not built by this adapter",
            ));
        }
        let root = self.index_root(knowledge);
        fs::create_dir_all(&root)?;
        let previous = self
            .current(knowledge)?
            .map_or_else(Vec::new, |current| current.folders);
        self.save_status(knowledge, &IndexState::rebuilding(previous))?;

        let mut revisions = Vec::new();
        for (folder, path) in &covered {
            let scanned = match scan(&base, path) {
                Ok(scanned) => scanned,
                Err(err) => {
                    let state = IndexState::failed(err.to_string());
                    self.save_status(knowledge, &state)?;
                    return Err(err);
                }
            };
            let stored = FolderIndex {
                folder: folder.clone(),
                rev: scanned.rev.clone(),
                files: scanned.files,
            };
            let file = self.folder_file(&root, folder, &scanned.rev);
            if let Err(err) = write_json(&file, &stored) {
                let state = IndexState::failed(err.to_string());
                self.save_status(knowledge, &state)?;
                return Err(err);
            }
            revisions.push(FolderRev {
                folder: folder.clone(),
                rev: scanned.rev,
            });
        }
        revisions.sort_by(|left, right| left.folder.cmp(&right.folder));
        let current = Current {
            knowledge: base.id.clone(),
            kind: base.index,
            folders: revisions.clone(),
            config: config_digest(&base),
        };
        write_json(&root.join("current.json"), &current)?;
        let state = IndexState::fresh(revisions.clone());
        self.save_status(knowledge, &state)?;
        Ok(IndexRun {
            knowledge: base.id,
            kind: base.index,
            state,
            folders: revisions,
        })
    }

    fn state(&self, knowledge: &str) -> io::Result<IndexState> {
        let (base, covered) = self.configuration(knowledge)?;
        if let Some(status) = self.status(knowledge)?
            && matches!(
                status.state,
                IndexCondition::Failed | IndexCondition::Rebuilding
            )
        {
            return Ok(status);
        }
        let Some(current) = self.current(knowledge)? else {
            return Ok(IndexState::stale(Vec::new()));
        };
        let mut fresh =
            current.folders.len() == covered.len() && current.config == config_digest(&base);
        let mut reason = None;
        for (folder, path) in &covered {
            match self.head_of(&base, path) {
                Ok(rev) => {
                    let indexed = current
                        .folders
                        .iter()
                        .find(|one| &one.folder == folder)
                        .map(|one| one.rev.as_str());
                    if indexed != Some(rev.as_str()) {
                        fresh = false;
                    }
                }
                Err(err) => {
                    reason = Some(err.to_string());
                    break;
                }
            }
        }
        if let Some(reason) = reason {
            return Ok(IndexState {
                state: IndexCondition::Failed,
                folders: current.folders,
                reason: Some(reason),
            });
        }
        Ok(if fresh {
            IndexState::fresh(current.folders)
        } else {
            IndexState::stale(current.folders)
        })
    }

    fn search(&self, knowledge: &str, query: &str, most: usize) -> io::Result<Vec<Hit>> {
        let (base, covered) = self.configuration(knowledge)?;
        let Some(current) = self.current(knowledge)? else {
            return Ok(Vec::new());
        };
        let terms = words(query);
        if terms.is_empty() || most == 0 {
            return Ok(Vec::new());
        }
        let root = self.index_root(knowledge);
        let mut hits = Vec::new();
        for one in &current.folders {
            if !covered.iter().any(|(folder, _)| folder == &one.folder) {
                continue;
            }
            let file = self.folder_file(&root, &one.folder, &one.rev);
            let Some(stored): Option<FolderIndex> = read_json(&file)? else {
                continue;
            };
            if stored.rev != one.rev {
                continue;
            }
            for file in &stored.files {
                let matching = matching_lines(file, &terms);
                hits.extend(ranges(&base, one, &file.path, &matching));
            }
        }
        hits.sort_by(|left, right| {
            right
                .score
                .total_cmp(&left.score)
                .then_with(|| left.folder.cmp(&right.folder))
                .then_with(|| left.path.cmp(&right.path))
                .then_with(|| left.lines.start.cmp(&right.lines.start))
        });
        hits.truncate(most);
        Ok(hits)
    }
}

#[derive(Clone, Copy, Debug)]
struct Match {
    at: usize,
    bytes: usize,
    score: f64,
}

fn matching_lines(file: &File, terms: &[String]) -> Vec<Match> {
    let mut matching = Vec::new();
    for line in &file.lines {
        let mut score = 0_usize;
        for term in terms {
            score = score.saturating_add(line.words.get(term).copied().unwrap_or(0));
        }
        if score > 0 {
            matching.push(Match {
                at: line.at,
                bytes: line.bytes,
                score: score as f64,
            });
        }
    }
    matching
}

fn ranges(base: &KnowledgeBody, folder: &FolderRev, path: &str, matching: &[Match]) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut start: Option<Match> = None;
    let mut last: Option<Match> = None;
    let mut bytes = 0_usize;
    let mut score = 0.0_f64;
    for one in matching {
        let continues = match last {
            Some(last) => {
                one.at <= last.at.saturating_add(1)
                    && one
                        .at
                        .saturating_sub(start.map_or(one.at, |first| first.at))
                        < base.chunk_lines
                    && bytes.saturating_add(one.bytes) <= base.chunk_bytes
            }
            None => false,
        };
        if !continues {
            if let (Some(first), Some(last)) = (start, last) {
                hits.push(Hit::at(folder, path, first.at, last.at, score));
            }
            start = Some(*one);
            last = Some(*one);
            bytes = one.bytes;
            score = one.score;
            continue;
        }
        last = Some(*one);
        bytes = bytes.saturating_add(one.bytes);
        score += one.score;
    }
    if let (Some(first), Some(last)) = (start, last) {
        hits.push(Hit::at(folder, path, first.at, last.at, score));
    }
    hits
}

#[derive(Clone, Debug)]
struct Scan {
    rev: Rev,
    files: Vec<File>,
}

fn scan(base: &KnowledgeBody, root: &Path) -> io::Result<Scan> {
    if is_git(root) {
        let rev = git_text(root, &["rev-parse", "HEAD"])?;
        let listed = git_bytes(root, &["ls-tree", "-r", "-z", "--name-only", "HEAD"])?;
        let mut files = Vec::new();
        for path in listed.split(|byte| *byte == 0) {
            if path.is_empty() {
                continue;
            }
            let rel = String::from_utf8_lossy(path).replace('\\', "/");
            if !allowed(base, &rel) {
                continue;
            }
            let bytes = match git_bytes(root, &["show", &format!("HEAD:{rel}")]) {
                Ok(bytes) => bytes,
                Err(_) => continue,
            };
            if binary(&bytes) {
                continue;
            }
            if let Some(file) = indexed(&rel, &bytes) {
                files.push(file);
            }
        }
        files.sort_by(|left, right| left.path.cmp(&right.path));
        return Ok(Scan { rev, files });
    }

    let mut files = Vec::new();
    let mut digest = Fnv::new();
    for rel in crate::source::tracked_files(root)? {
        let text = rel.to_string_lossy().replace('\\', "/");
        if !allowed(base, &text) {
            continue;
        }
        let bytes = match fs::read(root.join(&rel)) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        if binary(&bytes) {
            continue;
        }
        digest.update(text.as_bytes());
        digest.update(&[0]);
        digest.update(&bytes);
        if let Some(file) = indexed(&text, &bytes) {
            files.push(file);
        }
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(Scan {
        rev: digest.finish(),
        files,
    })
}

fn indexed(path: &str, bytes: &[u8]) -> Option<File> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut lines = Vec::new();
    for (at, line) in text.lines().enumerate() {
        let mut counts = BTreeMap::new();
        for word in words(line) {
            let count: usize = counts.get(&word).copied().unwrap_or(0);
            counts.insert(word, count.saturating_add(1));
        }
        lines.push(Line {
            at: at.saturating_add(1),
            bytes: line.len(),
            words: counts,
        });
    }
    Some(File {
        path: path.to_owned(),
        lines,
    })
}

fn allowed(base: &KnowledgeBody, rel: &str) -> bool {
    if rel.split('/').any(|part| NEVER_WALKED.contains(&part)) {
        return false;
    }
    if matches_any(&base.ignore, rel)
        || matches_any(&base.deny, rel)
        || DEFAULT_DENY.iter().any(|pattern| matches(pattern, rel))
    {
        return false;
    }
    !binary_extension(rel)
}

fn matches_any(patterns: &[String], rel: &str) -> bool {
    patterns.iter().any(|pattern| matches(pattern, rel))
}

fn matches(pattern: &str, rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let whole = if pattern.contains('/') {
        pattern.to_owned()
    } else {
        format!("**/{pattern}")
    };
    let full = globset::Glob::new(&whole).map(|glob| glob.compile_matcher());
    let bare = globset::Glob::new(pattern).map(|glob| glob.compile_matcher());
    full.is_ok_and(|matcher| matcher.is_match(rel))
        || bare.is_ok_and(|matcher| {
            matcher.is_match(name) || rel.split('/').any(|part| matcher.is_match(part))
        })
}

fn binary_extension(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_lowercase())
        .unwrap_or_default();
    BINARY.iter().any(|one| *one == extension)
}

fn binary(bytes: &[u8]) -> bool {
    let head = bytes.get(..bytes.len().min(8192)).unwrap_or(bytes);
    head.contains(&0) || std::str::from_utf8(bytes).is_err()
}

#[derive(Clone, Copy, Debug)]
struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    fn update(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn finish(self) -> Rev {
        format!("{:016x}", self.0)
    }
}

fn config_digest(base: &KnowledgeBody) -> String {
    let mut digest = Fnv::new();
    digest.update(base.index.word().as_bytes());
    for folder in &base.folders {
        digest.update(&[0]);
        digest.update(folder.folder.as_bytes());
    }
    for pattern in base.ignore.iter().chain(&base.deny) {
        digest.update(&[0]);
        digest.update(pattern.as_bytes());
    }
    digest.update(&base.chunk_lines.to_le_bytes());
    digest.update(&base.chunk_bytes.to_le_bytes());
    digest.finish()
}

fn inside(folder: &Path, root: &Path) -> bool {
    let folder = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    folder.starts_with(root)
}

fn read_json<T>(path: &Path) -> io::Result<Option<T>>
where
    T: for<'de> Deserialize<'de>,
{
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn write_json<T>(path: &Path, value: &T) -> io::Result<()>
where
    T: Serialize,
{
    let bytes =
        serde_json::to_vec(value).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    write_atomic(path, &bytes)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use thread_flow_ports::Files as _;
    crate::disk::DiskFiles.write(path, bytes)
}

fn safe(name: &str) -> String {
    let plain = !name.is_empty()
        && !name.contains("..")
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
    if plain {
        return name.to_owned();
    }
    let mut digest = Fnv::new();
    digest.update(name.as_bytes());
    format!("h-{}", digest.finish())
}
