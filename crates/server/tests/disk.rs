// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The real disk behind the files port: what only a real disk can show.
//! What every `Files` must do is in `files_contract.rs`.
#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]

mod common;

use common::Scratch;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use thread_flow_ports::Files;
use thread_flow_server::disk::DiskFiles;
use thread_flow_testkit::place::{Locked, link};

// resolve.

/// The scratch folder's real place, in the form this system's programs
/// read: the place a resolve that follows the system's links names
/// (`Files::resolve`), as the test kit gives it.
fn real_place(scratch: &Scratch) -> std::path::PathBuf {
    thread_flow_testkit::place::real_place(scratch.path())
        .expect("the scratch folder has a real place")
}

#[test]
fn resolve_of_an_existing_folder_is_its_real_place() {
    let scratch = Scratch::new("disk-resolve-folder");
    fs::create_dir(scratch.join("in")).expect("the folder can be made");
    let real = DiskFiles
        .resolve(&scratch.join("in"))
        .expect("the folder resolves");
    assert_eq!(real, real_place(&scratch).join("in"));
}

/// `PROG-data-folder`, `PROG-options` (`--folder`): a folder whose path the
/// system has already made real, as the data folder is before the working
/// folder under it is resolved, resolves to that same place. On Windows the
/// system's real place is written in the long form (`\\?\C:\...`), and its
/// first part alone is no place: resolving it part by part fails there with
/// "Incorrect function", which stops every start of the server.
#[test]
fn resolve_of_a_place_the_system_made_real_is_that_place() {
    let scratch = Scratch::new("disk-resolve-real");
    fs::create_dir(scratch.join("work")).expect("the folder can be made");
    let made_real = fs::canonicalize(scratch.join("work")).expect("the system makes it real");

    let resolved = DiskFiles.resolve(&made_real).map_err(|err| err.to_string());

    assert_eq!(resolved, Ok(real_place(&scratch).join("work")));
}

#[test]
fn resolve_removes_a_dot_part() {
    let scratch = Scratch::new("disk-resolve-dot");
    let real = DiskFiles
        .resolve(&scratch.join("./a/./b.txt"))
        .expect("the path resolves");
    assert_eq!(real, real_place(&scratch).join("a/b.txt"));
}

#[test]
fn resolve_of_a_path_that_climbs_out_names_the_place_outside() {
    let scratch = Scratch::new("disk-resolve-climb");
    fs::create_dir(scratch.join("in")).expect("the folder can be made");
    let real = DiskFiles
        .resolve(&scratch.join("in/../../elsewhere"))
        .expect("the path resolves");
    let above = real_place(&scratch);
    let above = above.parent().expect("the scratch has a parent");
    assert_eq!(real, above.join("elsewhere"));
}

#[test]
fn resolve_follows_a_link_that_is_the_file_itself() {
    let scratch = Scratch::new("disk-resolve-file-link");
    fs::create_dir(scratch.join("in")).expect("the folder can be made");
    fs::write(scratch.join("secret.txt"), b"s").expect("the file can be written");
    link(scratch.join("secret.txt"), scratch.join("in/note.txt")).expect("the link can be made");
    let real = DiskFiles
        .resolve(&scratch.join("in/note.txt"))
        .expect("the path resolves");
    assert_eq!(real, real_place(&scratch).join("secret.txt"));
}

#[test]
fn resolve_of_a_link_that_loops_is_an_error() {
    let scratch = Scratch::new("disk-resolve-loop");
    link(scratch.join("b"), scratch.join("a")).expect("the link is made");
    link(scratch.join("a"), scratch.join("b")).expect("the link is made");
    assert!(DiskFiles.resolve(&scratch.join("a/x.txt")).is_err());
}

