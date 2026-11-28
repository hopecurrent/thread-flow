// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The fakes (`src/fakes.rs`) and the ports they fill (`src/ports.rs`): each
//! fake does what its port says, logs every request, and refuses when told
//! to (the spec's `design-fake-and-contract-test-per-port`).
#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]

mod common;

use common::Seeded;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};
use thread_flow_ports::host::ToHost;
use thread_flow_ports::{Banty, Clock, Files, ModelHost};
use thread_flow_service::fakes::{
    FakeBanty, FileRequest, FixedClock, MemoryFiles, RecordingHost, normalize,
};
use thread_flow_service::sessions::rfc3339;

fn stop(run: &str) -> ToHost {
    ToHost::Stop {
        run: run.to_owned(),
    }
}

#[test]
fn fixed_clock_new_says_the_time_it_was_given() {
    let then = SystemTime::UNIX_EPOCH + Duration::from_secs(5);
    assert_eq!(FixedClock::new(then).now(), then);
}

#[test]
fn fixed_clock_stands_still_between_reads() {
    let clock = FixedClock::at_the_first_build();
    assert_eq!(clock.now(), clock.now());
}

#[test]
fn fixed_clock_at_the_first_build_is_noon_utc_on_2026_11_21() {
    let clock = FixedClock::at_the_first_build();
    assert_eq!(rfc3339(clock.now()), "2026-11-21T12:00:00Z");
}

#[test]
fn fixed_clock_tick_moves_the_clock_on_by_that_much() {
    let clock = FixedClock::new(SystemTime::UNIX_EPOCH);
    clock.tick(Duration::from_secs(90));
    clock.tick(Duration::from_secs(1));
    assert_eq!(
        clock.now(),
        SystemTime::UNIX_EPOCH + Duration::from_secs(91)
    );
}

#[test]
fn memory_files_new_holds_nothing_and_saw_nothing() {
    let files = MemoryFiles::new();
    assert_eq!(files.get("/a"), None);
    assert_eq!(files.text("/a"), "");
    assert!(files.requests().is_empty());
}

#[test]
fn memory_files_put_gives_a_file_back_through_get_text_read_and_size() {
    let files = MemoryFiles::new();
    files.put("/a/b.txt", b"hello");
    assert_eq!(files.get("/a/b.txt"), Some(b"hello".to_vec()));
    assert_eq!(files.text("/a/b.txt"), "hello");
    assert_eq!(
        files
            .read(Path::new("/a/b.txt"))
            .expect("the file is there"),
        b"hello"
    );
    assert_eq!(
        files
            .size(Path::new("/a/b.txt"))
            .expect("the file is there"),
        5
    );
}

#[test]
fn memory_files_put_is_not_logged_as_a_request() {
    let files = MemoryFiles::new();
    files.put("/a", b"x");
    files.link("/l", "/a");
    files.refuse("/r");
    let _ = files.get("/a");
    assert!(files.requests().is_empty());
}

#[test]
fn memory_files_read_of_a_missing_file_is_not_found() {
    let files = MemoryFiles::new();
    let err = files.read(Path::new("/none")).expect_err("no such file");
    assert_eq!(err.kind(), ErrorKind::NotFound);
}

#[test]
fn memory_files_size_of_a_missing_file_is_not_found() {
    let files = MemoryFiles::new();
    let err = files.size(Path::new("/none")).expect_err("no such file");
    assert_eq!(err.kind(), ErrorKind::NotFound);
}

#[test]
fn memory_files_write_puts_the_bytes_in_place_of_the_file() {
    let mut files = MemoryFiles::new();
    files.put("/a", b"old and long");
    files.write(Path::new("/a"), b"new").expect("it writes");
    assert_eq!(files.text("/a"), "new");
}

#[test]
fn memory_files_append_makes_the_file_then_adds_to_its_end() {
    let mut files = MemoryFiles::new();
    files
        .append(Path::new("/log"), b"one\n")
        .expect("it appends");
    files
        .append(Path::new("/log"), b"two\n")
        .expect("it appends");
    assert_eq!(files.text("/log"), "one\ntwo\n");
}

