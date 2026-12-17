// SPDX-License-Identifier: LicenseRef-Proprietary
//! The launcher of a program a test makes from a script's text
//! (`crates/testkit/src/program.rs`). It is copied beside the script under
//! the script's name and the ending the system runs, and it runs the
//! script by `sh` with the arguments it was handed, its standard streams
//! passed on, and ends with the status `sh` ended with. So a test's program
//! is a file the system starts as it starts any program, `stol` among them,
//! and its command line is the one it was started with.
//!
//! An argument that is a path in the long form a program may ask Windows
//! for (`\\?\C:\...`), as the server hands `stol` its threading, is handed
//! to the script in its plain form (`C:\...`): `sh` does not read the long
//! form, and a program such as `stol` reads both as one place.
//!
//! It is built by `crates/testkit/build.rs` with the compiler alone, and
//! uses the standard library only.

use std::ffi::OsString;
use std::process::{Command, exit};

/// `word` in the form `sh` reads: a path on a lettered disk in the long
/// form is given in its plain form, and anything else as it is.
fn plain(word: OsString) -> OsString {
    match word.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => OsString::from(rest),
        _ => word,
    }
}

fn main() {
    let Ok(me) = std::env::current_exe() else {
        eprintln!("the launcher cannot say where it is");
        exit(125);
    };
    let script = me.with_extension("");
    match Command::new("sh")
        .arg(&script)
        .args(std::env::args_os().skip(1).map(plain))
        .status()
    {
        Ok(status) => exit(status.code().unwrap_or(125)),
        Err(err) => {
            eprintln!("the launcher could not start sh for {}: {err}", script.display());
            exit(126);
        }
    }
}
