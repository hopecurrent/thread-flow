// SPDX-License-Identifier: LicenseRef-Proprietary
//! The file `env` in the data folder (`PROG-env-file`): names and values the
//! person keeps there, such as a provider's key. An app started from the
//! Finder has almost nothing in its environment, so the file stands in front
//! of it. The program reads the file once, at its start, and no word it
//! gives about the file holds any of what the file holds.

use crate::registry::Env;
use std::collections::BTreeMap;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thread_flow_system::NotPrivate;

/// The file's name in the data folder.
pub const ENV_FILE: &str = "env";

/// What the file holds. It has no `Debug`, so no log can print a value.
pub struct EnvFile {
    path: PathBuf,
    names: BTreeMap<String, String>,
}

/// Whether `name` can name a variable.
fn names_a_variable(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(|first: char| first.is_ascii_digit())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

impl EnvFile {
    /// Reads the file in the folder `data`. No file is one with no names.
    ///
    /// # Errors
    ///
    /// Words for a file that other accounts can open, that cannot be read,
    /// or that has a line which is not `NAME=value`.
    pub fn read(data: &Path) -> Result<EnvFile, String> {
        let path = data.join(ENV_FILE);
        let shown = path.display().to_string();
        let broken = |err: std::io::Error| format!("{shown} cannot be read: {err}");
        // The file that is read is the file that was checked
        // (`thread_flow_system::open_private_file`).
        let mut file = match thread_flow_system::open_private_file(&path) {
            Ok(file) => file,
            Err(err) if err.kind() == ErrorKind::NotFound => {
                return Ok(EnvFile {
                    path,
                    names: BTreeMap::new(),
                });
            }
            Err(err) => {
                return Err(match NotPrivate::of(&err) {
                    Some(not) => match not.fix() {
                        Some(fix) => {
                            format!("{}. The file may hold a key. Run: {fix}", not.reason())
                        }
                        None => format!("{}. The file may hold a key", not.reason()),
                    },
                    None => broken(err),
                });
            }
        };
        let mut text = String::new();
        file.read_to_string(&mut text).map_err(broken)?;
        let mut names = BTreeMap::new();
        for (at, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (name, value) = line
                .split_once('=')
                .map(|(name, value)| (name.trim(), value.trim()))
                .filter(|(name, _)| names_a_variable(name))
                .ok_or_else(|| format!("line {} of {shown} is not NAME=value", at + 1))?;
            names.insert(name.to_owned(), value.to_owned());
        }
        Ok(EnvFile { path, names })
    }

    /// The file's own place.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The names with their values, for the environment of a weave.
    #[must_use]
    pub fn names(&self) -> &BTreeMap<String, String> {
        &self.names
    }

    /// `process` with the file in front of it: a name in the file wins.
    #[must_use]
    pub fn before(&self, process: Env) -> Env {
        let names = self.names.clone();
        Arc::new(move |name| names.get(name).cloned().or_else(|| process(name)))
    }
}

/// What to tell the person when `provider` has no key under `name`, which
/// belongs in `file`.
#[must_use]
pub fn no_key(provider: &str, name: &str, file: &str) -> String {
    format!(
        "no key for {provider}: write the line {name}=your-key in {file}, \
         and start Thread Flow again"
    )
}
