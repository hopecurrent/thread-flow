// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The contract of the files port, written once and run against the fake in
//! memory and the real disk (the spec's
//! `design-fake-and-contract-test-per-port`). Every expected answer is here;
//! neither implementation is checked against the other.

mod common;

use common::Scratch;
use std::io::ErrorKind;
use std::path::Path;
use thread_flow_ports::Files;
use thread_flow_server::disk::DiskFiles;
use thread_flow_service::fakes::MemoryFiles;

/// One behaviour of the port: `files` is an empty device, and `root` is a
/// folder on it, at its real place, that the check may fill.
type Check = fn(&mut dyn Files, &Path);

fn read_gives_back_what_write_put(files: &mut dyn Files, root: &Path) {
    let file = root.join("note.txt");
    files.write(&file, b"hello").expect("the write works");
    assert_eq!(files.read(&file).expect("the read works"), b"hello");
}

fn read_gives_back_bytes_that_are_not_text(files: &mut dyn Files, root: &Path) {
    let file = root.join("bytes.bin");
    let bytes = [0, 159, 146, 150, 255, b'\n', b'\r', 0];
    files.write(&file, &bytes).expect("the write works");
    assert_eq!(files.read(&file).expect("the read works"), bytes);
}

fn write_replaces_the_whole_file(files: &mut dyn Files, root: &Path) {
    let file = root.join("note.txt");
    files
        .write(&file, b"the first content, which is longer")
        .expect("the write works");
    files.write(&file, b"second").expect("the write works");
    assert_eq!(files.read(&file).expect("the read works"), b"second");
}

fn write_of_nothing_leaves_an_empty_file(files: &mut dyn Files, root: &Path) {
    let file = root.join("empty.txt");
    files.write(&file, b"").expect("the write works");
    assert_eq!(files.read(&file).expect("the read works"), b"");
    assert_eq!(files.size(&file).expect("the size is known"), 0);
}

fn write_makes_missing_folders(files: &mut dyn Files, root: &Path) {
    let file = root.join("a/b/c/note.txt");
    files.write(&file, b"deep").expect("the write works");
    assert_eq!(files.read(&file).expect("the read works"), b"deep");
}

fn write_leaves_other_files_alone(files: &mut dyn Files, root: &Path) {
    files
        .write(&root.join("one.txt"), b"one")
        .expect("the write works");
    files
        .write(&root.join("two.txt"), b"two")
        .expect("the write works");
    assert_eq!(
        files.read(&root.join("one.txt")).expect("the read works"),
        b"one"
    );
}

fn append_makes_the_file(files: &mut dyn Files, root: &Path) {
    let file = root.join("log.jsonl");
    files.append(&file, b"one\n").expect("the append works");
    assert_eq!(files.read(&file).expect("the read works"), b"one\n");
}

fn append_makes_missing_folders(files: &mut dyn Files, root: &Path) {
    let file = root.join("a/b/log.jsonl");
    files.append(&file, b"one\n").expect("the append works");
    assert_eq!(files.read(&file).expect("the read works"), b"one\n");
}

fn append_adds_to_the_end(files: &mut dyn Files, root: &Path) {
    let file = root.join("log.jsonl");
    files.append(&file, b"one\n").expect("the append works");
    files.append(&file, b"two\n").expect("the append works");
    assert_eq!(files.read(&file).expect("the read works"), b"one\ntwo\n");
}

fn append_adds_to_the_end_of_a_written_file(files: &mut dyn Files, root: &Path) {
    let file = root.join("note.txt");
    files.write(&file, b"start").expect("the write works");
    files.append(&file, b" and more").expect("the append works");
    assert_eq!(
        files.read(&file).expect("the read works"),
        b"start and more"
    );
}

fn write_replaces_what_append_added(files: &mut dyn Files, root: &Path) {
    let file = root.join("note.txt");
    files
        .append(&file, b"one\ntwo\n")
        .expect("the append works");
    files.write(&file, b"new").expect("the write works");
    assert_eq!(files.read(&file).expect("the read works"), b"new");
}

