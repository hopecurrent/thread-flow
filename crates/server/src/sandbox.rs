// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the program needs to start the sandbox runtime, which a card's local
//! scripts run inside: the folder a Node installation lives in, the runtime's
//! own package, and the folders a shell needs. Node and the shell are found on the `PATH` by
//! [`thread_flow_system::find_program`].

use std::path::{Path, PathBuf};

/// The folder a Node installation lives in: two above its program, as in
/// `PREFIX/bin/node`. A script inside the sandbox needs to read it, since
/// Node reads its own files.
#[must_use]
pub fn prefix_of(node: &Path) -> Option<PathBuf> {
    node.parent().and_then(Path::parent).map(Path::to_path_buf)
}

/// The folder a script inside the sandbox reads for the runtime itself: the
/// runtime's package, one above the folder of its entry file, as in
/// `PACKAGE/dist/cli.js`. The runtime runs its own programs inside the
/// walls, before the script: on Linux `vendor/seccomp/ARCH/apply-seccomp`,
/// beside `dist`, not in it. An entry file whose package would be the root
/// of the disk reads its own folder alone.
#[must_use]
pub fn package_of(runtime: &Path) -> Option<PathBuf> {
    let folder = runtime.parent()?;
    let package = folder
        .parent()
        .filter(|package| package.parent().is_some())
        .unwrap_or(folder);
    Some(package.to_path_buf())
}

/// The folders a shell needs to run: the folder the shell is in, and the
/// folder its resolved program is in. The sandbox runtime starts the shell
/// by name from `PATH`, so the sandbox must read both the name's folder and
/// the program's, since a symlink may point elsewhere.
#[must_use]
pub fn shell_folders(shell: &Path, resolved: Option<&Path>) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    for path in [Some(shell), resolved].into_iter().flatten() {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            let parent = parent.to_path_buf();
            if !folders.contains(&parent) {
                folders.push(parent);
            }
        }
    }
    folders
}
