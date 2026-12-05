// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The spec's change table names every kind of change the domain has
//! (`TASK-entry` in `specs/01-domain.md`).

use thread_flow_domain::entry::Change;

/// The table's name for each kind of change. The match has no wild card, so a
/// new variant stops this test from compiling until it is named here.
macro_rules! change_kinds {
    ($($kind:ident => $name:literal),+ $(,)?) => {
        /// The names the spec's change table uses, one for each kind.
        const TABLE_NAMES: &[&str] = &[$($name),+];

        fn table_name(change: &Change) -> &'static str {
            match change {
                $(Change::$kind { .. } => $name),+
            }
        }

        const _: fn(&Change) -> &'static str = table_name;
    };
}

change_kinds! {
    Add => "add",
    Draft => "draft",
    Link => "link",
    Make => "move",
    Counter => "counter",
    ReportDone => "report done",
    Lapse => "lapse",
    GiveTo => "hand over",
    SortAs => "sort",
    OwnPriority => "priority",
    Spend => "spend",
    Use => "use",
    Brief => "brief",
    Needs => "needs",
    Drop => "drop",
    Retitle => "retitle",
    Scripts => "scripts",
    Practice => "practice",
    Assign => "assign",
    Block => "block",
    Claim => "claim",
    Wait => "wait",
    Wake => "wake",
    Finish => "finish",
    Fail => "fail",
    Release => "release",
    Gate => "gate",
    Merge => "merge",
    Retract => "retract",
}

/// The first column of the spec's change table, in the order the table gives it.
fn table_kinds(spec: &str) -> Vec<&str> {
    let from = spec
        .find("| the change | what it holds | what it does |")
        .expect("the change table");
    let rest = &spec[from..];
    let to = rest.find("\n\n").expect("the table ends");
    rest[..to]
        .lines()
        .skip(2)
        .map(|line| line.split('|').nth(1).expect("a first cell").trim())
        .collect()
}

/// Every kind of change the domain has appears in the spec's change table, and
/// the table adds no kind the domain does not have (`TASK-entry`).
#[test]
fn task_entry_the_change_table_names_every_kind_of_change() {
    let spec = include_str!("../../../specs/01-domain.md");
    let mut specified = table_kinds(spec);
    let mut named = TABLE_NAMES.to_vec();
    specified.sort_unstable();
    named.sort_unstable();
    assert_eq!(
        named, specified,
        "the spec's change table and the code differ"
    );
}
