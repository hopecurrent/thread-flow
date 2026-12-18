// SPDX-License-Identifier: LicenseRef-Proprietary
//! The threading of a weave Thread Flow runs: the one file that tells
//! `stol` how that weave runs (`WEAVE-threading`, `specs/11-weaves.md`;
//! `design/seams/weaves.md`, "Running a weave").
//!
//! [`of`] decides what the threading says and [`Threading::text`] writes it
//! as the pinned `stol` reads it; both are pure. [`write`] puts the text
//! under the data folder with one write of the files port, which is atomic
//! on the real disk ([`crate::disk::DiskFiles`]). The threading names the
//! variable the token is in and never the token (`WEAVE-token`), and it
//! names no adapter: Thread Flow asks, and takes no request from a weave
//! (ADR 0021). Nothing here starts a process.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use thread_flow_domain::resource::check_id;
use thread_flow_ports::Files;
use thread_flow_service::resources::WeaveSetting;

use crate::supervisor::AppModel;

/// The folder of the weaves Thread Flow runs, in the data folder: each has
/// a folder of its own there, named by its id.
pub const FOLDER: &str = "weaves";

/// The threading's name, in its weave's folder.
pub const FILE: &str = "threading.json";

/// The name of the file a running weave keeps its records in, in its
/// weave's folder.
pub const RECORDS: &str = "records.journal";

/// The address every weave Thread Flow runs listens on: loopback.
pub const LISTEN: &str = "127.0.0.1";

/// The most bytes of a token variable's name (`WEAVE-validate`).
const TOKEN_ENV_BYTES: usize = 128;

/// One weave Thread Flow runs, as the caller names it. Which weaves those
/// are is the caller's to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// The weave's id, a resource id: it names the weave's folder.
    pub id: String,
    /// The weave's file, as an absolute path.
    pub weave: PathBuf,
    /// The port the running weave answers at; never 0.
    pub port: u16,
    /// The name of the environment variable that holds the token; none for
    /// a weave that asks no token. Never the token itself.
    pub token_env: Option<String>,
    /// The weave's settings, which its process is given (`WEAVE-env`,
    /// `WEAVE-start-env`). The threading says none of them.
    pub settings: Vec<WeaveSetting>,
    /// The model this app uses as it was when the weave was wanted, when
    /// one of its settings takes it; none when none does. A change of it
    /// starts the weave again, as a change of its settings does.
    pub model: Option<AppModel>,
}

/// What one threading says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Threading {
    /// The weave's file.
    pub weave: String,
    /// The address to listen on: [`LISTEN`].
    pub listen: &'static str,
    /// The port to serve on.
    pub port: u16,
    /// The file the records are kept in, under the data folder.
    pub data: String,
    /// The name of the variable that holds the token, or none.
    pub token_env: Option<String>,
}

/// Why no threading is made for a [`Run`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The id is not a resource id, so it names no folder.
    Id(String),
    /// The weave's file is not an absolute path: `stol` would look for it
    /// from the threading's folder.
    WeaveNotAbsolute(PathBuf),
    /// The data folder is not an absolute path: `stol` would look for the
    /// records from wherever it was started.
    DataNotAbsolute(PathBuf),
    /// A path is not text, and a threading is JSON.
    NotText(PathBuf),
    /// The port is 0, which lets the system pick one nobody is told.
    NoPort,
    /// The token variable is not 1 to 128 bytes of uppercase ASCII
    /// letters, digits, and `_`.
    TokenEnv(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Id(id) => write!(f, "the weave's id {id:?} is not a resource id"),
            Refused::WeaveNotAbsolute(path) => {
                write!(
                    f,
                    "the weave's file {} is not an absolute path",
                    path.display()
                )
            }
            Refused::DataNotAbsolute(path) => {
                write!(
                    f,
                    "the data folder {} is not an absolute path",
                    path.display()
                )
            }
            Refused::NotText(path) => write!(f, "the path {} is not text", path.display()),
            Refused::NoPort => write!(f, "a weave's port is 1 to 65535, never 0"),
            Refused::TokenEnv(name) => write!(
                f,
                "the token variable {name:?} is not 1 to {TOKEN_ENV_BYTES} uppercase letters, \
                 digits, and _"
            ),
        }
    }
}

impl std::error::Error for Refused {}