#[test]
fn memory_files_resolve_follows_dot_and_dot_dot() {
    let files = MemoryFiles::new();
    let real = files
        .resolve(Path::new("/work/a/./../b.txt"))
        .expect("it resolves");
    assert_eq!(real, PathBuf::from("/work/b.txt"));
}

#[test]
fn memory_files_resolve_gives_a_path_that_does_not_exist_yet() {
    let files = MemoryFiles::new();
    let real = files
        .resolve(Path::new("/work/new/file.txt"))
        .expect("it resolves");
    assert_eq!(real, PathBuf::from("/work/new/file.txt"));
}

#[test]
fn memory_files_resolve_follows_a_link_to_its_target() {
    let files = MemoryFiles::new();
    files.link("/work/out", "/etc");
    let real = files
        .resolve(Path::new("/work/out/passwd"))
        .expect("it resolves");
    assert_eq!(real, PathBuf::from("/etc/passwd"));
    let itself = files.resolve(Path::new("/work/out")).expect("it resolves");
    assert_eq!(itself, PathBuf::from("/etc"));
}

#[test]
fn memory_files_resolve_follows_a_link_reached_through_dot_dot() {
    let files = MemoryFiles::new();
    files.link("/work/out", "/etc");
    let real = files
        .resolve(Path::new("/work/sub/../out/x"))
        .expect("it resolves");
    assert_eq!(real, PathBuf::from("/etc/x"));
}

#[test]
fn memory_files_resolve_takes_a_dot_dot_after_a_link_from_the_links_target() {
    let files = MemoryFiles::new();
    files.link("/work/out", "/etc/sub");
    let real = files
        .resolve(Path::new("/work/out/../x"))
        .expect("it resolves");
    assert_eq!(real, PathBuf::from("/etc/x"));
}

#[test]
fn memory_files_refuse_makes_every_step_on_the_path_fail() {
    let mut files = MemoryFiles::new();
    files.put("/a", b"x");
    files.refuse("/a");
    let path = Path::new("/a");
    [
        files.resolve(path).map(|_| ()).expect_err("refused").kind(),
        files.read(path).map(|_| ()).expect_err("refused").kind(),
        files.size(path).map(|_| ()).expect_err("refused").kind(),
        files.write(path, b"y").expect_err("refused").kind(),
        files.append(path, b"y").expect_err("refused").kind(),
    ]
    .into_iter()
    .for_each(|kind| {
        assert_eq!(kind, ErrorKind::PermissionDenied);
    });
    assert_eq!(files.text("/a"), "x", "a refused step changes nothing");
}

#[test]
fn memory_files_refuse_leaves_other_paths_alone() {
    let mut files = MemoryFiles::new();
    files.refuse("/a");
    files.write(Path::new("/b"), b"y").expect("it writes");
    assert_eq!(files.text("/b"), "y");
}

#[test]
fn memory_files_logs_every_request_in_order_even_the_refused() {
    let mut files = MemoryFiles::new();
    files.refuse("/no");
    let _ = files.resolve(Path::new("/a"));
    let _ = files.read(Path::new("/a"));
    let _ = files.size(Path::new("/a"));
    let _ = files.write(Path::new("/a"), b"1");
    let _ = files.append(Path::new("/a"), b"2");
    let _ = files.write(Path::new("/no"), b"3");
    assert_eq!(
        files.requests(),
        vec![
            FileRequest::Resolve(PathBuf::from("/a")),
            FileRequest::Read(PathBuf::from("/a")),
            FileRequest::Size(PathBuf::from("/a")),
            FileRequest::Write(PathBuf::from("/a")),
            FileRequest::Append(PathBuf::from("/a")),
            FileRequest::Write(PathBuf::from("/no")),
        ]
    );
}

#[test]
fn memory_files_a_clone_shares_the_device() {
    let files = MemoryFiles::new();
    let mut taken = files.clone();
    taken.write(Path::new("/a"), b"x").expect("it writes");
    assert_eq!(files.text("/a"), "x");
    assert_eq!(files.requests().len(), 1);
}

#[test]
fn memory_files_text_reads_bytes_that_are_not_utf8_without_failing() {
    let files = MemoryFiles::new();
    files.put("/a", b"ok\xff");
    assert!(files.text("/a").starts_with("ok"));
}

