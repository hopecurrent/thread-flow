// SPDX-License-Identifier: LicenseRef-Proprietary
//! What xtask needs to know of the machine it runs on. Each system is written
//! out here, and no other file of xtask names one (ADR 0025;
//! `design/notes/2026-12-17-every-system.md`, rules 1 to 3). A system that is
//! not written out here is an error, never a skip: xtask does not compile for
//! it ([`THIS`]), so no command can run there and take a quiet path; and a
//! machine named by words, as the tests name one, is an error that names its
//! system ([`Unhandled`]). Every question below is a `match` over [`System`],
//! so a new system is one arm in each, and the compiler lists them.
//!
//! It offers what xtask asks, never how a system does it: the release of
//! `stol` built for this machine, a program's file name, what starts a
//! program, where the app keeps its data, whether xtask can install the
//! system's own packages here, and the system's name for the run's record.
//! Finding a program on the `PATH` is the system part's
//! (`thread_flow_system::find_program`), never written again here. The
//! person's home is the one answer every system gives the same way.

use crate::archive::Packing;
use std::env;
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use thread_flow_system::find_program;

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

/// Each system xtask knows.
const ALL: [System; 3] = [System::MacOs, System::Linux, System::Windows];

/// The names of the systems xtask knows, as Rust names them, for a refusal.
const KNOWN: &str = "macos, linux and windows";

/// The system xtask is built for. It is known when xtask is compiled, so
/// xtask built for a system [`ALL`] does not hold fails to compile, with
/// this sentence, before any command can run (ADR 0025, point 3).
#[allow(
    clippy::panic,
    reason = "a panic in a constant is a compile error, the one refusal ADR 0025 point 3 asks for"
)]
const THIS: System = match System::named(env::consts::OS) {
    Some(system) => system,
    None => panic!(
        "xtask does not know the system it is built for: crates/xtask/src/machine.rs writes out          macos, linux and windows"
    ),
};

impl System {
    /// The name Rust gives the system.
    const fn name(self) -> &'static str {
        match self {
            System::MacOs => "macos",
            System::Linux => "linux",
            System::Windows => "windows",
        }
    }

    /// The system Rust names `os`, when xtask knows it.
    const fn named(os: &str) -> Option<System> {
        let mut index = 0;
        while index < ALL.len() {
            let system = ALL[index];
            if same(system.name(), os) {
                return Some(system);
            }
            index += 1;
        }
        None
    }
}

/// Whether `a` and `b` are the same words, as a constant can ask.
const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut index = 0;
    while index < a.len() {
        if a[index] != b[index] {
            return false;
        }
        index += 1;
    }
    true
}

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

/// Each machine `stol` is released for (ADR 0022): its system, its
/// processor as Rust names it, and its build. The one list of them: the
/// fetch and the refusal are both read from it.
const RELEASES: [(System, &str, Release); 4] = [
    (
        System::MacOs,
        "aarch64",
        Release {
            target: "aarch64-apple-darwin",
            packing: Packing::TarGz,
        },
    ),
    (
        System::Linux,
        "x86_64",
        Release {
            target: "x86_64-unknown-linux-musl",
            packing: Packing::TarGz,
        },
    ),
    (
        System::Linux,
        "aarch64",
        Release {
            target: "aarch64-unknown-linux-musl",
            packing: Packing::TarGz,
        },
    ),
    (
        System::Windows,
        "x86_64",
        Release {
            target: "x86_64-pc-windows-msvc",
            packing: Packing::Zip,
        },
    ),
];