/// The port says every `..` and every link is followed: a `..` after a link
/// leaves the link's target, so the place is the file beside the target,
/// not the one beside the link, on every system.
///
/// What the system itself opens for the raw path differs by system, and is
/// measured here, not assumed: Unix follows the link first and opens the
/// file beside the target; Windows reads `..` by name first and opens the
/// file beside the link. The test holds that the system opened one of the
/// two, and that `resolve` names the file beside the target either way: on
/// Unix the two answers agree, and on Windows they differ, so there the
/// test shows that `resolve` keeps the port's rule against the system's own
/// reading.
#[test]
fn resolve_takes_dot_dot_after_a_link_from_the_links_target() {
    let scratch = Scratch::new("disk-resolve-link-dotdot");
    fs::create_dir(scratch.join("in")).expect("the folder can be made");
    fs::create_dir_all(scratch.join("out/deep")).expect("the folders can be made");
    let beside_the_target = b"beside the link's target".to_vec();
    let beside_the_link = b"beside the link".to_vec();
    fs::write(scratch.join("out/secret.txt"), &beside_the_target).expect("the file can be written");
    fs::write(scratch.join("in/secret.txt"), &beside_the_link).expect("the file can be written");
    link(scratch.join("out/deep"), scratch.join("in/link")).expect("the link can be made");
    let asked = scratch.join("in/link/../secret.txt");
    let opened = fs::read(&asked).expect("the system opens the raw path");

    let real = DiskFiles.resolve(&asked).expect("the path resolves");

    assert_eq!(
        (
            [beside_the_target.clone(), beside_the_link].contains(&opened),
            fs::read(&real).ok(),
            real,
        ),
        (
            true,
            Some(beside_the_target),
            real_place(&scratch).join("out/secret.txt"),
        )
    );
}

/// The port's resolve is "for a path that may not exist yet"; a relative
/// one is such a path.
#[test]
fn resolve_of_a_relative_path_that_does_not_exist_is_under_the_current_folder() {
    let here =
        thread_flow_testkit::place::real_place(".").expect("the current folder has a real place");
    let real = DiskFiles
        .resolve(Path::new("no-such-folder-for-the-disk-tests/x.txt"))
        .expect("a relative path that does not exist yet resolves");
    assert_eq!(real, here.join("no-such-folder-for-the-disk-tests/x.txt"));
}

#[test]
fn resolve_of_a_relative_path_that_exists_is_its_real_place() {
    let here =
        thread_flow_testkit::place::real_place(".").expect("the current folder has a real place");
    let real = DiskFiles
        .resolve(Path::new("Cargo.toml"))
        .expect("the package's own manifest resolves");
    assert_eq!(real, here.join("Cargo.toml"));
}

#[test]
fn resolve_through_a_file_as_a_folder_is_an_error() {
    let scratch = Scratch::new("disk-resolve-through-file");
    fs::write(scratch.join("file"), b"x").expect("the file can be written");
    let err = DiskFiles
        .resolve(&scratch.join("file/under.txt"))
        .expect_err("a file holds no path");
    assert_eq!(err.kind(), ErrorKind::NotADirectory);
}

// read and size.

#[test]
fn read_of_a_folder_is_an_error() {
    let scratch = Scratch::new("disk-read-folder");
    assert!(DiskFiles.read(scratch.path()).is_err());
}

#[test]
fn size_of_a_folder_is_an_error() {
    let scratch = Scratch::new("disk-size-folder");
    let err = DiskFiles
        .size(scratch.path())
        .expect_err("a folder has no size");
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
}

#[test]
fn size_follows_a_link_to_a_file() {
    let scratch = Scratch::new("disk-size-link");
    fs::write(scratch.join("real.txt"), b"12345").expect("the file can be written");
    link(scratch.join("real.txt"), scratch.join("link.txt")).expect("the link can be made");
    assert_eq!(
        DiskFiles
            .size(&scratch.join("link.txt"))
            .expect("the size is known"),
        5
    );
}

// write.

#[test]
fn write_leaves_no_part_file_beside_the_file() {
    let scratch = Scratch::new("disk-write-clean");
    DiskFiles
        .write(&scratch.join("note.txt"), b"new")
        .expect("the write works");
    assert_eq!(Scratch::names(scratch.path()), ["note.txt"]);
}

#[test]
fn a_write_over_a_file_leaves_the_new_content_and_nothing_else() {
    let scratch = Scratch::new("disk-write-over");
    fs::write(
        scratch.join("note.txt"),
        b"the old content, which is longer",
    )
    .expect("written");
    DiskFiles
        .write(&scratch.join("note.txt"), b"new")
        .expect("the write works");
    assert_eq!(
        fs::read(scratch.join("note.txt")).expect("the file is there"),
        b"new"
    );
    assert_eq!(Scratch::names(scratch.path()), ["note.txt"]);
}

#[test]
fn a_write_under_a_file_as_a_folder_fails() {
    let scratch = Scratch::new("disk-write-under-file");
    fs::write(scratch.join("file"), b"x").expect("the file can be written");
    assert!(
        DiskFiles
            .write(&scratch.join("file/note.txt"), b"new")
            .is_err()
    );
}

