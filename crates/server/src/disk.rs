// SPDX-License-Identifier: LicenseRef-Proprietary
//! The device's files, for the files port: the standard library over the
//! real disk. It checks nothing about where a path is; the core does that
//! with [`Files::resolve`] before every step.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use thread_flow_ports::Files;
use thread_flow_system::real_path;

/// The error for `path`, whose last part is not there, when the part above
/// it is there and is no folder. Unix says so as it resolves the path;
/// Windows says only that the last part is not there, so it is asked here,
/// and both systems answer alike.
fn through_a_file(path: &Path) -> io::Result<()> {
    let Some(above) = path.parent() else {
        return Ok(());
    };
    match fs::metadata(above) {
        Ok(found) if !found.is_dir() => Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            format!("{} is no folder", above.display()),
        )),
        _ => Ok(()),
    }
}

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
    ///
    /// Each part that exists is made real by the system part, so the path
    /// is in the form the programs it is handed to read
    /// (`design/seams/system.md`, "A path made real"). A part that does not
    /// exist must be under a folder: a path that goes on through a file is
    /// an error, `NotADirectory`, on every system.
    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        let mut real = if path.is_absolute() {
            PathBuf::new()
        } else {
            real_path(".")?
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
                    match real_path(&real) {
                        Ok(found) => real = found,
                        Err(err) if err.kind() == io::ErrorKind::NotFound => {
                            through_a_file(&real)?;
                            exists = false;
                        }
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
