// SPDX-License-Identifier: LicenseRef-Proprietary
//! The contract suite of the folder port (`specs/06-resources.md`,
//! `FOLD-tests`): written once, and run over the fake and over the git
//! adapter.

use thread_flow_ports::folder::{Folder, Merge};

/// `FOLD-calls`: a merge lands on the branch it names and on no other, so
/// work that landed on one branch has not landed on the next.
///
/// `folders` holds the folder `repo` with the branches `main` and `other`,
/// and a commit `sha` that neither holds.
///
/// # Panics
///
/// When an answer is not the contract's.
pub fn a_merge_lands_on_the_branch_it_names(folders: &mut dyn Folder, sha: &str) {
    let answers = ["other", "main", "main", "other"]
        .map(|branch| folders.merge("repo", branch, sha).expect("a merge"));
    assert_eq!(
        answers,
        [Merge::Done, Merge::Done, Merge::Already, Merge::Already]
    );
}
