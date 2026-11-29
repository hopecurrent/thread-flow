// SPDX-License-Identifier: LicenseRef-Proprietary
//! Knowledge bases under the seam's name: the body the registry keeps and
//! the reading surface's messages (`specs/10-knowledge.md`, `KB-*`;
//! `design/seams/knowledge.md`). The index itself is an adapter behind
//! [`thread_flow_ports::Knowledge`].

pub use crate::resources::{
    CHUNK_BYTES, CHUNK_BYTES_MOST, CHUNK_LINES, CHUNK_LINES_MOST, CoveredFolder, DEFAULT_DENY,
    KNOWLEDGE_FOLDERS_MOST, Knowledge, KnowledgeBase, KnowledgeFolder, PATTERN_BYTES,
    PATTERNS_MOST,
};
pub use thread_flow_ports::knowledge::{
    FolderIndex, FolderRev, Hit, IndexCondition, IndexKind, IndexRun, IndexState, IndexedFolder,
    Knowledge as KnowledgePort, KnowledgeBases, KnowledgeIndex, Lines, Rev, State,
};

/// The words of `text`, lowercased: the lexical index's one tokenizer. A word
/// is a run of letters, digits, and `_`; everything else separates words.
#[must_use]
pub fn words(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut word = String::new();
    for one in text.chars() {
        if one.is_alphanumeric() || one == '_' {
            word.extend(one.to_lowercase());
        } else if !word.is_empty() {
            found.push(std::mem::take(&mut word));
        }
    }
    if !word.is_empty() {
        found.push(word);
    }
    found
}
