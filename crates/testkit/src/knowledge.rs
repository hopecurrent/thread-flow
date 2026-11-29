// SPDX-License-Identifier: LicenseRef-Proprietary
//! The knowledge seam's fake: indexes, states, and hits in memory, with one
//! trouble class for each refusal a test needs (`specs/10-knowledge.md`,
//! `KB-*`).

use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use thread_flow_domain::resource::Source;
use thread_flow_ports::knowledge::{
    FolderRev, Hit, IndexKind, IndexRun, IndexState, Knowledge as KnowledgePort,
};
use thread_flow_service::knowledge::words;
use thread_flow_service::resources::DEFAULT_DENY;
use thread_flow_service::resources::Knowledge as KnowledgeBody;

/// The same trouble classes the folder fake uses.
pub use crate::folder::Trouble;

/// One fake folder and its text.
#[derive(Clone, Debug, Default)]
struct FakeFolder {
    rev: String,
    files: BTreeMap<String, String>,
}

/// What the fake holds, for a test that keeps a handle.
#[derive(Debug, Default)]
pub struct FakeState {
    bases: BTreeMap<String, KnowledgeBody>,
    folders: BTreeMap<String, FakeFolder>,
    indexed: BTreeMap<String, Vec<FolderRev>>,
    trouble: Option<Trouble>,
    indexes: usize,
    searches: usize,
}

/// The body one test's knowledge base uses: a lexical base over `folders`,
/// with `*.pem` on its denial list and the default chunk bounds.
#[must_use]
pub fn base(id: &str, folders: &[&str]) -> KnowledgeBody {
    KnowledgeBody {
        id: id.to_owned(),
        name: id.to_owned(),
        folders: folders
            .iter()
            .map(|folder| thread_flow_service::resources::KnowledgeFolder {
                folder: (*folder).to_owned(),
                rev: String::new(),
            })
            .collect(),
        index: IndexKind::Lexical,
        ignore: Vec::new(),
        deny: vec![String::from("*.pem")],
        chunk_lines: 80,
        chunk_bytes: 8_000,
        source: Source::User,
    }
}

/// A knowledge seam over memory. A clone shares its state.
#[derive(Clone, Debug, Default)]
pub struct FakeKnowledge {
    state: Arc<Mutex<FakeState>>,
}

/// The fake under its shorter name.
pub type FakeBases = FakeKnowledge;
/// The fake under the seam's other name.
pub type FakeIndex = FakeKnowledge;

impl FakeKnowledge {
    /// A fake with no base.
    #[must_use]
    pub fn new() -> FakeKnowledge {
        FakeKnowledge::default()
    }

    /// The state, for a test that looks at what the fake recorded.
    #[must_use]
    pub fn held(&self) -> Arc<Mutex<FakeState>> {
        Arc::clone(&self.state)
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
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .bases
            .insert(knowledge.id.clone(), knowledge.clone());
        Ok(())
    }

    /// Registers a knowledge base under its shorter name.
    ///
    /// # Errors
    ///
    /// As [`FakeKnowledge::register`].
    pub fn add(&mut self, knowledge: &KnowledgeBody) -> io::Result<()> {
        self.register(knowledge)
    }

    /// Adds a folder with `rev`.
    pub fn add_folder(&mut self, id: &str, rev: &str) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .folders
            .insert(
                id.to_owned(),
                FakeFolder {
                    rev: rev.to_owned(),
                    files: BTreeMap::new(),
                },
            );
    }

    /// Adds a folder under the name the adapter uses.
    pub fn register_folder(&mut self, id: &str, rev: &str) {
        self.add_folder(id, rev);
    }

    /// Puts `text` at `path` in `folder`.
    pub fn write(&mut self, folder: &str, path: &str, text: &str) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state
            .folders
            .entry(folder.to_owned())
            .or_default()
            .files
            .insert(path.to_owned(), text.to_owned());
    }

    /// Puts `text` at `path` under the shorter name.
    pub fn put(&mut self, folder: &str, path: &str, text: &str) {
        self.write(folder, path, text);
    }

    /// Moves a folder's revision, so the next state is stale.
    pub fn set_rev(&mut self, folder: &str, rev: &str) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .folders
            .entry(folder.to_owned())
            .or_default()
            .rev = rev.to_owned();
    }

    /// Makes every call answer `trouble`.
    pub fn with_trouble(&self, trouble: Option<Trouble>) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .trouble = trouble;
    }

    /// The number of index calls the fake answered.
    #[must_use]
    pub fn indexes(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .indexes
    }

    /// The number of search calls the fake answered.
    #[must_use]
    pub fn searches(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .searches
    }

    fn check(state: &FakeState, knowledge: &str) -> io::Result<KnowledgeBody> {
        if let Some(trouble) = state.trouble {
            return Err(trouble.error("the fake knowledge base refused"));
        }
        state.bases.get(knowledge).cloned().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("there is no knowledge base {knowledge}"),
            )
        })
    }

    fn revs(state: &FakeState, base: &KnowledgeBody) -> io::Result<Vec<FolderRev>> {
        base.folders
            .iter()
            .map(|one| {
                state
                    .folders
                    .get(&one.folder)
                    .map(|folder| FolderRev {
                        folder: one.folder.clone(),
                        rev: folder.rev.clone(),
                    })
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::NotFound,
                            format!("there is no folder {}", one.folder),
                        )
                    })
            })
            .collect()
    }
}

