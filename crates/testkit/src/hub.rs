// SPDX-License-Identifier: LicenseRef-Proprietary
//! An app-level fixture: the real hub, in this process, over a named model,
//! a working folder, a data folder and a tape (`crates/server/src/run.rs`;
//! `CORE-door`).
//!
//! The other test scenery plays a core over the fakes ([`crate::scenario`])
//! or lifts one part ([`crate::program`]). This one starts the whole program
//! the way the desktop shell holds it — the composition root opened with no
//! listener — and hands the caller what a screen and a person read: the
//! protocol client (intents in, views out), the token its door opens to, and
//! readers for the log, the trace and the tape.
//!
//! The log is a thing of the process: the hub's lines are written by threads
//! of its own, so this installs one subscriber for the whole test binary and
//! keeps every line it writes. A test that starts one hub reads that hub's
//! lines; a test that starts two reads both, and says which it means by the
//! line's own fields.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::Value;
use thread_flow_ports::host::Model;
use thread_flow_server::args::Options;
use thread_flow_server::log::{FileSlot, Level, Trace};
use thread_flow_server::run::{self, Door};
use thread_flow_server::tapes::{TAPE_FILE, TAPE_FOLDER};
use thread_flow_service::tape::Tape;

/// The lines the log wrote, kept where a test can read them.
#[derive(Clone, Default)]
struct Sink(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .expect("no test panics holding the log's lock")
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The log's subscriber for the whole test binary, installed once, and the
/// lines it keeps. The file slot is shared so a hub's own start fills it
/// with that hub's day's file, as the program does (`LOG-stream`).
fn logging() -> (FileSlot, Sink) {
    static LOGGING: OnceLock<(FileSlot, Sink)> = OnceLock::new();
    LOGGING
        .get_or_init(|| {
            let slot = FileSlot::default();
            let sink = Sink::default();
            let out = sink.clone();
            let lines = thread_flow_server::log::subscriber(
                Level::Verbose,
                Trace::WithNetwork,
                move || out.clone(),
                slot.clone(),
            );
            // The first hub's subscriber stands for the process; a later
            // install finds one already there and keeps it.
            drop(tracing::subscriber::set_global_default(lines));
            (slot, sink)
        })
        .clone()
}

/// The real hub, running in this process: the composition root opened with
/// no listener, keeping a tape of everything that crosses the service's edge.
pub struct Hub {
    door: Door,
    token: String,
    sink: Sink,
    data: PathBuf,
}

impl Hub {
    /// Starts the hub over `model`, the working folder `folder` and the data
    /// folder `data`, keeping a tape under `data/tapes`.
    ///
    /// # Panics
    ///
    /// When the hub cannot start: the test cannot go on.
    #[must_use]
    pub fn start(model: Model, folder: impl AsRef<Path>, data: impl AsRef<Path>) -> Hub {
        let data = data.as_ref().to_path_buf();
        let (slot, sink) = logging();
        let mut options = Options::with_defaults(data.clone());
        options.folder = Some(folder.as_ref().to_path_buf());
        options.model = Some(model);
        // The design-loop weave's place: a fixture built here, not read from
        // the tree (`WEAVE-builtin`).
        options.design_loop = Some(crate::scaffold::design_loop_place(
            &data.with_extension("weave-place"),
        ));
        // The tape is the point of the fixture, and the outside is not
        // polled: a test's tape holds what the test did and nothing else.
        options.tape = true;
        options.poll = std::time::Duration::ZERO;
        let door = run::open(&options, &slot).expect("the hub starts");
        let token = door.token().to_owned();
        Hub {
            door,
            token,
            sink,
            data,
        }
    }

    /// The protocol client: intents in, views out (`CORE-door`).
    #[must_use]
    pub fn client(&self) -> &Door {
        &self.door
    }

    /// The token the door opens to, as the program made it (`PROG-token`).
    #[must_use]
    pub fn token(&self) -> &str {
        &self.token
    }

    /// Every line the log wrote, in order, each read as JSON (`LOG-line`).
    #[must_use]
    pub fn log(&self) -> Vec<Value> {
        let bytes = self
            .sink
            .0
            .lock()
            .expect("no test panics holding the log's lock");
        String::from_utf8_lossy(&bytes)
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    /// The lines that name a run's trace, in order: what one card can be
    /// followed by, from the person's intent to its run's end
    /// (`crates/server/src/trace.rs`).
    #[must_use]
    pub fn trace(&self) -> Vec<Value> {
        self.log()
            .into_iter()
            .filter(|line| line.get("trace").is_some())
            .collect()
    }

    /// The tape kept, as its file (`tapes/<n>/tape.jsonl`).
    ///
    /// # Panics
    ///
    /// When no tape is there or it does not read: the test cannot go on.
    #[must_use]
    pub fn tape(&self) -> Tape {
        let text = std::fs::read_to_string(self.tape_path()).expect("the tape");
        Tape::from_lines(&text).expect("the tape's lines read")
    }

    /// The file of the tape kept, the newest under `data/tapes`.
    ///
    /// # Panics
    ///
    /// When no tape is there: the test cannot go on.
    #[must_use]
    pub fn tape_path(&self) -> PathBuf {
        let mut folders: Vec<PathBuf> = std::fs::read_dir(self.data.join(TAPE_FOLDER))
            .expect("the tapes' folder")
            .map(|entry| entry.expect("an entry").path())
            .collect();
        folders.sort();
        folders.pop().expect("a tape").join(TAPE_FILE)
    }

    /// Stops the hub: its runs, its dispatcher, then its runtime. A second
    /// call does nothing.
    pub fn close(&self) {
        self.door.close();
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        // A hub a test forgot to close is closed here, so no thread is left.
        self.door.close();
    }
}
