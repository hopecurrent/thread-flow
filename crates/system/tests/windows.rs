// SPDX-License-Identifier: LicenseRef-Proprietary
#![cfg_attr(not(windows), allow(missing_docs))]
#![cfg(windows)]
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What Windows alone does for a file only this account reads
//! (`design/decisions/0026-the-windows-file-calls-windows-itself.md`;
//! `design/seams/system.md`, "Known differences"): the access list a private
//! file gets, a folder narrowed with what inside takes its entries from it,
//! why a file is not private as a value, a link at the end of a path and
//! one above it, and the long form of a path. The tests every system shares
//! are in `private.rs`.
//!
//! An access list is read back by PowerShell's `Get-Acl`, which comes with
//! Windows, with each account named by its SID and this account as `me`, so
//! the words hold in any language and for any account.

mod common;

use std::io::{ErrorKind, Read as _, Write as _};
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::Scratch;
use thread_flow_system::{
    Cause, NotPrivate, is_private, make_new_private_folder, make_private_file, make_private_folder,
    open_private_file,
};
use thread_flow_testkit::place::{let_others_read, shared_folder};

/// The access list of `path` as `Get-Acl` reads it: `protected` when it
/// takes no entries from the folder above, then each entry as
/// `WHO:RIGHTS:HOW`, `WHO` a SID or `me`, `HOW` `own` or `taken`.
const READ_ACL: &str = r#"
$path = $args[0]
$me = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$acl = Get-Acl -LiteralPath $path
if ($acl.AreAccessRulesProtected) { 'protected' } else { 'open' }
foreach ($rule in $acl.Access) {
    $who = $rule.IdentityReference.Translate([System.Security.Principal.SecurityIdentifier]).Value
    if ($who -eq $me) { $who = 'me' }
    $how = if ($rule.IsInherited) { 'taken' } else { 'own' }
    "${who}:$($rule.FileSystemRights):$how"
}
"#;

