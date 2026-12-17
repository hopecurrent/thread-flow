// SPDX-License-Identifier: LicenseRef-Proprietary
//! This machine: the system this program was built for, and its processor
//! (`design/seams/system.md`, "This machine";
//! `design/decisions/0027-this-machine-is-the-system-parts.md`). The part
//! reads them, so a caller that keeps facts for each system, as the tooling
//! keeps which release of `stol` a machine takes, keys them by [`System`]
//! and names no system itself.

use std::env;

/// An operating system the workspace knows by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum System {
    /// Apple's macOS.
    MacOs,
    /// Linux.
    Linux,
    /// Microsoft Windows.
    Windows,
}

impl System {
    /// Each system the workspace knows, in the order it names them.
    pub const ALL: [System; 3] = [System::MacOs, System::Linux, System::Windows];

    /// The system's name, as Rust names it (`std::env::consts::OS`).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            System::MacOs => "macos",
            System::Linux => "linux",
            System::Windows => "windows",
        }
    }

    /// The system Rust names `os`, when the workspace knows it.
    #[must_use]
    pub const fn named(os: &str) -> Option<System> {
        let mut index = 0;
        while index < System::ALL.len() {
            let system = System::ALL[index];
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

/// A machine: its system and its processor, as Rust names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Machine {
    os: &'static str,
    processor: &'static str,
}

impl Machine {
    /// The system's name, as Rust names it, whether the workspace knows the
    /// system or not.
    #[must_use]
    pub const fn os(&self) -> &'static str {
        self.os
    }

    /// The system, when the workspace knows it; none for one it does not,
    /// which a caller that keeps facts for each system refuses by
    /// [`Machine::os`].
    #[must_use]
    pub const fn system(&self) -> Option<System> {
        System::named(self.os)
    }

    /// The processor's name, as Rust names it (`std::env::consts::ARCH`).
    #[must_use]
    pub const fn processor(&self) -> &'static str {
        self.processor
    }
}

/// This machine: the system this program was built for and its processor.
/// It is known when the program is compiled, so a constant may ask it.
#[must_use]
pub const fn this_machine() -> Machine {
    Machine {
        os: env::consts::OS,
        processor: env::consts::ARCH,
    }
}
