// SPDX-License-Identifier: LicenseRef-Proprietary
//! The device's files, for the files port: the standard library over the
//! real disk. It checks nothing about where a path is; the core does that
//! with [`Files::resolve`] before every step.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use thread_flow_ports::Files;

/// The real disk.
#[derive(Clone, Copy, Debug, Default)]
pub struct DiskFiles;

impl Files for DiskFiles {
    /// Walks the path a part at a time, as the system does: a link is
    /// followed where it stands, so a `..` after a link leaves the link's
    /// target, and the parts after the last one that exists are taken as
    /// written. The path's start, a root and on some systems a drive before
    /// it, is taken as written: it names no folder by itself, and a drive
    /// alone is the drive's own device or its current folder, never its root.
    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        let mut real = if path.is_absolute() {
            PathBuf::new()
        } else {
            fs::canonicalize(".")?
        };
        let mut exists = true;
        for part in path.components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir => {
                    real.pop();
                    // What is left may exist again, and a link may follow.
                    exists = true;
                }
                Component::Prefix(_) | Component::RootDir => real.push(part),
                other => {
                    real.push(other);
                    if !exists {
                        continue;
                    }
                    match fs::canonicalize(&real) {
                        Ok(found) => real = found,
                        Err(err) if err.kind() == io::ErrorKind::NotFound => exists = false,
                        Err(err) => return Err(err),
                    }
                }
            }
        }
        Ok(real)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        fs::read(path)
    }

    fn size(&self, path: &Path) -> io::Result<u64> {
        let meta = fs::metadata(path)?;
        if meta.is_file() {
            Ok(meta.len())
        } else {
            Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file"))
        }
    }

    /// Writes beside the file and renames over it, so a reader never sees
    /// half a file (the spec's principle 3).
    fn write(&mut self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let folder = path
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no folder"))?;
        fs::create_dir_all(folder)?;
        let name = path
            .file_name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no name"))?;
        let mut beside = name.to_owned();
        beside.push(format!(".{}.part", std::process::id()));
        let beside = folder.join(beside);
        let written = (|| {
            let mut file = fs::File::create(&beside)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            fs::rename(&beside, path)
        })();
        // The half-written file is ours to take away. When it stays, the
        // write's failure says so too.
        if let Err(err) = &written
            && let Err(left) = fs::remove_file(&beside)
            && left.kind() != io::ErrorKind::NotFound
        {
            return Err(io::Error::new(
                err.kind(),
                format!("{err}; and the half-written file stays: {left}"),
            ));
        }
        written
    }

    fn append(&mut self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        file.write_all(bytes)?;
        file.sync_data()
    }
}
