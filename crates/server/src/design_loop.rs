// SPDX-License-Identifier: LicenseRef-Proprietary
//! The design-loop weave: the weavecode file and the commands it runs, held
//! in the program and laid out under the data folder as a weave the person
//! need not add (`WEAVE-builtin`).
//!
//! A running `stol` finds each command in `leaves/`, beside the weave file,
//! and each command finds the rest of the folder from its own place, so the
//! copy holds the file, `leaves/`, and what the commands read, and nothing of
//! the checkout they were copied from. The files are a copy; the program
//! holds them.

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

/// One file the weave is laid out with: its path from the weave's folder, and
/// its text.
struct File {
    path: &'static str,
    text: &'static str,
}

/// The files a running `stol` reads, and those the commands it runs read:
/// the weave, its commands, what they share, the prompts and rules they read,
/// and the tooling `lib/settings` asks for its `PATH`. The cases, the tests,
/// the scripts that start a `stol` by hand, and the coding agent's files are
/// not here: no run of this weave reads them.
const FILES: &[File] = &[
    File {
        path: WEAVECODE,
        text: include_str!("../../../weaves/design-loop/design-loop.stol.json"),
    },
    File {
        path: "leaves/check-scope",
        text: include_str!("../../../weaves/design-loop/leaves/check-scope"),
    },
    File {
        path: "leaves/ci",
        text: include_str!("../../../weaves/design-loop/leaves/ci"),
    },
    File {
        path: "leaves/draft-issue",
        text: include_str!("../../../weaves/design-loop/leaves/draft-issue"),
    },
    File {
        path: "leaves/mechanical",
        text: include_str!("../../../weaves/design-loop/leaves/mechanical"),
    },
    File {
        path: "leaves/read-angles",
        text: include_str!("../../../weaves/design-loop/leaves/read-angles"),
    },
    File {
        path: "leaves/read-guidelines",
        text: include_str!("../../../weaves/design-loop/leaves/read-guidelines"),
    },
    File {
        path: "leaves/read-issue",
        text: include_str!("../../../weaves/design-loop/leaves/read-issue"),
    },
    File {
        path: "leaves/remember",
        text: include_str!("../../../weaves/design-loop/leaves/remember"),
    },
    File {
        path: "leaves/report-stuck",
        text: include_str!("../../../weaves/design-loop/leaves/report-stuck"),
    },
    File {
        path: "leaves/send",
        text: include_str!("../../../weaves/design-loop/leaves/send"),
    },
    File {
        path: "lib/add-cost",
        text: include_str!("../../../weaves/design-loop/lib/add-cost"),
    },
    File {
        path: "lib/ask-model",
        text: include_str!("../../../weaves/design-loop/lib/ask-model"),
    },
    File {
        path: "lib/day-spent",
        text: include_str!("../../../weaves/design-loop/lib/day-spent"),
    },
    File {
        path: "lib/service",
        text: include_str!("../../../weaves/design-loop/lib/service"),
    },
    File {
        path: "lib/settings",
        text: include_str!("../../../weaves/design-loop/lib/settings"),
    },
    File {
        path: "lib/summaries",
        text: include_str!("../../../weaves/design-loop/lib/summaries"),
    },
    File {
        path: "lib/write-cost",
        text: include_str!("../../../weaves/design-loop/lib/write-cost"),
    },
    File {
        path: "mechanical/ears.cue",
        text: include_str!("../../../weaves/design-loop/mechanical/ears.cue"),
    },
    File {
        path: "mechanical/rules.cue",
        text: include_str!("../../../weaves/design-loop/mechanical/rules.cue"),
    },
    File {
        path: "mechanical/vale.cue",
        text: include_str!("../../../weaves/design-loop/mechanical/vale.cue"),
    },
    File {
        path: "mechanical/vale.ini",
        text: include_str!("../../../weaves/design-loop/mechanical/vale.ini"),
    },
    File {
        path: "mechanical/words.cue",
        text: include_str!("../../../weaves/design-loop/mechanical/words.cue"),
    },
    File {
        path: "prompts/check-scope.md",
        text: include_str!("../../../weaves/design-loop/prompts/check-scope.md"),
    },
    File {
        path: "prompts/draft-issue.md",
        text: include_str!("../../../weaves/design-loop/prompts/draft-issue.md"),
    },
    File {
        path: "prompts/read-angles.md",
        text: include_str!("../../../weaves/design-loop/prompts/read-angles.md"),
    },
    File {
        path: "prompts/read-guidelines.md",
        text: include_str!("../../../weaves/design-loop/prompts/read-guidelines.md"),
    },
    File {
        path: "prompts/read-issue.md",
        text: include_str!("../../../weaves/design-loop/prompts/read-issue.md"),
    },
    File {
        path: "prompts/summary.md",
        text: include_str!("../../../weaves/design-loop/prompts/summary.md"),
    },
    File {
        path: "guidelines/guidelines.tsv",
        text: include_str!("../../../weaves/design-loop/guidelines/guidelines.tsv"),
    },
    File {
        path: "scripts/setup",
        text: include_str!("../../../weaves/design-loop/scripts/setup"),
    },
    File {
        path: "versions",
        text: include_str!("../../../weaves/design-loop/versions"),
    },
    File {
        path: "Brewfile",
        text: include_str!("../../../weaves/design-loop/Brewfile"),
    },
];

/// The weave's folder under the data folder `data`: `DATA/weaves/design-loop`,
/// where the threading and the records of the weave Thread Flow runs already
/// go (`WEAVE-threading`).
#[must_use]
pub fn folder(data: &Path) -> PathBuf {
    crate::threading::folder(data, ID)
}

/// Lays the files out under the data folder `data`, making each folder. A
/// file whose content already matches is left untouched, so its time stays.
///
/// # Errors
///
/// When the device refuses a read, a write, a folder, or a permission.
pub fn lay_out(data: &Path) -> io::Result<PathBuf> {
    let folder = folder(data);
    for file in FILES {
        let path = folder.join(file.path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let same = matches!(fs::read(&path), Ok(kept) if kept == file.text.as_bytes());
        if !same {
            fs::write(&path, file.text.as_bytes())?;
        }
        executable(&path)?;
    }
    Ok(folder)
}

/// Makes a command of the weave runnable: a file whose name is no file with an
/// extension is a command `stol` runs, `leaves/read-issue` or `lib/ask-model`
/// say, and a system asks it to be executable. On a Windows copy the system
/// asks nothing, and a `stol` there runs in a container of its own.
#[cfg(unix)]
fn executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let command = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| !name.contains('.'));
    if command {
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn executable(_path: &Path) -> io::Result<()> {
    Ok(())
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