#[test]
fn normalize_resolves_dot_and_dot_dot() {
    [
        ("/a/b/../c", "/a/c"),
        ("/a/./b", "/a/b"),
        ("/a/b/..", "/a"),
        ("/a/b/../../c", "/c"),
        ("/a//b/", "/a/b"),
        ("/", "/"),
        ("a/b", "a/b"),
    ]
    .into_iter()
    .for_each(|(path, plain)| {
        assert_eq!(normalize(Path::new(path)), PathBuf::from(plain), "{path}");
    });
}

#[test]
fn normalize_never_climbs_above_the_root() {
    assert_eq!(normalize(Path::new("/../../etc")), PathBuf::from("/etc"));
    assert_eq!(normalize(Path::new("/a/../../..")), PathBuf::from("/"));
}

#[test]
fn normalize_leaves_no_dot_or_dot_dot_and_is_stable() {
    let parts = ["a", "b", "..", ".", "c d", "é", "..", "x.txt"];
    let mut seeded = Seeded::new(11);
    (0..500).for_each(|_| {
        let mut path = String::from("/");
        (0..seeded.below(9)).for_each(|_| {
            path.push_str(parts[seeded.below(parts.len())]);
            path.push('/');
        });
        let plain = normalize(Path::new(&path));
        assert!(plain.is_absolute(), "{path}");
        assert!(
            plain
                .components()
                .all(|c| !matches!(c, Component::ParentDir | Component::CurDir)),
            "{path} became {plain:?}"
        );
        assert_eq!(normalize(&plain), plain, "{path}");
    });
}

#[test]
fn fake_banty_new_has_sent_nothing() {
    assert!(FakeBanty::new().sent().is_empty());
}

#[test]
fn fake_banty_logs_each_message_in_order() {
    let mut banty = FakeBanty::new();
    banty.send("bob", "hi").expect("the relay is up");
    banty.send("eve", "yo").expect("the relay is up");
    assert_eq!(
        banty.sent(),
        vec![
            (String::from("bob"), String::from("hi")),
            (String::from("eve"), String::from("yo"))
        ]
    );
}

#[test]
fn fake_banty_go_down_refuses_and_sends_nothing() {
    let mut banty = FakeBanty::new();
    banty.go_down();
    let err = banty.send("bob", "hi").expect_err("the relay is down");
    assert_eq!(err.kind(), ErrorKind::NotConnected);
    assert!(banty.sent().is_empty());
}

#[test]
fn fake_banty_a_clone_shares_the_relay() {
    let banty = FakeBanty::new();
    let mut taken = banty.clone();
    taken.send("bob", "hi").expect("the relay is up");
    assert_eq!(banty.sent().len(), 1);
    banty.go_down();
    assert!(taken.send("bob", "again").is_err());
}

#[test]
fn recording_host_new_was_sent_nothing() {
    assert!(RecordingHost::new().records().is_empty());
}

#[test]
fn recording_host_records_each_record_in_order() {
    let mut host = RecordingHost::new();
    host.send(&stop("card-1")).expect("the host is up");
    host.send(&stop("card-2")).expect("the host is up");
    assert_eq!(host.records(), vec![stop("card-1"), stop("card-2")]);
    assert_eq!(host.records().len(), 2, "records leaves them in place");
}

#[test]
fn recording_host_take_gives_the_records_and_leaves_none() {
    let mut host = RecordingHost::new();
    host.send(&stop("card-1")).expect("the host is up");
    assert_eq!(host.take(), vec![stop("card-1")]);
    assert!(host.records().is_empty());
    assert!(host.take().is_empty());
}

#[test]
fn recording_host_go_down_refuses_and_records_nothing() {
    let mut host = RecordingHost::new();
    host.go_down();
    let err = host.send(&stop("card-1")).expect_err("the host is down");
    assert_eq!(err.kind(), ErrorKind::BrokenPipe);
    assert!(host.records().is_empty());
}

#[test]
fn recording_host_a_clone_shares_what_was_sent() {
    let host = RecordingHost::new();
    let mut taken = host.clone();
    taken.send(&stop("card-1")).expect("the host is up");
    assert_eq!(host.records(), vec![stop("card-1")]);
}