fn size_is_the_count_of_bytes(files: &mut dyn Files, root: &Path) {
    let file = root.join("note.txt");
    // Five characters, seven bytes.
    files
        .write(&file, "héllö".as_bytes())
        .expect("the write works");
    assert_eq!(files.size(&file).expect("the size is known"), 7);
}

fn size_grows_with_an_append(files: &mut dyn Files, root: &Path) {
    let file = root.join("log.jsonl");
    files.append(&file, b"1234").expect("the append works");
    files.append(&file, b"56").expect("the append works");
    assert_eq!(files.size(&file).expect("the size is known"), 6);
}

fn read_of_a_missing_file_is_not_found(files: &mut dyn Files, root: &Path) {
    let err = files
        .read(&root.join("missing.txt"))
        .expect_err("nothing is there");
    assert_eq!(err.kind(), ErrorKind::NotFound);
}

fn size_of_a_missing_file_is_not_found(files: &mut dyn Files, root: &Path) {
    let err = files
        .size(&root.join("missing.txt"))
        .expect_err("nothing is there");
    assert_eq!(err.kind(), ErrorKind::NotFound);
}

fn resolve_of_a_plain_path_is_itself(files: &mut dyn Files, root: &Path) {
    let file = root.join("plain.txt");
    files.write(&file, b"x").expect("the write works");
    assert_eq!(files.resolve(&file).expect("the path resolves"), file);
}

fn resolve_removes_dot_dot(files: &mut dyn Files, root: &Path) {
    files
        .write(&root.join("a/inner.txt"), b"x")
        .expect("the write works");
    files
        .write(&root.join("b.txt"), b"x")
        .expect("the write works");
    assert_eq!(
        files
            .resolve(&root.join("a/../b.txt"))
            .expect("the path resolves"),
        root.join("b.txt")
    );
}

fn resolve_removes_dot_dot_at_the_end(files: &mut dyn Files, root: &Path) {
    files
        .write(&root.join("a/inner.txt"), b"x")
        .expect("the write works");
    assert_eq!(
        files
            .resolve(&root.join("a/.."))
            .expect("the path resolves"),
        root
    );
}

fn resolve_of_a_path_that_does_not_exist_yet_keeps_its_existing_folders(
    files: &mut dyn Files,
    root: &Path,
) {
    files
        .write(&root.join("a/inner.txt"), b"x")
        .expect("the write works");
    assert_eq!(
        files
            .resolve(&root.join("a/new/deeper/file.txt"))
            .expect("the path resolves"),
        root.join("a/new/deeper/file.txt")
    );
}

fn resolve_removes_dot_dot_in_the_part_that_does_not_exist_yet(files: &mut dyn Files, root: &Path) {
    assert_eq!(
        files
            .resolve(&root.join("new/../other/file.txt"))
            .expect("the path resolves"),
        root.join("other/file.txt")
    );
}

fn resolve_keeps_several_missing_parts_with_dot_dot_among_them(files: &mut dyn Files, root: &Path) {
    assert_eq!(
        files
            .resolve(&root.join("new/deep/../other/gone/../last.txt"))
            .expect("the path resolves"),
        root.join("new/other/last.txt")
    );
}

fn resolve_keeps_a_name_after_a_missing_part_though_it_exists_elsewhere(
    files: &mut dyn Files,
    root: &Path,
) {
    make_folders(files, root, &["in"]);
    assert_eq!(
        files
            .resolve(&root.join("missing/in/kept.txt"))
            .expect("the path resolves"),
        root.join("missing/in/kept.txt")
    );
}

fn resolve_makes_nothing(files: &mut dyn Files, root: &Path) {
    let file = root.join("new/file.txt");
    files.resolve(&file).expect("the path resolves");
    let err = files.read(&file).expect_err("resolve made no file");
    assert_eq!(err.kind(), ErrorKind::NotFound);
}

