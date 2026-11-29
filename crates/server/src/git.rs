// SPDX-License-Identifier: LicenseRef-Proprietary
//! Git calls shared by the folder and knowledge adapters: run git in a
//! folder, read its text or bytes, and ask whether the folder is a work tree.
//! The folder seam and the knowledge index use one answer for each.

use std::io;
use std::path::Path;
use std::process::{Command, Output};

pub(crate) fn run(folder: &Path, args: &[&str]) -> io::Result<Output> {
    Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .output()
        .map_err(|err| io::Error::new(io::ErrorKind::NotFound, format!("git: {err}")))
}

pub(crate) fn text(folder: &Path, args: &[&str]) -> io::Result<String> {
    let bytes = bytes(folder, args)?;
    Ok(String::from_utf8_lossy(&bytes).trim().to_owned())
}

pub(crate) fn bytes(folder: &Path, args: &[&str]) -> io::Result<Vec<u8>> {
    let out = run(folder, args)?;
    if !out.status.success() {
        return Err(io::Error::other(format!(
            "git {} in {}: {}",
            args.join(" "),
            folder.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(out.stdout)
}

pub(crate) fn is_work_tree(folder: &Path) -> bool {
    run(folder, &["rev-parse", "--is-inside-work-tree"]).is_ok_and(|out| out.status.success())
}
