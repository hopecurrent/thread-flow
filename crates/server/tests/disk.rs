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

// resolve.

#[test]
fn resolve_of_an_existing_folder_is_its_real_place() {
    let scratch = Scratch::new("disk-resolve-folder");
    fs::create_dir(scratch.join("in")).expect("the folder can be made");
    let real = DiskFiles
        .resolve(&scratch.join("in"))
        .expect("the folder resolves");
    assert_eq!(real, scratch.join("in"));
}

#[test]
fn resolve_removes_a_dot_part() {
    let scratch = Scratch::new("disk-resolve-dot");
    let real = DiskFiles
        .resolve(&scratch.join("./a/./b.txt"))
        .expect("the path resolves");
    assert_eq!(real, scratch.join("a/b.txt"));
}

#[test]
fn resolve_of_a_path_that_climbs_out_names_the_place_outside() {
    let scratch = Scratch::new("disk-resolve-climb");
    fs::create_dir(scratch.join("in")).expect("the folder can be made");
    let real = DiskFiles
        .resolve(&scratch.join("in/../../elsewhere"))
        .expect("the path resolves");
    let above = scratch.path().parent().expect("the scratch has a parent");
    assert_eq!(real, above.join("elsewhere"));
}

#[cfg(unix)]
#[test]
fn resolve_follows_a_link_that_is_the_file_itself() {
    let scratch = Scratch::new("disk-resolve-file-link");
    fs::create_dir(scratch.join("in")).expect("the folder can be made");
    fs::write(scratch.join("secret.txt"), b"s").expect("the file can be written");
    std::os::unix::fs::symlink(scratch.join("secret.txt"), scratch.join("in/note.txt"))
        .expect("the link can be made");
    let real = DiskFiles
        .resolve(&scratch.join("in/note.txt"))
        .expect("the path resolves");
    assert_eq!(real, scratch.join("secret.txt"));
}

#[cfg(unix)]
#[test]
fn resolve_of_a_link_that_loops_is_an_error() {
    let scratch = Scratch::new("disk-resolve-loop");
    std::os::unix::fs::symlink(scratch.join("b"), scratch.join("a")).expect("the link is made");
    std::os::unix::fs::symlink(scratch.join("a"), scratch.join("b")).expect("the link is made");
    assert!(DiskFiles.resolve(&scratch.join("a/x.txt")).is_err());
}

/// The port says every `..` and every link is followed. The disk follows
/// `..` as the system does: the folder above the link's target, not the
/// folder that holds the link.
#[cfg(unix)]
#[test]
fn resolve_takes_dot_dot_after_a_link_from_the_links_target() {
    let scratch = Scratch::new("disk-resolve-link-dotdot");
    fs::create_dir(scratch.join("in")).expect("the folder can be made");
    fs::create_dir_all(scratch.join("out/deep")).expect("the folders can be made");
    fs::write(scratch.join("out/secret.txt"), b"s").expect("the file can be written");
    std::os::unix::fs::symlink(scratch.join("out/deep"), scratch.join("in/link"))
        .expect("the link can be made");
    let asked = scratch.join("in/link/../secret.txt");
    // The system opens out/secret.txt for this path.
    assert_eq!(
        fs::read(&asked).expect("the system follows the path"),
        b"s",
        "the test's own premise"
    );
    let real = DiskFiles.resolve(&asked).expect("the path resolves");
    assert_eq!(real, scratch.join("out/secret.txt"));
}

/// The port's resolve is "for a path that may not exist yet"; a relative
/// one is such a path.
#[test]
fn resolve_of_a_relative_path_that_does_not_exist_is_under_the_current_folder() {
    let here = fs::canonicalize(".").expect("the current folder has a real place");
    let real = DiskFiles
        .resolve(Path::new("no-such-folder-for-the-disk-tests/x.txt"))
        .expect("a relative path that does not exist yet resolves");
    assert_eq!(real, here.join("no-such-folder-for-the-disk-tests/x.txt"));
}

#[test]
fn resolve_of_a_relative_path_that_exists_is_its_real_place() {
    let here = fs::canonicalize(".").expect("the current folder has a real place");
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
    assert_ne!(err.kind(), ErrorKind::NotFound);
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

#[cfg(unix)]
#[test]
fn size_follows_a_link_to_a_file() {
    let scratch = Scratch::new("disk-size-link");
    fs::write(scratch.join("real.txt"), b"12345").expect("the file can be written");
    std::os::unix::fs::symlink(scratch.join("real.txt"), scratch.join("link.txt"))
        .expect("the link can be made");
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

#[cfg(unix)]
#[test]
fn a_write_into_a_read_only_folder_fails_and_keeps_the_old_content() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("disk-write-read-only");
    let folder = scratch.join("locked");
    fs::create_dir(&folder).expect("the folder can be made");
    fs::write(folder.join("note.txt"), b"old").expect("the file can be written");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).expect("locked");
    let written = DiskFiles.write(&folder.join("note.txt"), b"new");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).expect("unlocked");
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

#[cfg(unix)]
#[test]
fn an_append_into_a_read_only_folder_fails() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("disk-append-read-only");
    let folder = scratch.join("locked");
    fs::create_dir(&folder).expect("the folder can be made");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).expect("locked");
    let appended = DiskFiles.append(&folder.join("log.jsonl"), b"one\n");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).expect("unlocked");
    let err = appended.expect_err("the folder takes no new file");
    assert_eq!(err.kind(), ErrorKind::PermissionDenied);
}

#[cfg(unix)]
#[test]
fn an_append_to_a_read_only_file_fails_and_changes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("disk-append-read-only-file");
    let file = scratch.join("log.jsonl");
    fs::write(&file, b"kept\n").expect("the file can be written");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).expect("locked");
    assert!(DiskFiles.append(&file, b"more\n").is_err());
    assert_eq!(fs::read(&file).expect("the file is there"), b"kept\n");
}