#[test]
fn a_write_under_a_file_as_a_folder_leaves_the_file_and_no_part_file() {
    let scratch = Scratch::new("disk-write-under-file-clean");
    fs::write(scratch.join("file"), b"x").expect("the file can be written");
    let _ = DiskFiles.write(&scratch.join("file/note.txt"), b"new");
    assert_eq!(Scratch::names(scratch.path()), ["file"]);
    assert_eq!(
        fs::read(scratch.join("file")).expect("the file is there"),
        b"x"
    );
}

#[test]
fn a_write_over_a_folder_fails() {
    let scratch = Scratch::new("disk-write-over-folder");
    fs::create_dir(scratch.join("taken")).expect("the folder can be made");
    assert!(DiskFiles.write(&scratch.join("taken"), b"new").is_err());
}

#[test]
fn a_write_over_a_folder_leaves_no_part_file() {
    let scratch = Scratch::new("disk-write-over-folder-clean");
    fs::create_dir(scratch.join("taken")).expect("the folder can be made");
    let _ = DiskFiles.write(&scratch.join("taken"), b"new");
    assert_eq!(Scratch::names(scratch.path()), ["taken"]);
}

#[test]
fn a_write_into_a_read_only_folder_fails_and_keeps_the_old_content() {
    let scratch = Scratch::new("disk-write-read-only");
    let folder = scratch.join("locked");
    fs::create_dir(&folder).expect("the folder can be made");
    fs::write(folder.join("note.txt"), b"old").expect("the file can be written");
    let locked = Locked::folder(&folder);
    let written = DiskFiles.write(&folder.join("note.txt"), b"new");
    drop(locked);
    assert!(written.is_err());
    assert_eq!(
        fs::read(folder.join("note.txt")).expect("the file is there"),
        b"old"
    );
    assert_eq!(Scratch::names(&folder), ["note.txt"]);
}

#[test]
fn a_write_to_the_root_is_refused_as_bad_input() {
    let err = DiskFiles
        .write(Path::new("/"), b"x")
        .expect_err("the root is no file");
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
}

#[test]
fn a_write_to_a_path_ending_in_dot_dot_is_refused_as_bad_input() {
    let scratch = Scratch::new("disk-write-dotdot");
    let err = DiskFiles
        .write(&scratch.join("a/.."), b"x")
        .expect_err("the path names no file");
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
}

// append.

#[test]
fn append_makes_the_folders_a_new_file_needs() {
    let scratch = Scratch::new("disk-append-folders");
    DiskFiles
        .append(&scratch.join("a/b/log.jsonl"), b"one\n")
        .expect("the append works");
    assert_eq!(
        fs::read(scratch.join("a/b/log.jsonl")).expect("the file is there"),
        b"one\n"
    );
}

#[test]
fn append_of_nothing_makes_an_empty_file() {
    let scratch = Scratch::new("disk-append-nothing");
    DiskFiles
        .append(&scratch.join("log.jsonl"), b"")
        .expect("the append works");
    assert_eq!(
        fs::read(scratch.join("log.jsonl")).expect("the file is there"),
        b""
    );
}

#[test]
fn an_append_under_a_file_as_a_folder_fails() {
    let scratch = Scratch::new("disk-append-under-file");
    fs::write(scratch.join("file"), b"x").expect("the file can be written");
    assert!(
        DiskFiles
            .append(&scratch.join("file/log.jsonl"), b"one\n")
            .is_err()
    );
}

#[test]
fn an_append_to_a_folder_fails() {
    let scratch = Scratch::new("disk-append-folder");
    assert!(DiskFiles.append(scratch.path(), b"one\n").is_err());
}

#[test]
fn an_append_into_a_read_only_folder_fails() {
    let scratch = Scratch::new("disk-append-read-only");
    let folder = scratch.join("locked");
    fs::create_dir(&folder).expect("the folder can be made");
    let locked = Locked::folder(&folder);
    let appended = DiskFiles.append(&folder.join("log.jsonl"), b"one\n");
    drop(locked);
    let err = appended.expect_err("the folder takes no new file");
    assert_eq!(err.kind(), ErrorKind::PermissionDenied);
}

#[test]
fn an_append_to_a_read_only_file_fails_and_changes_nothing() {
    let scratch = Scratch::new("disk-append-read-only-file");
    let file = scratch.join("log.jsonl");
    fs::write(&file, b"kept\n").expect("the file can be written");
    let mut rights = fs::metadata(&file).expect("its rights").permissions();
    rights.set_readonly(true);
    fs::set_permissions(&file, rights).expect("made read-only");
    assert!(DiskFiles.append(&file, b"more\n").is_err());
    assert_eq!(fs::read(&file).expect("the file is there"), b"kept\n");
}