/// Makes the first path a link to the second, as a symbolic link is.
type Link<'a> = &'a dyn Fn(&Path, &Path);

/// One behaviour of the port that needs a link. The check makes the folder
/// that holds the link, and the link's target, before it asks for the link.
type LinkCheck = fn(&mut dyn Files, &Path, Link);

/// Puts a file in each of `folders` under `root`, so the folders exist.
fn make_folders(files: &mut dyn Files, root: &Path, folders: &[&str]) {
    folders.iter().for_each(|folder| {
        files
            .write(&root.join(folder).join("kept.txt"), b"x")
            .expect("the write works");
    });
}

fn resolve_follows_a_link_to_a_folder(files: &mut dyn Files, root: &Path, link: Link) {
    make_folders(files, root, &["in", "out"]);
    link(&root.join("in/link"), &root.join("out"));
    assert_eq!(
        files
            .resolve(&root.join("in/link/kept.txt"))
            .expect("the path resolves"),
        root.join("out/kept.txt")
    );
}

fn resolve_of_a_link_itself_is_its_target(files: &mut dyn Files, root: &Path, link: Link) {
    make_folders(files, root, &["in", "out"]);
    link(&root.join("in/link"), &root.join("out"));
    assert_eq!(
        files
            .resolve(&root.join("in/link"))
            .expect("the path resolves"),
        root.join("out")
    );
}

fn resolve_follows_a_link_for_a_path_that_does_not_exist_yet(
    files: &mut dyn Files,
    root: &Path,
    link: Link,
) {
    make_folders(files, root, &["in", "out"]);
    link(&root.join("in/link"), &root.join("out"));
    assert_eq!(
        files
            .resolve(&root.join("in/link/new/file.txt"))
            .expect("the path resolves"),
        root.join("out/new/file.txt")
    );
}

/// A `..` after a link leaves the link's target, as the system has it: the
/// folder above the target, not the folder that holds the link.
fn resolve_takes_dot_dot_after_a_link_from_the_links_target(
    files: &mut dyn Files,
    root: &Path,
    link: Link,
) {
    make_folders(files, root, &["in", "out/deep"]);
    link(&root.join("in/link"), &root.join("out/deep"));
    assert_eq!(
        files
            .resolve(&root.join("in/link/../secret.txt"))
            .expect("the path resolves"),
        root.join("out/secret.txt")
    );
}

/// A missing part and a `..` lead back to where the path was, so a link
/// after them is followed like any other: the port says every link is.
fn resolve_follows_a_link_after_a_missing_part_and_dot_dot(
    files: &mut dyn Files,
    root: &Path,
    link: Link,
) {
    make_folders(files, root, &["in", "out"]);
    link(&root.join("in/link"), &root.join("out"));
    assert_eq!(
        files
            .resolve(&root.join("in/missing/../link/kept.txt"))
            .expect("the path resolves"),
        root.join("out/kept.txt")
    );
}

fn resolve_follows_a_chain_of_links(files: &mut dyn Files, root: &Path, link: Link) {
    make_folders(files, root, &["out"]);
    link(&root.join("second"), &root.join("out"));
    link(&root.join("first"), &root.join("second"));
    assert_eq!(
        files
            .resolve(&root.join("first/x.txt"))
            .expect("the path resolves"),
        root.join("out/x.txt")
    );
}

fn resolve_goes_on_from_above_the_target_after_a_link_and_dot_dot(
    files: &mut dyn Files,
    root: &Path,
    link: Link,
) {
    make_folders(files, root, &["in", "out"]);
    link(&root.join("in/link"), &root.join("out"));
    assert_eq!(
        files
            .resolve(&root.join("in/link/../in/kept.txt"))
            .expect("the path resolves"),
        root.join("in/kept.txt")
    );
}

