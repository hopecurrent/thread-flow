// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Whether a file's name on this system can hold a mark
//! (`thread_flow_system::name_holds`; `design/seams/system.md`, "A file's
//! name"). One table for every system: each row says what Unix answers and
//! what Windows answers, and the row's answer for this system is looked up,
//! not branched on.

use thread_flow_system::name_holds;

/// Which column of [`MARKS`] is this system's: 0 on Unix, 1 on Windows.
const THIS: usize = cfg!(windows) as usize;

/// A mark, and whether a name holds it on Unix and on Windows: `:` and `\`
/// are among the marks Windows keeps out of names; `/` parts folders and
/// the zero ends a name on both; a letter is a name on both.
const MARKS: &[(char, [bool; 2])] = &[
    (':', [true, false]),
    ('\\', [true, false]),
    ('/', [false, false]),
    ('\0', [false, false]),
    ('a', [true, true]),
];

#[test]
fn a_name_holds_each_mark_as_this_system_says() {
    let held: Vec<(char, bool)> = MARKS
        .iter()
        .map(|(mark, _)| (*mark, name_holds(*mark)))
        .collect();

    let said: Vec<(char, bool)> = MARKS
        .iter()
        .map(|(mark, systems)| (*mark, systems[THIS]))
        .collect();
    assert_eq!(held, said);
}
