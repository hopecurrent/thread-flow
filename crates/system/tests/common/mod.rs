// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the part's test files share: a folder of a test's own, removed when
//! it is dropped, and a bounded wait.

#![allow(
    dead_code,
    reason = "each test file uses its own part of these helpers"
)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A folder of the test's own under the system's temporary folder, at its
/// real place, removed when dropped.
pub struct Scratch(PathBuf);

impl Scratch {
    /// A new, empty folder; `test` goes into its name.
    pub fn new(test: &str) -> Scratch {
        let root = std::env::temp_dir().join(format!(
            "thread-flow-system-{test}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&root).expect("the scratch folder can be made");
        Scratch(
            thread_flow_testkit::place::real_place(&root).expect("the scratch folder has a place"),
        )
    }

    /// A path inside the folder.
    pub fn join(&self, rest: &str) -> PathBuf {
        self.0.join(rest)
    }

    /// The folder.
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // A folder already gone is what the test wanted.
        drop(std::fs::remove_dir_all(&self.0));
    }
}

/// The longest a test waits for a program to end.
pub const WAIT: Duration = Duration::from_secs(10);

/// What the file `file` holds once it is there and ends with a new line,
/// waiting [`WAIT`] at most.
pub fn once_said(file: &Path) -> String {
    let began = Instant::now();
    loop {
        let said = std::fs::read_to_string(file).unwrap_or_default();
        if said.ends_with('\n') {
            return said.trim().to_owned();
        }
        assert!(began.elapsed() < WAIT, "{} was never said", file.display());
        std::thread::sleep(Duration::from_millis(5));
    }
}
