// SPDX-License-Identifier: LicenseRef-Proprietary
//! The screens' dumps: what a screen drew, kept as files in the data folder
//! when the person turns dumping on, so a session finds a fault in what was
//! shown from the recorded data. Each dump is two files under `dumps/`: the
//! page's HTML as drawn, `NNNNNN.html`, and the view that drew it,
//! `NNNNNN.view.json`, when there was one. A dump holds what the person and
//! the models wrote, so it is a file of the person's alone, never a line of
//! the log; the log holds only that a dump was kept, by number and kind.

use crate::log::PROTOCOL;
use crate::trace::wrote;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The folder of the dumps, in the data folder.
pub const DUMP_FOLDER: &str = "dumps";

/// The dumps kept; the oldest goes when a newer one is written.
pub const DUMPS_KEPT: u64 = 200;

/// The most bytes of one dump's HTML or view; a larger one is cut.
pub const DUMP_BYTES: usize = 4 * 1024 * 1024;

/// The most bytes of the word that says why a screen dumped.
pub const WHY_BYTES: usize = 32;

/// One screen's dump.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dump {
    /// Why the screen dumped: what it had just done, such as `draw` or
    /// `alert`.
    pub why: String,
    /// The page's HTML as drawn.
    pub html: String,
    /// The view that drew it, as the core's JSON, when there was one.
    pub view: Option<String>,
}

/// The dumps of one data folder.
#[derive(Debug)]
pub struct Dumps {
    folder: PathBuf,
    next: AtomicU64,
}

fn cut(text: &str, most: usize) -> &str {
    let mut end = text.len().min(most);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// The number a dump's file is named by, when it is one.
fn number_of(name: &str) -> Option<u64> {
    name.split('.').next()?.parse().ok()
}

impl Dumps {
    /// The dumps under `data`; the folder is made, closed to every account
    /// but the person's, and numbering goes on after the dumps already
    /// there.
    ///
    /// # Errors
    ///
    /// When the device refuses the folder.
    pub fn open(data: &Path) -> io::Result<Dumps> {
        let folder = data.join(DUMP_FOLDER);
        fs::create_dir_all(&folder)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o700))?;
        }
        let mut last = 0;
        for entry in fs::read_dir(&folder)? {
            let name = entry?.file_name();
            last = last.max(name.to_str().and_then(number_of).unwrap_or(0));
        }
        Ok(Dumps {
            folder,
            next: AtomicU64::new(last + 1),
        })
    }

    /// Keeps `dump` and gives its number; the dump [`DUMPS_KEPT`] before it
    /// goes. The log says that it was kept, by number and why.
    ///
    /// # Errors
    ///
    /// When the device refuses a file.
    pub fn keep(&self, dump: &Dump) -> io::Result<u64> {
        let number = self.next.fetch_add(1, Ordering::SeqCst);
        let name = format!("{number:06}");
        fs::write(
            self.folder.join(format!("{name}.html")),
            cut(&dump.html, DUMP_BYTES),
        )?;
        if let Some(view) = &dump.view {
            fs::write(
                self.folder.join(format!("{name}.view.json")),
                cut(view, DUMP_BYTES),
            )?;
        }
        if let Some(old) = number.checked_sub(DUMPS_KEPT) {
            for end in ["html", "view.json"] {
                match fs::remove_file(self.folder.join(format!("{old:06}.{end}"))) {
                    Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(err),
                    _ => {}
                }
            }
        }
        let why = cut(&dump.why, WHY_BYTES);
        wrote!(info, target: PROTOCOL, event = "screen.dumped", dump = number, why);
        Ok(number)
    }
}
