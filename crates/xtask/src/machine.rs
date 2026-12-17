// SPDX-License-Identifier: LicenseRef-Proprietary
//! What xtask needs to know of the machine it runs on. Each system is written
//! out here, and no other file of xtask names one (ADR 0025;
//! `design/notes/2026-12-17-every-system.md`, rules 1 to 3). A system that is
//! not written out here is an error that names it, never a skip: every
//! question below is a `match` over [`System`], so a new system is one arm in
//! each, and the compiler lists them.
//!
//! It offers what xtask asks, never how a system does it: the release of
//! `stol` built for this machine, a program's file name, a program found on
//! the `PATH`, where the app keeps its data, whether xtask can install the
//! system's own packages here, and the system's name for the run's record.
//! The person's home is the one answer every system gives the same way.

use crate::archive::Packing;
use std::env;
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};

/// The systems xtask knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum System {
    /// Apple's macOS.
    MacOs,
    /// Linux.
    Linux,
}

/// The names of the systems xtask knows, as Rust names them, for a refusal.
const KNOWN: &str = "macos and linux";

/// The machine: its system and its processor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Machine {
    /// The system, as xtask knows it.
    system: System,
    /// The system's name, as `std::env::consts::OS` gives it.
    os: String,
    /// The processor's name, as `std::env::consts::ARCH` gives it.
    arch: String,
}

/// A system xtask does not know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unhandled {
    /// The system's name, as Rust gives it.
    os: String,
}

impl fmt::Display for Unhandled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "xtask does not know the system {}: crates/xtask/src/machine.rs writes out {KNOWN}",
            self.os
        )
    }
}

impl std::error::Error for Unhandled {}

/// The build of `stol` released for one machine: the target its asset is
/// named for, and how the asset is packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Release {
    /// The target, as the asset's name holds it.
    pub target: &'static str,
    /// How the asset is packed.
    pub packing: Packing,
}

/// The package manager xtask installs a system's own packages with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageManager {
    /// Homebrew, as `brew`: it holds no formula at one version, so the
    /// version a tool names is the oldest that will do.
    Homebrew,
}

/// This machine's system and processor, as Rust names them. The one place
/// xtask reads them.
#[must_use]
pub fn here() -> (&'static str, &'static str) {
    (env::consts::OS, env::consts::ARCH)
}

/// The sentence that refuses to fetch `stol` for the system `os` on the
/// processor `arch`, and names each machine it is released for.
#[must_use]
pub fn no_stol(os: &str, arch: &str) -> String {
    format!(
        "stol has no release for {os} on {arch}: it is released for macos on aarch64 and \
         for linux on x86_64 and aarch64"
    )
}

/// The person's home folder: `HOME` when it is set, else the one the system
/// names.
#[must_use]
pub fn home() -> Option<PathBuf> {
    env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .or_else(env::home_dir)
}

impl Machine {
    /// This machine.
    pub fn this() -> Result<Machine, Unhandled> {
        let (os, arch) = here();
        Machine::of(os, arch)
    }

    /// The machine with the system `os` and the processor `arch`, as Rust
    /// names them.
    pub fn of(os: &str, arch: &str) -> Result<Machine, Unhandled> {
        let system = match os {
            "macos" => System::MacOs,
            "linux" => System::Linux,
            _ => return Err(Unhandled { os: os.to_owned() }),
        };
        Ok(Machine {
            system,
            os: os.to_owned(),
            arch: arch.to_owned(),
        })
    }

    /// The build of `stol` released for this machine; a machine `stol` is
    /// not released for is refused in one sentence (ADR 0022).
    pub fn stol(&self) -> Result<Release, String> {
        let target = match (self.system, self.arch.as_str()) {
            (System::MacOs, "aarch64") => "aarch64-apple-darwin",
            (System::Linux, "x86_64") => "x86_64-unknown-linux-musl",
            (System::Linux, "aarch64") => "aarch64-unknown-linux-musl",
            _ => return Err(no_stol(&self.os, &self.arch)),
        };
        Ok(Release {
            target,
            packing: Packing::TarGz,
        })
    }

    /// The file name of the program `name` on this system.
    #[must_use]
    pub fn executable(&self, name: &str) -> String {
        match self.system {
            System::MacOs | System::Linux => name.to_owned(),
        }
    }

    /// What starts the program `name`: on these systems the name itself,
    /// which the system looks for on the `PATH`.
    #[must_use]
    pub fn program(&self, name: &str) -> OsString {
        match self.system {
            System::MacOs | System::Linux => OsString::from(name),
        }
    }

    /// The folder the app keeps its data in, under `home`, where the server
    /// keeps it by default (`crates/server/src/args.rs`, `default_data`).
    #[must_use]
    pub fn app_data(&self, home: &Path) -> Option<PathBuf> {
        let base = match self.system {
            System::MacOs => home.join("Library").join("Application Support"),
            System::Linux => home.join(".local").join("share"),
        };
        Some(base.join("thread-flow"))
    }

    /// The package manager xtask installs the system's own packages with,
    /// when it has one here. On Linux installing one needs another user,
    /// which xtask never runs as.
    #[must_use]
    pub fn package_manager(&self) -> Option<PackageManager> {
        match self.system {
            System::MacOs => Some(PackageManager::Homebrew),
            System::Linux => None,
        }
    }

    /// The system's name in the run's record, as `uname -s` says it.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self.system {
            System::MacOs => "Darwin",
            System::Linux => "Linux",
        }
    }
}