/// The folder of the weave `id` under the data folder `data`:
/// `DATA/weaves/ID`.
#[must_use]
pub fn folder(data: &Path, id: &str) -> PathBuf {
    data.join(FOLDER).join(id)
}

/// Where the threading of the weave `id` is kept under `data`:
/// `DATA/weaves/ID/threading.json`.
#[must_use]
pub fn path(data: &Path, id: &str) -> PathBuf {
    folder(data, id).join(FILE)
}

/// Where the running weave `id` keeps its records under `data`:
/// `DATA/weaves/ID/records.journal`.
#[must_use]
pub fn records(data: &Path, id: &str) -> PathBuf {
    folder(data, id).join(RECORDS)
}

/// Whether `name` may be a token variable (`WEAVE-validate`).
fn token_env(name: &str) -> bool {
    (1..=TOKEN_ENV_BYTES).contains(&name.len())
        && name
            .bytes()
            .all(|byte| matches!(byte, b'A'..=b'Z' | b'0'..=b'9' | b'_'))
}

/// A path as the text a threading holds.
fn text_of(path: &Path) -> Result<String, Refused> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| Refused::NotText(path.to_path_buf()))
}

/// What the threading of `run` says, with the data folder `data`
/// (`WEAVE-threading`): the weave's file, loopback, the port, the records'
/// file under `data`, and the token variable's name. It reads no file, no
/// clock, and no environment.
///
/// # Errors
///
/// The first part of `run` or `data` that a threading cannot hold.
pub fn of(data: &Path, run: &Run) -> Result<Threading, Refused> {
    check_id(&run.id).map_err(|_| Refused::Id(run.id.clone()))?;
    if !run.weave.is_absolute() {
        return Err(Refused::WeaveNotAbsolute(run.weave.clone()));
    }
    if !data.is_absolute() {
        return Err(Refused::DataNotAbsolute(data.to_path_buf()));
    }
    if run.port == 0 {
        return Err(Refused::NoPort);
    }
    if let Some(name) = run.token_env.as_deref().filter(|name| !token_env(name)) {
        return Err(Refused::TokenEnv(name.to_owned()));
    }
    Ok(Threading {
        weave: text_of(&run.weave)?,
        listen: LISTEN,
        port: run.port,
        data: text_of(&records(data, &run.id))?,
        token_env: run.token_env.clone(),
    })
}

/// A text as JSON writes it.
fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

impl Threading {
    /// The threading as the file holds it: one JSON object with the keys
    /// the pinned `stol` reads, `weave`, `listen`, `port`, `data`, and,
    /// when the weave names a token variable, `token` as `{"env": NAME}`.
    /// The same threading gives the same text.
    #[must_use]
    pub fn text(&self) -> String {
        let mut lines = vec![
            format!("  \"weave\": {}", quoted(&self.weave)),
            format!("  \"listen\": {}", quoted(self.listen)),
            format!("  \"port\": {}", self.port),
            format!("  \"data\": {}", quoted(&self.data)),
        ];
        if let Some(name) = &self.token_env {
            lines.push(format!("  \"token\": {{ \"env\": {} }}", quoted(name)));
        }
        format!("{{\n{}\n}}\n", lines.join(",\n"))
    }
}

/// Why a threading was not written.
#[derive(Debug)]
pub enum NotWritten {
    /// No threading is made for this run.
    Refused(Refused),
    /// The device refused the write of the file named.
    Device(PathBuf, io::Error),
}

impl fmt::Display for NotWritten {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotWritten::Refused(why) => write!(f, "no threading: {why}"),
            NotWritten::Device(path, err) => {
                write!(f, "the threading {} was not written: {err}", path.display())
            }
        }
    }
}

impl std::error::Error for NotWritten {}

/// Writes the threading of `run` under the data folder `data`, as
/// [`path`] names it, with one write of `files` (`WEAVE-threading`), and
/// answers where it is. On the real disk that write is atomic: `stol`
/// reads the old threading or the new one, never half of one.
///
/// # Errors
///
/// When no threading is made for `run`, with nothing written, or when the
/// device refuses the write.
pub fn write(files: &mut dyn Files, data: &Path, run: &Run) -> Result<PathBuf, NotWritten> {
    let threading = of(data, run).map_err(NotWritten::Refused)?;
    let file = path(data, &run.id);
    files
        .write(&file, threading.text().as_bytes())
        .map_err(|err| NotWritten::Device(file.clone(), err))?;
    Ok(file)
}
