// SPDX-License-Identifier: LicenseRef-Proprietary
//! The launcher of a program a test makes from a script's text
//! (`crates/testkit/src/program.rs`). It is copied beside the script under
//! the script's name and the ending the system runs, and it runs the
//! script by `sh` with the arguments it was handed, its standard streams
//! passed on, and ends with the status `sh` ended with. So a test's program
//! is a file the system starts as it starts any program, `stol` among them,
//! and its command line is the one it was started with.
//!
//! It is built by `crates/testkit/build.rs` with the compiler alone, and
//! uses the standard library only.

use std::process::{Command, exit};

fn main() {
    let Ok(me) = std::env::current_exe() else {
        eprintln!("the launcher cannot say where it is");
        exit(125);
    };
    let script = me.with_extension("");
    match Command::new("sh")
        .arg(&script)
        .args(std::env::args_os().skip(1))
        .status()
    {
        Ok(status) => exit(status.code().unwrap_or(125)),
        Err(err) => {
            eprintln!("the launcher could not start sh for {}: {err}", script.display());
            exit(126);
        }
    }
}