const MEMORY_ROOT: &str = "/scratch/root";

/// The fake in memory, with a root no real disk is asked about.
fn in_memory(check: Check) {
    let mut files = MemoryFiles::new();
    check(&mut files, Path::new(MEMORY_ROOT));
}

/// The fake in memory, with its own way to make a link.
fn in_memory_with_links(check: LinkCheck) {
    let mut files = MemoryFiles::new();
    let device = files.clone();
    check(&mut files, Path::new(MEMORY_ROOT), &|link, target| {
        device.link(
            link.to_str().expect("the test's paths are text"),
            target.to_str().expect("the test's paths are text"),
        );
    });
}

/// The scratch folder's real place, in the form this system's programs
/// read, as the test kit gives it.
fn real_place(scratch: &Scratch) -> std::path::PathBuf {
    thread_flow_testkit::place::real_place(scratch.path())
        .expect("the scratch folder has a real place")
}

/// The real disk, in a scratch folder at its real place.
fn on_disk(check: Check, name: &str) {
    let scratch = Scratch::new(name);
    let mut files = DiskFiles;
    check(&mut files, &real_place(&scratch));
}

/// The real disk, with symbolic links as the system makes them.
fn on_disk_with_links(check: LinkCheck, name: &str) {
    let scratch = Scratch::new(name);
    let mut files = DiskFiles;
    check(&mut files, &real_place(&scratch), &|link, target| {
        thread_flow_testkit::place::link(target, link).expect("the link can be made");
    });
}

/// Runs every behaviour of the contract as its own test against each
/// implementation. The behaviours after the semicolon need links.
macro_rules! contract {
    ($($check:ident),+ ; $($linked:ident),+ $(,)?) => {
        mod memory_files {
            $(
                #[test]
                fn $check() {
                    super::in_memory(super::$check);
                }
            )+
            $(
                #[test]
                fn $linked() {
                    super::in_memory_with_links(super::$linked);
                }
            )+
        }

        mod disk_files {
            $(
                #[test]
                fn $check() {
                    super::on_disk(super::$check, concat!("contract-", stringify!($check)));
                }
            )+
            $(
                #[test]
                fn $linked() {
                    super::on_disk_with_links(
                        super::$linked,
                        concat!("contract-", stringify!($linked)),
                    );
                }
            )+
        }
    };
}

contract!(
    read_gives_back_what_write_put,
    read_gives_back_bytes_that_are_not_text,
    write_replaces_the_whole_file,
    write_of_nothing_leaves_an_empty_file,
    write_makes_missing_folders,
    write_leaves_other_files_alone,
    append_makes_the_file,
    append_makes_missing_folders,
    append_adds_to_the_end,
    append_adds_to_the_end_of_a_written_file,
    write_replaces_what_append_added,
    size_is_the_count_of_bytes,
    size_grows_with_an_append,
    read_of_a_missing_file_is_not_found,
    size_of_a_missing_file_is_not_found,
    resolve_of_a_plain_path_is_itself,
    resolve_removes_dot_dot,
    resolve_removes_dot_dot_at_the_end,
    resolve_of_a_path_that_does_not_exist_yet_keeps_its_existing_folders,
    resolve_removes_dot_dot_in_the_part_that_does_not_exist_yet,
    resolve_keeps_several_missing_parts_with_dot_dot_among_them,
    resolve_keeps_a_name_after_a_missing_part_though_it_exists_elsewhere,
    resolve_makes_nothing;
    resolve_follows_a_link_to_a_folder,
    resolve_of_a_link_itself_is_its_target,
    resolve_follows_a_link_for_a_path_that_does_not_exist_yet,
    resolve_takes_dot_dot_after_a_link_from_the_links_target,
    resolve_follows_a_link_after_a_missing_part_and_dot_dot,
    resolve_follows_a_chain_of_links,
    resolve_goes_on_from_above_the_target_after_a_link_and_dot_dot,
);