/// The access list of `path`, one line for each part, as [`READ_ACL`] says.
fn access_list(path: &Path) -> Vec<String> {
    let out = Command::new("powershell")
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!("& {{{READ_ACL}}} '{}'", path.display()))
        .stdin(Stdio::null())
        .output()
        .expect("PowerShell runs");
    assert!(
        out.status.success(),
        "Get-Acl read no list of {}: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// A junction at `at` to the folder `target`, made by `cmd`'s `mklink /J`,
/// which needs no privilege, unlike a link.
fn junction(target: &Path, at: &Path) {
    let made = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(at)
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .expect("cmd runs");
    assert!(made.success(), "the junction {} is made", at.display());
}

/// The cause of the refusal `err` holds, and its line to run.
fn why(err: &std::io::Error) -> (Cause, Option<String>) {
    let not = NotPrivate::of(err).expect("the refusal says why");
    (not.cause(), not.fix().map(str::to_owned))
}

/// Decision 0026, point 4: a private file is made with a protected access
/// list of one entry, this account's full control, given to it directly.
#[test]
fn a_private_file_has_one_protected_entry_for_this_account() {
    let scratch = Scratch::new("win-one-entry");
    let file = scratch.join("token");

    drop(make_private_file(&file).expect("the file is made"));

    assert_eq!(
        access_list(&file),
        vec![String::from("protected"), String::from("me:FullControl:own")]
    );
}

/// `make_new_private_folder` takes no folder that is there, whatever made
/// it: one made private before is no exception.
#[test]
fn a_new_private_folder_is_not_made_over_a_private_one() {
    let scratch = Scratch::new("win-new-over-private");
    let folder = scratch.join("dumps");
    make_new_private_folder(&folder).expect("the folder is made");

    let again = make_new_private_folder(&folder).map_err(|err| err.kind());

    assert_eq!(again, Err(ErrorKind::AlreadyExists));
}

/// `design/seams/system.md`, "A folder that is there, narrowed": a folder
/// made the ordinary way and shared, with a file in it that takes its
/// entries from it, comes out with one entry each, and both private.
#[test]
fn a_shared_folder_narrowed_narrows_the_file_inside_it() {
    let scratch = Scratch::new("win-narrow");
    let folder = scratch.join("data");
    shared_folder(&folder);
    let file = folder.join("token");
    std::fs::write(&file, b"x").expect("written as any file is");
    let before = is_private(&file).ok();

    make_private_folder(&folder).expect("the folder is narrowed");

    assert_eq!(
        (before, is_private(&file).ok(), access_list(&file)),
        (
            Some(false),
            Some(true),
            vec![String::from("open"), String::from("me:FullControl:taken")]
        )
    );
}

/// Decision 0026, "Known differences": a file written the plain way into a
/// private folder, whose one entry it takes from the folder, is private.
#[test]
fn a_file_written_plainly_into_a_private_folder_is_private() {
    let scratch = Scratch::new("win-plain-write");
    let folder = scratch.join("logs");
    make_private_folder(&folder).expect("the folder is made");
    let file = folder.join("today.jsonl");

    std::fs::write(&file, b"a line\n").expect("written as any file is");

    assert_eq!(is_private(&file).ok(), Some(true));
}

/// `PROG-env-file`: a file made the ordinary way in a shared folder is
/// refused because of the entries it takes from above, and the line that
/// mends it is an `icacls` line.
#[test]
fn a_file_made_the_ordinary_way_is_refused_for_entries_taken_from_above() {
    let scratch = Scratch::new("win-from-above");
    let shared = scratch.join("shared");
    shared_folder(&shared);
    let file = shared.join("env");
    std::fs::write(&file, b"A_KEY=made-up").expect("written as any file is");

    let err = open_private_file(&file).expect_err("the file is refused");

    let (cause, fix) = why(&err);
    assert_eq!(
        (cause, fix.map(|fix| fix.starts_with("icacls "))),
        (Cause::TakenFromAbove, Some(true))
    );
}

/// An entry given directly to another account makes a file open to others,
/// and the line that mends it removes that entry.
#[test]
fn another_accounts_own_entry_is_refused_and_its_line_removes_it() {
    let scratch = Scratch::new("win-own-entry");
    let file = scratch.join("env");
    make_private_file(&file)
        .expect("the file is made")
        .write_all(b"A_KEY=made-up")
        .expect("written");
    let_others_read(&file);

    let err = open_private_file(&file).expect_err("the file is refused");

    let (cause, fix) = why(&err);
    assert_eq!(
        (
            cause,
            fix.as_deref().map(|fix| fix.contains("/remove:g")),
            fix.as_deref().map(|fix| fix.contains("\"*S-1-5-32-545\""))
        ),
        (Cause::OpenToOthers, Some(true), Some(true))
    );
}

/// The `icacls` line of a refusal, run as a person runs it in a command
/// prompt, makes the file private.
#[test]
fn the_line_of_a_refusal_makes_the_file_private() {
    let scratch = Scratch::new("win-line-mends");
    let shared = scratch.join("shared");
    shared_folder(&shared);
    let file = shared.join("env");
    std::fs::write(&file, b"A_KEY=made-up").expect("written as any file is");
    let err = open_private_file(&file).expect_err("the file is refused");
    let (_, fix) = why(&err);

    let ran = Command::new("cmd")
        .arg("/C")
        .raw_arg(fix.expect("a line mends it"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .expect("cmd runs");

    assert_eq!(
        (ran.success(), is_private(&file).ok()),
        (true, Some(true))
    );
}

/// `design/seams/system.md`, "A link at the end of the path": a junction
/// at the path is itself refused, as a link, and no line mends it.
#[test]
fn a_junction_at_the_path_is_refused_as_a_link() {
    let scratch = Scratch::new("win-junction-at");
    let target = scratch.join("target");
    make_private_folder(&target).expect("the folder is made");
    let at = scratch.join("at");
    junction(&target, &at);

    let err = make_private_folder(&at).expect_err("the junction is refused");

    assert_eq!(why(&err), (Cause::Link, None));
}

/// A junction in the path above a private file is followed: the file at
/// the end is checked and opened.
#[test]
fn a_junction_above_a_private_file_is_followed() {
    let scratch = Scratch::new("win-junction-above");
    let target = scratch.join("target");
    make_private_folder(&target).expect("the folder is made");
    make_private_file(&target.join("token"))
        .expect("the file is made")
        .write_all(b"a made-up token")
        .expect("written");
    let above = scratch.join("above");
    junction(&target, &above);
    let mut read = String::new();

    open_private_file(&above.join("token"))
        .expect("the file is opened through the junction")
        .read_to_string(&mut read)
        .expect("read");

    assert_eq!(read, "a made-up token");
}

/// A folder at a file's path is not a plain file.
#[test]
fn a_folder_opened_as_a_private_file_is_not_plain() {
    let scratch = Scratch::new("win-not-plain");
    let folder = scratch.join("folder");
    make_private_folder(&folder).expect("the folder is made");

    let err = open_private_file(&folder).expect_err("the folder is refused");

    assert_eq!(why(&err), (Cause::NotPlain, None));
}

/// `path` in Windows' verbatim form, `\\?\` and the whole path.
fn verbatim(path: &Path) -> PathBuf {
    PathBuf::from(format!(r"\\?\{}", path.display()))
}

/// A path in the verbatim form, as the hub gives one, is made, checked and
/// opened as any other.
#[test]
fn a_path_in_the_verbatim_form_works() {
    let scratch = Scratch::new("win-verbatim");
    let folder = verbatim(&scratch.join("data"));
    make_private_folder(&folder).expect("the folder is made");
    let file = folder.join("token");
    make_private_file(&file)
        .expect("the file is made")
        .write_all(b"a made-up token")
        .expect("written");
    let mut read = String::new();

    open_private_file(&file)
        .expect("the file is opened")
        .read_to_string(&mut read)
        .expect("read");

    assert_eq!(
        (is_private(&folder).ok(), is_private(&file).ok(), read),
        (Some(true), Some(true), String::from("a made-up token"))
    );
}

/// A folder deeper than 260 characters, made in the plain form a person
/// types, holds a private file that is checked and opened.
#[test]
fn a_path_longer_than_260_characters_works() {
    let scratch = Scratch::new("win-long");
    let folder = scratch
        .path()
        .join("a-folder-name-of-sixty-characters-made-up-for-a-long-path-01")
        .join("a-folder-name-of-sixty-characters-made-up-for-a-long-path-02")
        .join("a-folder-name-of-sixty-characters-made-up-for-a-long-path-03")
        .join("a-folder-name-of-sixty-characters-made-up-for-a-long-path-04")
        .join("a-folder-name-of-sixty-characters-made-up-for-a-long-path-05");
    make_private_folder(&folder).expect("the folder is made");
    let file = folder.join("token");
    make_private_file(&file)
        .expect("the file is made")
        .write_all(b"a made-up token")
        .expect("written");
    let mut read = String::new();

    open_private_file(&file)
        .expect("the file is opened")
        .read_to_string(&mut read)
        .expect("read");

    assert_eq!(
        (
            file.as_os_str().len() > 260,
            is_private(&file).ok(),
            read
        ),
        (true, Some(true), String::from("a made-up token"))
    );
}

/// The id Windows gives its own kernel's process, which this account may
/// not open, so the process table says 0 for its start.
const THE_SYSTEMS_OWN: u32 = 4;

/// `design/seams/system.md`, "A start time the system does not say": a
/// process this account may not open is known, with no start time, and is
/// never ended in its name: `Known::end` says `NotFound`.
#[test]
fn a_process_whose_start_is_not_said_has_none_and_is_never_ended() {
    let process = thread_flow_system::known(THE_SYSTEMS_OWN).expect("the system's process runs");

    let ended = process.end().map_err(|err| err.kind());

    assert_eq!((process.started(), ended), (None, Err(ErrorKind::NotFound)));
}

/// The environment of `pairs`, as `app_data_folder` reads one.
fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<std::ffi::OsString> {
    let pairs: Vec<(String, String)> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    move |name| {
        pairs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into())
    }
}

/// `PROG-data-default`: on Windows apps keep a person's data in `%APPDATA%`.
#[test]
fn the_folder_of_apps_data_is_appdata() {
    let env = env_of(&[("APPDATA", r"C:\Users\p\AppData\Roaming"), ("HOME", "/home/p")]);

    let folder = thread_flow_system::app_data_folder(&env);

    assert_eq!(folder, Ok(PathBuf::from(r"C:\Users\p\AppData\Roaming")));
}

/// `HOME` and `XDG_DATA_HOME` do not stand in for `%APPDATA%`, which is
/// the variable named when it is not set.
#[test]
fn without_appdata_there_is_no_folder_of_apps_data() {
    let env = env_of(&[("HOME", "/home/p"), ("XDG_DATA_HOME", "/x")]);

    let folder = thread_flow_system::app_data_folder(&env);

    assert_eq!(folder, Err("APPDATA"));
}

/// An empty `%APPDATA%` counts as not set.
#[test]
fn an_empty_appdata_counts_as_not_set() {
    let env = env_of(&[("APPDATA", "")]);

    let folder = thread_flow_system::app_data_folder(&env);

    assert_eq!(folder, Err("APPDATA"));
}
