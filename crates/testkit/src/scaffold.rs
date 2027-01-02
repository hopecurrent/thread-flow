// SPDX-License-Identifier: LicenseRef-Proprietary
//! The scaffold `stol new NAME` writes, for a machine that keeps no `stol`:
//! the folders a weave grows into, and the weave and case it starts from. A
//! test that builds its own weave writes the real files over this one.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Runs `stol new NAME` in `root`, and says whether it wrote the scaffold. The
/// stol is the one `STOL` names, else `stol` on the path.
pub fn by_stol(root: &Path, name: &str) -> bool {
    let stol = std::env::var_os("STOL").unwrap_or_else(|| "stol".into());
    Command::new(stol)
        .arg("new")
        .arg(name)
        .current_dir(root)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Writes the scaffold `stol new NAME` writes into `woven`, the weave's own
/// folder: the folders a weave grows into, and the weave and case it starts
/// from.
pub fn write(woven: &Path, name: &str) {
    for folder in ["cases", "leaves", "lib", "guidelines", "prompts"] {
        std::fs::create_dir_all(woven.join(folder)).expect("the scaffold's folders can be made");
    }
    std::fs::write(woven.join(format!("{name}.stol.json")), WEAVE)
        .expect("the scaffold's weave can be written");
    std::fs::write(
        woven.join("cases/a-record-is-taken-in.json"),
        CASE.replace("walk-through", name),
    )
    .expect("the scaffold's case can be written");
}

/// The weave `stol new` writes: one state and one way out, a record posted to
/// it going from `new` to `done`.
pub const WEAVE: &str = r#"{
  "$schema": "https://raw.githubusercontent.com/hopecurrent/stol/main/schema/weavecode.schema.json",
  "weavecode": 0.1,
  "why": "walk-through takes a record in and lets it rest: the least weave that runs, to grow into the weave you mean.",
  "start": "new",
  "state": {
    "new": {
      "why": "A record that was just posted, and nothing has been done with it yet; its one way out sends it on to done, where it rests.",
      "move": [{ "go": "done" }]
    },
    "done": {
      "why": "The record has been taken in, and the weave has nothing more to do with it.",
      "rests": "finished"
    }
  }
}
"#;

/// The one case `stol new` writes.
pub const CASE: &str = r#"{ "weave": "../walk-through.stol.json",
  "why": "A record posted to the weave goes from its start to where it rests.",
  "post": [ {"id": "r1"} ],
  "expect": { "r1": {"trace": ["new", "done"], "rests": "finished"} } }
"#;

/// A place holding every file the design-loop weave is laid out with, written
/// in `place` rather than read from a tree, so a test needs no weave in the
/// tree (`WEAVE-builtin`). The weave file is the scaffold weave and the rest
/// carry a line each; a test about the layout reads this place, and a test
/// that starts the weave runs the scaffold.
pub fn design_loop_place(place: &Path) -> PathBuf {
    for file in thread_flow_server::design_loop::FILES {
        let path = place.join(*file);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("the place's folder can be made");
        }
        let text = if *file == thread_flow_server::design_loop::WEAVECODE {
            WEAVE
        } else {
            "a fixture's file\n"
        };
        std::fs::write(&path, text).expect("the place's file can be written");
    }
    place.to_path_buf()
}
