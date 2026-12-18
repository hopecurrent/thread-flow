// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Thread Flow's own words, laid out as a folder (`KB-own-words`).

mod common;

use common::Scratch;
use std::fs;
use std::time::{Duration, SystemTime};
use thread_flow_server::own_words::{documents, lay_out};

/// A time long before any test runs, to tell a rewrite from no write.
fn long_ago() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000)
}

/// `KB-own-words`: every document the program ships has words in it.
#[test]
fn every_bundled_document_holds_words() {
    let shipped = documents().expect("the documents read");
    assert!(
        shipped
            .iter()
            .all(|document| !document.text.trim().is_empty())
    );
}

/// `KB-own-words`: the weavecode reference is cut from the weaver's prompt.
#[test]
fn the_weavecode_document_starts_at_its_heading() {
    let shipped = documents().expect("the documents read");
    let weavecode = shipped
        .iter()
        .find(|document| document.name == "weavecode.md");
    assert!(
        weavecode
            .expect("weavecode ships")
            .text
            .starts_with("# Weavecode")
    );
}

/// `KB-own-words`: laying out returns the folder it was given.
#[test]
fn laying_out_returns_the_folder() {
    let scratch = Scratch::new("own-words-folder");
    let folder = scratch.join("data/own-words");
    let laid = lay_out(&folder).expect("laid out");
    assert_eq!(laid, folder);
}

/// `KB-own-words`: laying out writes each document as it ships.
#[test]
fn laying_out_writes_each_document() {
    let scratch = Scratch::new("own-words-writes");
    let folder = scratch.join("data/own-words");
    lay_out(&folder).expect("laid out");
    let shipped = documents().expect("the documents read");
    let written: Vec<String> = shipped
        .iter()
        .map(|document| fs::read_to_string(folder.join(document.name)).expect("written"))
        .collect();
    let texts: Vec<String> = shipped.into_iter().map(|document| document.text).collect();
    assert_eq!(written, texts);
}

/// `KB-own-words`: a second lay-out with nothing changed writes nothing.
#[test]
fn laying_out_twice_leaves_the_files_untouched() {
    let scratch = Scratch::new("own-words-twice");
    let folder = scratch.join("data/own-words");
    lay_out(&folder).expect("laid out");
    let file = fs::File::options()
        .write(true)
        .open(folder.join("glossary.md"))
        .expect("the glossary opens");
    file.set_modified(long_ago()).expect("its time is set");
    drop(file);
    lay_out(&folder).expect("laid out again");
    let modified = fs::metadata(folder.join("glossary.md")).and_then(|meta| meta.modified());
    assert_eq!(modified.expect("its time"), long_ago());
}

/// `KB-own-words`: a document changed in the folder is written back as it ships.
#[test]
fn a_changed_document_is_rewritten() {
    let scratch = Scratch::new("own-words-changed");
    let folder = scratch.join("data/own-words");
    lay_out(&folder).expect("laid out");
    fs::write(folder.join("USING.md"), "changed").expect("changed");
    lay_out(&folder).expect("laid out again");
    let using = documents()
        .expect("the documents read")
        .into_iter()
        .find(|d| d.name == "USING.md");
    let kept = fs::read_to_string(folder.join("USING.md")).expect("read");
    assert_eq!(kept, using.expect("USING ships").text);
}

/// `KB-own-words`: a file the program no longer ships is removed.
#[test]
fn a_stale_file_is_removed() {
    let scratch = Scratch::new("own-words-stale");
    let folder = scratch.join("data/own-words");
    fs::create_dir_all(&folder).expect("the folder");
    fs::write(folder.join("retired.md"), "old words").expect("a stale file");
    lay_out(&folder).expect("laid out");
    assert!(!folder.join("retired.md").exists());
}

/// `RUN-look-up`: what the look-up tool says a passage is about agrees with the title the
/// index weighs, for every passage of every document the program ships.
#[test]
fn the_look_up_tool_names_each_passage_as_the_index_titles_it() {
    use thread_flow_persistence::knowledge_passages::passages;
    use thread_flow_service::look_up::about;
    for document in documents().expect("the documents read") {
        for passage in passages(&document.text, "md") {
            let named = about(&document.text, passage.lines.start, passage.lines.end).words();
            assert_eq!(
                named, passage.title,
                "{} at lines {}-{}",
                document.name, passage.lines.start, passage.lines.end
            );
        }
    }
}
