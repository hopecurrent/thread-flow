// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The service's shape (`CORE-library`, `CORE-nowrite`): a library with no
//! process, no cli, and no socket, which writes no log.

use std::fs;
use std::path::Path;

/// The crate's own folder, where its manifest and its sources live.
fn crate_folder() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Every source file's text, under `src`.
fn sources() -> Vec<String> {
    fs::read_dir(crate_folder().join("src"))
        .expect("the source folder")
        .map(|entry| entry.expect("a source entry").path())
        .filter(|path| path.extension().is_some_and(|end| end == "rs"))
        .map(|path| fs::read_to_string(path).expect("a source file is text"))
        .collect()
}

#[test]
fn core_library_the_service_is_a_library_with_no_process_cli_or_socket() {
    let manifest = fs::read_to_string(crate_folder().join("Cargo.toml")).expect("the manifest");
    let outside = ["tokio", "hyper", "axum", "reqwest", "std::net"];
    assert!(!manifest.contains("[[bin]]"), "the service has a binary");
    assert!(
        !crate_folder().join("src/main.rs").exists(),
        "the service has a process to start"
    );
    outside.iter().for_each(|name| {
        assert!(!manifest.contains(name), "the service depends on {name}");
        assert!(
            sources().iter().all(|source| !source.contains(name)),
            "the service reaches {name}"
        );
    });
}

#[test]
fn core_nowrite_the_service_writes_no_log() {
    let writes = [
        "println!",
        "eprintln!",
        "print!",
        "dbg!",
        "tracing::",
        "log::",
    ];
    writes.iter().for_each(|call| {
        assert!(
            sources().iter().all(|source| !source.contains(call)),
            "the service calls {call}"
        );
    });
}
