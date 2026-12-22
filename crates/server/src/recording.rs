// SPDX-License-Identifier: LicenseRef-Proprietary
//! The model boundary the app records, with `--record-context DIR`: each
//! model request and its answer, whole, one file for each run in `DIR`,
//! numbered on from the recordings already there. It is not the log: a log
//! line holds no body (`LOG-network-clean`), so a recording is its own
//! artifact, as a tape is (`RECORD-not-log`). Off by default, and the app
//! records nothing without the flag (`RECORD-flag`).
//!
//! The mechanism is the wire's own: [`thread_flow_inference::Recording`]
//! wraps the transport the program already sends through, so every request
//! the model door makes — a run's turn and the warm-up alike — passes
//! through here, whole, with no proxy in front of the model.

use crate::log::{Level, PROGRAM};
use crate::run::note;
use crate::trace::wrote;
use serde_json::{Value, json};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};
use thread_flow_inference::{Keep, Reply, Request};
use thread_flow_system::make_private_folder;

/// The end of each recording file's name.
pub const RECORD_SUFFIX: &str = "jsonl";

/// The next recording's file in `folder`, numbered on from the recordings
/// already there, as a tape's folder is numbered on from the tapes there.
fn next_file(folder: &Path) -> io::Result<(u64, PathBuf)> {
    let mut last = 0;
    for entry in fs::read_dir(folder)? {
        let name = entry?.file_name();
        last = last.max(
            name.to_str()
                .and_then(|name| name.strip_suffix(RECORD_SUFFIX))
                .and_then(|name| name.strip_suffix('.'))
                .and_then(|name| name.parse().ok())
                .unwrap_or(0),
        );
    }
    let number = last + 1;
    Ok((number, folder.join(format!("{number:06}.{RECORD_SUFFIX}"))))
}

/// A body as JSON when it is JSON, and as the text it is when it is not, so
/// a recording holds the request and the answer whole whatever they hold.
fn parsed(body: &str) -> Value {
    serde_json::from_str(body).unwrap_or_else(|_| Value::String(body.to_owned()))
}

/// One recording being kept: one file for each run, holding each model
/// request and its answer, whole, one line each.
#[derive(Debug)]
pub struct Recorder {
    file: Mutex<File>,
}

impl Recorder {
    /// Begins a recording in `folder`, one file for this run, numbered on
    /// from the recordings already there. The folder is made open to the
    /// person's account alone, since a recording holds what the person and
    /// the model wrote (`RECORD-folder`). The log says which recording began.
    ///
    /// # Errors
    ///
    /// When the device refuses the folder or the file.
    pub fn begin(folder: &Path) -> io::Result<Recorder> {
        make_private_folder(folder)?;
        let (number, path) = next_file(folder)?;
        let file = OpenOptions::new()
            .create_new(true)
            .append(true)
            .open(path)?;
        wrote!(info, target: PROGRAM, event = "context.started", recording = number);
        Ok(Recorder {
            file: Mutex::new(file),
        })
    }

    /// Adds one model request and its answer to the recording, whole: the
    /// model, the messages and the tool schemas the request holds, the
    /// answer the model gave, and the time each took (`RECORD-whole`). No
    /// header, secret, token, password, or key is kept (`RECORD-secret`).
    ///
    /// # Errors
    ///
    /// When the device refuses the write.
    pub fn keep(
        &self,
        request: &Request,
        reply: &Result<Reply, String>,
        took: Duration,
    ) -> io::Result<()> {
        let ms = u64::try_from(took.as_millis()).unwrap_or(u64::MAX);
        let at = humantime::format_rfc3339(SystemTime::now()).to_string();
        let kept = json!({
            "at": at,
            "ms": ms,
            "url": request.url.as_str(),
            "request": parsed(&request.body),
            "reply": match reply {
                Ok(reply) => json!({"status": reply.status, "body": parsed(&reply.body)}),
                Err(why) => json!({"error": why.as_str()}),
            },
        });
        let line = serde_json::to_string(&kept).map_err(io::Error::other)?;
        let mut file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        writeln!(file, "{line}")
    }

    /// The sink a [`thread_flow_inference::Recording`] transport tells of
    /// each request and its answer. A recording that cannot be written is
    /// said in the log and stops nothing: the recording is not the run.
    #[must_use]
    pub fn sink(self: &Arc<Self>) -> Keep {
        let recorder = Arc::clone(self);
        Arc::new(move |request, reply, took| {
            if let Err(err) = recorder.keep(request, reply, took) {
                note(
                    Level::Error,
                    &format!("the recording lost a request: {err}"),
                );
            }
        })
    }
}
