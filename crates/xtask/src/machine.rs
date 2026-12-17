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
    /// Microsoft Windows.
    Windows,
}

/// The names of the systems xtask knows, as Rust names them, for a refusal.
const KNOWN: &str = "macos, linux and windows";

/// The endings Windows runs a program by when `PATHEXT` names none, as
/// Windows itself sets it first.
const PATHEXT: &str = ".COM;.EXE;.BAT;.CMD";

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
        "stol has no release for {os} on {arch}: it is released for macos on aarch64, \
         for linux on x86_64 and aarch64, and for windows on x86_64"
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
            "windows" => System::Windows,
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
        let (target, packing) = match (self.system, self.arch.as_str()) {
            (System::MacOs, "aarch64") => ("aarch64-apple-darwin", Packing::TarGz),
            (System::Linux, "x86_64") => ("x86_64-unknown-linux-musl", Packing::TarGz),
            (System::Linux, "aarch64") => ("aarch64-unknown-linux-musl", Packing::TarGz),
            (System::Windows, "x86_64") => ("x86_64-pc-windows-msvc", Packing::Zip),
            _ => return Err(no_stol(&self.os, &self.arch)),
        };
        Ok(Release { target, packing })
    }

    /// The file name of the program `name` on this system: on Windows it
    /// ends in `.exe`.
    #[must_use]
    pub fn executable(&self, name: &str) -> String {
        match self.system {
            System::MacOs | System::Linux => name.to_owned(),
            System::Windows if name.to_ascii_lowercase().ends_with(".exe") => name.to_owned(),
            System::Windows => format!("{name}.exe"),
        }
    }

    /// What starts the program `name`. On macOS and Linux it is the name
    /// itself, which the system looks for on the `PATH`. Windows looks only
    /// for a name ending in `.exe`, so a program it runs by another ending,
    /// such as npm's `npm.cmd`, is found here first: in each folder of the
    /// `PATH`, by each ending `PATHEXT` names. A name not found is given as
    /// it is, and starting it fails with the system's own words.
    #[must_use]
    pub fn program(&self, name: &str) -> OsString {
        match self.system {
            System::MacOs | System::Linux => OsString::from(name),
            System::Windows => {
                let endings = env::var("PATHEXT").unwrap_or_else(|_| String::from(PATHEXT));
                on_the_path(name, env::var_os("PATH"), &endings)
                    .map_or_else(|| OsString::from(name), PathBuf::into_os_string)
            }
        }
    }

    /// The folder the app keeps its data in, under `home` or the folder the
    /// environment `env` names, where the server keeps it by default
    /// (`crates/server/src/args.rs`, `default_data`). Windows names it in
    /// `APPDATA`; with none, there is none.
    #[must_use]
    pub fn app_data(&self, home: &Path, env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
        let base = match self.system {
            System::MacOs => home.join("Library").join("Application Support"),
            System::Linux => home.join(".local").join("share"),
            System::Windows => PathBuf::from(env("APPDATA").filter(|base| !base.is_empty())?),
        };
        Some(base.join("thread-flow"))
    }

    /// The package manager xtask installs the system's own packages with,
    /// when it has one here. On Linux installing one needs another user,
    /// which xtask never runs as. Windows has none xtask drives yet.
    #[must_use]
    pub fn package_manager(&self) -> Option<PackageManager> {
        match self.system {
            System::MacOs => Some(PackageManager::Homebrew),
            System::Linux | System::Windows => None,
        }
    }

    /// The system's name in the run's record, as `uname -s` says it.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self.system {
            System::MacOs => "Darwin",
            System::Linux => "Linux",
            System::Windows => "Windows",
        }
    }
}

