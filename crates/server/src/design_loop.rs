// SPDX-License-Identifier: LicenseRef-Proprietary
//! The design-loop weave: the weavecode file and the commands it runs, read
//! from a place at run time and laid out under the data folder as a weave the
//! person need not add (`WEAVE-builtin`).
//!
//! A weave has no set home. The app takes a place: a path a person opens the
//! way they open a document, or a URL they point at. The place is the folder
//! that holds the weave — its file and its siblings — and each file is read
//! from it by relative path ([`lay_out`]). The files are a copy; the place
//! holds them.
//!
//! A running `stol` finds each command in `leaves/`, beside the weave file,
//! and each command finds the rest of the folder from its own place, so the
//! copy holds the file, `leaves/`, and what the commands read, and nothing of
//! the place they were copied from.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use thread_flow_domain::resource::Source;
use thread_flow_service::resources::{WeaveBody, WeaveRuns, WeaveSetting};

/// The weave's id (`WEAVE-kind`).
pub const ID: &str = "design-loop";

/// The name a person reads.
pub const NAME: &str = "Design Loop";

/// The environment variable that holds the weave's token (`WEAVE-token`).
pub const TOKEN_ENV: &str = "STOL_TOKEN";

/// The port the running weave answers at on loopback (`WEAVE-runs`).
pub const PORT: u16 = 4251;

/// The weavecode file, in the weave's folder (`WEAVE-runs`).
pub const WEAVECODE: &str = "design-loop.stol.json";

/// The folder under the weave's folder the commands keep their records in:
/// the value of `DESIGN_LOOP_DATA` (`WEAVE-env`).
pub const DATA: &str = "data";

/// One file the weave is laid out with: its path relative to the place the
/// weave is read from, and the same path under the weave's folder.
type File = &'static str;

/// The files a running `stol` reads, and those the commands it runs read:
/// the weave, its commands, what they share, the prompts and rules they read,
/// and the tooling `lib/settings` asks for its `PATH`. Each is read from the
/// place at run time by this relative path. The cases, the tests, the scripts
/// that start a `stol` by hand, and the coding agent's files are not here: no
/// run of this weave reads them.
///
/// The list is open so a test can build a place that holds every file without
/// a weave in the tree, which is a fixture rather than the tree.
pub const FILES: &[File] = &[
    WEAVECODE,
    "leaves/check-scope",
    "leaves/ci",
    "leaves/draft-issue",
    "leaves/mechanical",
    "leaves/read-angles",
    "leaves/read-guidelines",
    "leaves/read-issue",
    "leaves/remember",
    "leaves/report-stuck",
    "leaves/send",
    "lib/add-cost",
    "lib/ask-model",
    "lib/day-spent",
    "lib/service",
    "lib/settings",
    "lib/summaries",
    "lib/write-cost",
    "mechanical/ears.cue",
    "mechanical/rules.cue",
    "mechanical/vale.cue",
    "mechanical/vale.ini",
    "mechanical/words.cue",
    "prompts/check-scope.md",
    "prompts/draft-issue.md",
    "prompts/read-angles.md",
    "prompts/read-guidelines.md",
    "prompts/read-issue.md",
    "prompts/summary.md",
    "guidelines/guidelines.tsv",
    "scripts/setup",
    "versions",
    "Brewfile",
];

/// The weave's folder under the data folder `data`: `DATA/weaves/design-loop`,
/// where the threading and the records of the weave Thread Flow runs already
/// go (`WEAVE-threading`).
#[must_use]
pub fn folder(data: &Path) -> PathBuf {
    crate::threading::folder(data, ID)
}

/// The place the design-loop weave is read from: the folder a person opens
/// that holds the weave, named by `THREAD_FLOW_DESIGN_LOOP` (`WEAVE-builtin`).
///
/// A weave has no set home: the place is whatever the person opens or points
/// at. When the variable is unset or empty, the place is the weave's own
/// repository under the data folder `data`, `DATA/weaves/design-loop`, where
/// the app keeps the clone. Either way the app reads no weave from its own
/// tree. The composition root is free to name another place
/// ([`crate::registry::ship_design_loop_at`]).
pub fn place(data: &Path) -> PathBuf {
    std::env::var_os("THREAD_FLOW_DESIGN_LOOP")
        .filter(|named| !named.is_empty())
        .map_or_else(|| folder(data), PathBuf::from)
}

/// Lays the files out under the data folder `data`, reading each from the
/// place `place` — the folder a person opens that holds the weave — and
/// making each folder. A file whose content already matches is left
/// untouched, so its time stays.
///
/// # Errors
///
/// When the place does not hold a file the weave names, or the device
/// refuses a read, a write, a folder, or a permission.
pub fn lay_out(place: &Path, data: &Path) -> io::Result<PathBuf> {
    let folder = folder(data);
    for file in FILES {
        let source = place.join(file);
        let text = fs::read(&source).map_err(|err| {
            io::Error::new(
                err.kind(),
                format!(
                    "the weave's file {} under the place {} was not read: {err}",
                    file,
                    place.display()
                ),
            )
        })?;
        let path = folder.join(file);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let same = matches!(fs::read(&path), Ok(kept) if kept == text);
        if !same {
            fs::write(&path, &text)?;
        }
        // A file whose name holds no dot is a command `stol` runs,
        // `leaves/read-issue` and `lib/ask-model` say, and the system makes
        // it runnable as that system runs a command.
        thread_flow_system::mark_runnable(&path)?;
    }
    Ok(folder)
}

/// The weave's body, running from `folder`, the folder [`lay_out`] answers
/// (`WEAVE-body`, `WEAVE-builtin`): its file and port, its token
/// variable, and the five settings its commands read (`WEAVE-env`).
///
/// # Errors
///
/// Words for a folder that is not text, or a body that does not fit.
pub fn body(folder: &Path) -> Result<WeaveBody, String> {
    let file = folder.join(WEAVECODE);
    let file = file
        .to_str()
        .ok_or_else(|| format!("the weave's file {} is not text", file.display()))?
        .to_owned();
    let runs = WeaveRuns { file, port: PORT };
    let data = folder
        .join(DATA)
        .to_str()
        .ok_or_else(|| {
            format!(
                "the weave's data folder under {} is not text",
                folder.display()
            )
        })?
        .to_owned();
    let weave = WeaveBody {
        id: ID.to_owned(),
        name: NAME.to_owned(),
        address: runs.address(),
        token_env: Some(TOKEN_ENV.to_owned()),
        source: Source::User,
        runs: Some(runs),
        settings: vec![
            WeaveSetting::typed("DESIGN_LOOP_SERVICE", "plain"),
            WeaveSetting::typed("OPENROUTER_URL", "http://127.0.0.1:11434/v1"),
            WeaveSetting::typed("DESIGN_LOOP_MODEL", "gpt-oss:20b"),
            WeaveSetting::typed("DESIGN_LOOP_REASONING", "low"),
            WeaveSetting::typed("DESIGN_LOOP_DATA", &data),
        ],
    };
    weave.check()?;
    Ok(weave)
}
