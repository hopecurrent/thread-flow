// SPDX-License-Identifier: LicenseRef-Proprietary
//! Banty, wholly faked for now: a relay that logs each message to a file in
//! the data folder and sends nothing anywhere. Banty ships no relay client yet.

use serde_json::json;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use thread_flow_core::ports::Banty;

/// The file's name, in the data folder.
pub const OUTBOX: &str = "banty-outbox.jsonl";

/// A stand-in relay: every message becomes one line of the outbox file.
#[derive(Clone, Debug)]
pub struct OutboxRelay {
    file: PathBuf,
}

impl OutboxRelay {
    /// A relay that logs to `file`.
    #[must_use]
    pub fn new(file: PathBuf) -> OutboxRelay {
        OutboxRelay { file }
    }
}

impl Banty for OutboxRelay {
    fn send(&mut self, to: &str, text: &str) -> io::Result<()> {
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut line =
            json!({ "to": to, "text": text, "sent": "nowhere: Banty is a stand-in" }).to_string();
        line.push('\n');
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.file)?;
        file.write_all(line.as_bytes())?;
        file.sync_data()
    }
}
