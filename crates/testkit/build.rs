// SPDX-License-Identifier: LicenseRef-Proprietary
//! Builds the launcher of a test's program (`launcher/main.rs`) with the
//! compiler that builds this crate, into the build's own folder, and names
//! its place to `src/program.rs` as `TESTKIT_LAUNCHER`. It is a program of
//! the standard library alone, so the compiler needs nothing but itself.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo::rerun-if-changed=launcher/main.rs");
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let Some(out) = std::env::var_os("OUT_DIR").map(PathBuf::from) else {
        println!("cargo::error=cargo did not name the build's folder");
        return;
    };
    let launcher = out.join(format!("launcher{}", std::env::consts::EXE_SUFFIX));
    let built = Command::new(rustc)
        .args([
            "--edition",
            "2024",
            "--crate-name",
            "launcher",
            "-C",
            "debuginfo=0",
        ])
        .arg("launcher/main.rs")
        .arg("-o")
        .arg(&launcher)
        .status();
    match built {
        Ok(status) if status.success() => {
            println!("cargo::rustc-env=TESTKIT_LAUNCHER={}", launcher.display());
        }
        Ok(status) => println!("cargo::error=the launcher did not build: {status}"),
        Err(err) => println!("cargo::error=the compiler did not start: {err}"),
    }
}