impl KnowledgePort for FakeKnowledge {
    fn index(&mut self, knowledge: &str) -> io::Result<IndexRun> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let base = Self::check(&state, knowledge)?;
        if base.index == IndexKind::Embedding {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "the fake builds no embedding index",
            ));
        }
        let folders = Self::revs(&state, &base)?;
        state.indexes = state.indexes.saturating_add(1);
        state.indexed.insert(base.id.clone(), folders.clone());
        let state = IndexState::fresh(folders.clone());
        Ok(IndexRun {
            knowledge: base.id,
            kind: base.index,
            state,
            folders,
        })
    }

    fn state(&self, knowledge: &str) -> io::Result<IndexState> {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let base = Self::check(&state, knowledge)?;
        let Some(indexed) = state.indexed.get(&base.id) else {
            return Ok(IndexState::stale(Vec::new()));
        };
        let current = Self::revs(&state, &base)?;
        Ok(if current == *indexed {
            IndexState::fresh(indexed.clone())
        } else {
            IndexState::stale(indexed.clone())
        })
    }

    fn search(&self, knowledge: &str, query: &str, most: usize) -> io::Result<Vec<Hit>> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let base = Self::check(&state, knowledge)?;
        state.searches = state.searches.saturating_add(1);
        let terms = words(query);
        let Some(indexed) = state.indexed.get(&base.id).cloned() else {
            return Ok(Vec::new());
        };
        if terms.is_empty() || most == 0 {
            return Ok(Vec::new());
        }
        let mut hits = Vec::new();
        for one in &indexed {
            let Some(folder) = state.folders.get(&one.folder) else {
                continue;
            };
            for (path, text) in &folder.files {
                if !allowed(&base, path) {
                    continue;
                }
                let lines: Vec<&str> = text.lines().collect();
                let mut matching = Vec::new();
                for (at, line) in lines.iter().enumerate() {
                    let lower = line.to_lowercase();
                    let count = terms
                        .iter()
                        .map(|term| lower.matches(term.as_str()).count())
                        .sum::<usize>();
                    if count > 0 {
                        matching.push((at.saturating_add(1), line.len(), count as f64));
                    }
                }
                hits.extend(fake_ranges(&base, one, path, &matching));
            }
        }
        hits.sort_by(|left, right| {
            right
                .score
                .total_cmp(&left.score)
                .then_with(|| left.path.cmp(&right.path))
                .then_with(|| left.lines.start.cmp(&right.lines.start))
        });
        hits.truncate(most);
        Ok(hits)
    }
}

fn fake_ranges(
    base: &KnowledgeBody,
    folder: &FolderRev,
    path: &str,
    matching: &[(usize, usize, f64)],
) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut start: Option<(usize, usize, f64)> = None;
    let mut last: Option<(usize, usize, f64)> = None;
    let mut bytes = 0_usize;
    let mut score = 0.0_f64;
    for one in matching {
        let continues = match (start, last) {
            (Some(first), Some(last)) => {
                one.0 <= last.0.saturating_add(1)
                    && one.0.saturating_sub(first.0) < base.chunk_lines
                    && bytes.saturating_add(one.1) <= base.chunk_bytes
            }
            _ => false,
        };
        if !continues {
            if let (Some(first), Some(last)) = (start, last) {
                hits.push(Hit::at(folder, path, first.0, last.0, score));
            }
            start = Some(*one);
            last = Some(*one);
            bytes = one.1;
            score = one.2;
            continue;
        }
        last = Some(*one);
        bytes = bytes.saturating_add(one.1);
        score += one.2;
    }
    if let (Some(first), Some(last)) = (start, last) {
        hits.push(Hit::at(folder, path, first.0, last.0, score));
    }
    hits
}

fn allowed(base: &KnowledgeBody, path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let matches = |pattern: &str| {
        let whole = if pattern.contains('/') {
            pattern.to_owned()
        } else {
            format!("**/{pattern}")
        };
        globset::Glob::new(&whole).is_ok_and(|glob| glob.compile_matcher().is_match(path))
            || globset::Glob::new(pattern).is_ok_and(|glob| glob.compile_matcher().is_match(name))
    };
    let ignored = base.ignore.iter().any(|pattern| matches(pattern));
    let denied = base.deny.iter().any(|pattern| matches(pattern))
        || DEFAULT_DENY.iter().any(|pattern| matches(pattern));
    !ignored && !denied && !binary_name(name)
}

fn binary_name(name: &str) -> bool {
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_lowercase())
        .unwrap_or_default();
    matches!(
        extension.as_str(),
        "7z" | "a"
            | "avi"
            | "bin"
            | "bmp"
            | "class"
            | "dll"
            | "dylib"
            | "exe"
            | "gif"
            | "gz"
            | "ico"
            | "jar"
            | "jpeg"
            | "jpg"
            | "mov"
            | "mp3"
            | "mp4"
            | "o"
            | "pdf"
            | "png"
            | "rlib"
            | "so"
            | "tar"
            | "ttf"
            | "webp"
            | "zip"
    )
}