/// The first file named `name` and one of `endings`, a list split by `;`,
/// in a folder of `path`, the `PATH` as the environment holds it, folder by
/// folder in order and ending by ending. A name that already ends in one of
/// `endings` is looked for as it is too; a name that is a path is no name to
/// look for.
fn on_the_path(name: &str, path: Option<OsString>, endings: &str) -> Option<PathBuf> {
    if Path::new(name).components().count() != 1 {
        return None;
    }
    let endings: Vec<String> = endings
        .split(';')
        .filter(|ending| !ending.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    let named = name.to_ascii_lowercase();
    let as_it_is = endings
        .iter()
        .any(|ending| named.ends_with(ending.as_str()));
    let names: Vec<String> = as_it_is
        .then(|| name.to_owned())
        .into_iter()
        .chain(endings.iter().map(|ending| format!("{name}{ending}")))
        .collect();
    env::split_paths(&path?)
        .flat_map(|folder| names.iter().map(move |named| folder.join(named)))
        .find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        reason = "a test fails loudly with expect; this module is test code, not shipped source (ADR 0016)"
    )]
    use super::*;
    use std::fs;

    /// The machine with the system `os`, on x86_64.
    fn machine(os: &str) -> Machine {
        Machine::of(os, "x86_64").expect("a system xtask knows")
    }

    /// ADR 0025, point 3: a system xtask does not know is an error that
    /// names it, never a skip.
    #[test]
    fn a_system_xtask_does_not_know_is_refused_by_name() {
        assert_eq!(
            Machine::of("freebsd", "x86_64").map_err(|unhandled| unhandled.to_string()),
            Err(String::from(
                "xtask does not know the system freebsd: crates/xtask/src/machine.rs writes out \
                 macos, linux and windows"
            ))
        );
    }

    /// A program's file name ends in `.exe` on Windows alone, once.
    #[test]
    fn a_programs_file_name_ends_in_exe_on_windows_alone() {
        assert_eq!(
            [
                machine("macos").executable("stol"),
                machine("linux").executable("stol"),
                machine("windows").executable("stol"),
                machine("windows").executable("stol.exe"),
            ],
            ["stol", "stol", "stol.exe", "stol.exe"]
        );
    }

    /// The app's data folder is where the server keeps it by default on
    /// each system (`crates/server/src/args.rs`, `default_data`).
    #[test]
    fn the_apps_data_folder_is_where_the_server_keeps_it() {
        let home = Path::new("home");
        let env = |name: &str| (name == "APPDATA").then(|| OsString::from("roaming"));
        assert_eq!(
            [
                machine("macos").app_data(home, &env),
                machine("linux").app_data(home, &env),
                machine("windows").app_data(home, &env),
                machine("windows").app_data(home, &|_| None),
            ],
            [
                Some(
                    home.join("Library")
                        .join("Application Support")
                        .join("thread-flow")
                ),
                Some(home.join(".local").join("share").join("thread-flow")),
                Some(Path::new("roaming").join("thread-flow")),
                None,
            ]
        );
    }

    /// The run's record names the system as `uname -s` does.
    #[test]
    fn the_record_names_each_system() {
        assert_eq!(
            [
                machine("macos").name(),
                machine("linux").name(),
                machine("windows").name()
            ],
            ["Darwin", "Linux", "Windows"]
        );
    }

    /// Only macOS has a package manager xtask installs with.
    #[test]
    fn only_macos_has_a_package_manager_xtask_drives() {
        assert_eq!(
            [
                machine("macos").package_manager(),
                machine("linux").package_manager(),
                machine("windows").package_manager(),
            ],
            [Some(PackageManager::Homebrew), None, None]
        );
    }

    /// A fresh folder for `test`, outside the tree, holding `files`, empty.
    fn folder(test: &str, files: &[&str]) -> PathBuf {
        let folder = env::temp_dir().join(format!("xtask-machine-{test}-{}", std::process::id()));
        // A folder left from an earlier run goes first; none is no failure.
        drop(fs::remove_dir_all(&folder));
        fs::create_dir_all(&folder).expect("the folder");
        files
            .iter()
            .for_each(|file| fs::write(folder.join(file), b"").expect("a file"));
        folder
    }

    /// A program Windows runs by an ending other than `.exe`, as npm's
    /// `npm.cmd`, is found in the first folder of the `PATH` that holds it,
    /// by the first ending `PATHEXT` names that it has.
    #[test]
    fn a_program_is_found_by_the_endings_pathext_names_folder_by_folder() {
        let first = folder("first", &["npm", "npm.ps1"]);
        let second = folder("second", &["npm.cmd", "npm.exe.txt"]);
        let path = env::join_paths([&first, &second]).expect("a PATH");
        let found = on_the_path("npm", Some(path), ".COM;.EXE;.BAT;.CMD");
        fs::remove_dir_all(&first).expect("the folder goes");
        fs::remove_dir_all(&second).expect("the folder goes");
        assert_eq!(found, Some(second.join("npm.cmd")));
    }

    /// A name that already has its ending is found as it is.
    #[test]
    fn a_name_with_its_ending_is_found_as_it_is() {
        let only = folder("as-it-is", &["cargo.exe"]);
        let found = on_the_path("cargo.exe", Some(only.clone().into_os_string()), ".EXE");
        fs::remove_dir_all(&only).expect("the folder goes");
        assert_eq!(found, Some(only.join("cargo.exe")));
    }

    /// A path, or a name on no folder of the `PATH`, is not found.
    #[test]
    fn a_path_or_a_name_nowhere_is_not_found() {
        let empty = folder("nowhere", &[]);
        let path = Some(empty.clone().into_os_string());
        let found = [
            on_the_path("npm", path.clone(), ".CMD"),
            on_the_path("bin/npm", path, ".CMD"),
            on_the_path("npm", None, ".CMD"),
        ];
        fs::remove_dir_all(&empty).expect("the folder goes");
        assert_eq!(found, [None, None, None]);
    }

    /// ADR 0022: each machine stol is released for has its build and its
    /// packing; Windows' is a zip.
    #[test]
    fn each_released_machine_has_its_build_and_packing() {
        let release = |os, arch| Machine::of(os, arch).expect("a machine").stol();
        assert_eq!(
            [
                release("macos", "aarch64"),
                release("linux", "x86_64"),
                release("linux", "aarch64"),
                release("windows", "x86_64"),
            ],
            [
                Ok(Release {
                    target: "aarch64-apple-darwin",
                    packing: Packing::TarGz
                }),
                Ok(Release {
                    target: "x86_64-unknown-linux-musl",
                    packing: Packing::TarGz
                }),
                Ok(Release {
                    target: "aarch64-unknown-linux-musl",
                    packing: Packing::TarGz
                }),
                Ok(Release {
                    target: "x86_64-pc-windows-msvc",
                    packing: Packing::Zip
                }),
            ]
        );
    }

    /// ADR 0022: a machine stol is not released for is refused in one
    /// sentence that names each it is released for.
    #[test]
    fn a_machine_with_no_release_of_stol_is_refused_in_one_sentence() {
        assert_eq!(
            Machine::of("windows", "aarch64").expect("a machine").stol(),
            Err(String::from(
                "stol has no release for windows on aarch64: it is released for macos on \
                 aarch64, for linux on x86_64 and aarch64, and for windows on x86_64"
            ))
        );
    }
}
