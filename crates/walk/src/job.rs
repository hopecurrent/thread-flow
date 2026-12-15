// SPDX-License-Identifier: LicenseRef-Proprietary
//! The jobs the command may walk a record through (`WALK-jobs`): a folder
//! of files, each one job, read at each run.

use crate::form;
use serde_json::Value;
use std::path::Path;

/// The most jobs one folder may hold.
pub const JOBS_MOST: usize = 20;
/// The most bytes of the line that says what a job is for.
pub const FOR_MOST: usize = 200;

/// One job: its name, what it is for, and the facts it wants.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    /// The job's name: its file's name without `.json`.
    pub name: String,
    /// What the job is for, in one line, as the model and the person read it.
    pub purpose: String,
    /// The job's `wanted` list, as its file holds it.
    pub wanted: Value,
}

/// The jobs in `folder`, by name: each file there whose name ends in
/// `.json`.
///
/// # Errors
///
/// Words that name the place, for a folder that cannot be read or holds
/// more than [`JOBS_MOST`] jobs, and for a job that is not JSON, has a name
/// that is not 1 to [`form::NAME_MOST`] bytes, has no `for` of 1 to [`FOR_MOST`] bytes on one line, or whose `wanted` does not
/// read.
pub fn jobs(folder: &str) -> Result<Vec<Job>, String> {
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .map_err(|err| format!("the jobs' folder {folder}: {err}"))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|file| file.extension().is_some_and(|ending| ending == "json"))
        .collect();
    files.sort();
    if files.len() > JOBS_MOST {
        return Err(format!(
            "the jobs' folder {folder} holds more than {JOBS_MOST} jobs"
        ));
    }
    files.iter().map(|file| job(file)).collect()
}

/// The job one file holds.
fn job(file: &Path) -> Result<Job, String> {
    let name = file
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let place = |why: String| format!("the job {name}: {why}");
    if !form::bounded(&name, form::NAME_MOST) {
        return Err(place(format!(
            "its name is 1 to {} bytes on one line",
            form::NAME_MOST
        )));
    }
    let text = std::fs::read_to_string(file).map_err(|err| place(err.to_string()))?;
    let held: Value =
        serde_json::from_str(&text).map_err(|err| place(format!("it is not JSON: {err}")))?;
    let purpose = held
        .get("for")
        .and_then(Value::as_str)
        .filter(|purpose| form::bounded(purpose, FOR_MOST))
        .ok_or_else(|| place(format!("`for` is 1 to {FOR_MOST} bytes on one line")))?;
    let wanted = held.get("wanted").cloned().unwrap_or(Value::Null);
    form::wanted(&wanted).map_err(place)?;
    Ok(Job {
        purpose: purpose.to_owned(),
        wanted,
        name,
    })
}