/// The sentence that refuses to fetch `stol` for the system `os` on the
/// processor `arch`, and names each machine it is released for, from
/// [`RELEASES`].
#[must_use]
pub fn no_stol(os: &str, arch: &str) -> String {
    let mut systems: Vec<(&str, Vec<&str>)> = Vec::new();
    for &(system, processor, _) in &RELEASES {
        let name = system.name();
        match systems.last_mut() {
            Some((last, processors)) if *last == name => processors.push(processor),
            _ => systems.push((name, vec![processor])),
        }
    }
    let each: Vec<String> = systems
        .iter()
        .map(|(name, processors)| format!("for {name} on {}", processors.join(" and ")))
        .collect();
    let released = match each.as_slice() {
        [] => String::from("for no machine"),
        [one] => one.clone(),
        [first, second] => format!("{first} and {second}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    };
    format!("stol has no release for {os} on {arch}: it is released {released}")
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
    /// This machine. Its system is the one xtask was built for ([`THIS`]),
    /// so there is no machine xtask runs on that it does not know.
    #[must_use]
    pub fn this() -> Machine {
        let (os, arch) = here();
        Machine {
            system: THIS,
            os: os.to_owned(),
            arch: arch.to_owned(),
        }
    }

    /// The machine with the system `os` and the processor `arch`, as Rust
    /// names them.
    pub fn of(os: &str, arch: &str) -> Result<Machine, Unhandled> {
        let system = System::named(os).ok_or_else(|| Unhandled { os: os.to_owned() })?;
        Ok(Machine {
            system,
            os: os.to_owned(),
            arch: arch.to_owned(),
        })
    }

    /// The build of `stol` released for this machine; a machine `stol` is
    /// not released for is refused in one sentence (ADR 0022).
    pub fn stol(&self) -> Result<Release, String> {
        RELEASES
            .iter()
            .find(|(system, arch, _)| *system == self.system && *arch == self.arch)
            .map(|&(_, _, release)| release)
            .ok_or_else(|| no_stol(&self.os, &self.arch))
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

    /// What starts the program `name`: the file the system part finds for
    /// it on the `PATH`, as this system's shell would
    /// (`thread_flow_system::find_program`), so a program Windows runs by
    /// another ending than `.exe`, such as npm's `npm.cmd`, is found. Only a
    /// file this system starts as a program counts. A
    /// name not found is given as it is, and starting it fails with the
    /// system's own words.
    #[must_use]
    pub fn program(&self, name: &str) -> OsString {
        let path = env::var_os("PATH").unwrap_or_default();
        find_program(name, path, &|file: &Path| {
            self.starts(file) && file.is_file()
        })
        .map_or_else(|| OsString::from(name), PathBuf::into_os_string)
    }

    /// Whether this system starts the file at `path` as a program. Windows
    /// starts a file by its name's ending, and only these four: `PATHEXT`
    /// may name more, such as `.JS` or `.VBS`, which Windows opens with
    /// another program and a process cannot be started from. macOS and Linux
    /// start a file by its mode, which the start itself checks.
    #[must_use]
    fn starts(&self, path: &Path) -> bool {
        match self.system {
            System::MacOs | System::Linux => true,
            System::Windows => path
                .extension()
                .and_then(|ending| ending.to_str())
                .is_some_and(|ending| {
                    ["com", "exe", "bat", "cmd"]
                        .iter()
                        .any(|runs| ending.eq_ignore_ascii_case(runs))
                }),
        }
    }

    /// The folder the app keeps its data in, under `home` or the folder the
    /// environment `env` names, by the server's rule
    /// (`crates/server/src/args.rs`, `default_data`): `APPDATA` on Windows,
    /// with none there is none; `Library/Application Support` under the
    /// home on macOS; `XDG_DATA_HOME` on Linux, else `.local/share` under
    /// the home. A variable set empty counts as unset. The rule is written
    /// twice, here and in the server, until the system part offers the base
    /// folder to both.
    #[must_use]
    pub fn app_data(&self, home: &Path, env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
        let set = |name: &str| {
            env(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let base = match self.system {
            System::MacOs => home.join("Library").join("Application Support"),
            System::Linux => {
                set("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local").join("share"))
            }
            System::Windows => set("APPDATA")?,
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

    /// Why the system's own packages are left to the person here, said when
    /// one is missing and xtask does not install it: on macOS when Homebrew
    /// is not installed, and always on Linux and Windows.
    #[must_use]
    pub fn by_hand(&self) -> &'static str {
        match self.system {
            System::MacOs => {
                "on macOS xtask installs them with Homebrew, which is not here: https://brew.sh"
            }
            System::Linux => {
                "on Linux a system package is installed as root, and xtask never runs as another user"
            }
            System::Windows => {
                "on Windows the package manager, winget, installs them only once its agreements \
                 are accepted, and xtask accepts no agreement for the person"
            }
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

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        reason = "a test fails loudly with expect; this module is test code, not shipped source (ADR 0016)"
    )]
    use super::*;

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

    /// On Linux the app's data is under `XDG_DATA_HOME` when it is set and
    /// not empty, as the server keeps it; elsewhere that variable means
    /// nothing.
    #[test]
    fn the_apps_data_folder_follows_xdg_data_home_on_linux_alone() {
        let home = Path::new("home");
        let xdg = |name: &str| (name == "XDG_DATA_HOME").then(|| OsString::from("xdg"));
        let empty = |name: &str| (name == "XDG_DATA_HOME").then(OsString::new);
        assert_eq!(
            [
                machine("linux").app_data(home, &xdg),
                machine("linux").app_data(home, &empty),
                machine("macos").app_data(home, &xdg),
            ],
            [
                Some(Path::new("xdg").join("thread-flow")),
                Some(home.join(".local").join("share").join("thread-flow")),
                Some(
                    home.join("Library")
                        .join("Application Support")
                        .join("thread-flow")
                ),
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

    /// A program on Windows is a file with one of the four endings Windows
    /// starts, whatever `PATHEXT` names; on macOS and Linux any file may be
    /// one, and its mode decides.
    #[test]
    fn windows_starts_a_program_by_four_endings_alone() {
        let names = [
            "npm.cmd",
            "cargo.EXE",
            "a.bat",
            "b.com",
            "npm.js",
            "x.vbs",
            "npm",
        ];
        let started = |os| {
            names
                .iter()
                .map(|name| machine(os).starts(Path::new(name)))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            [started("windows"), started("linux")],
            [
                vec![true, true, true, true, false, false, false],
                vec![true; names.len()]
            ]
        );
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
