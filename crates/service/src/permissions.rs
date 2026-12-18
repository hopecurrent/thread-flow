// SPDX-License-Identifier: LicenseRef-Proprietary
//! The permissions check: before any action, code decides *alone*,
//! *propose* or *never*. The
//! model's words never reach this decision: it reads the tool's name, its
//! arguments, and the working folder.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use thread_flow_ports::Files;
use thread_flow_protocol::{ActionKind, LIMITS, Permission, PermissionRow, cut};

/// What the permissions say for each kind of action. A kind with no
/// row is *never*.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Permissions {
    rows: BTreeMap<ActionKind, Permission>,
}

impl Permissions {
    /// Permissions that allow nothing.
    #[must_use]
    pub fn none() -> Permissions {
        Permissions {
            rows: BTreeMap::new(),
        }
    }

    /// The permissions a character starts with until a definition gives its own:
    /// it calls the AI, writes its own entries and works on files in the
    /// working folder alone; it proposes what reaches other people, new
    /// sources, timers, accounts and money; and it never erases and never
    /// changes a definition.
    #[must_use]
    pub fn for_a_new_character() -> Permissions {
        Permissions::none()
            .with(ActionKind::CallAi, Permission::Alone)
            .with(ActionKind::WriteEntry, Permission::Alone)
            .with(ActionKind::ChangeFile, Permission::Alone)
            .with(ActionKind::Publish, Permission::Propose)
            .with(ActionKind::Send, Permission::Propose)
            .with(ActionKind::ReadSource, Permission::Propose)
            .with(ActionKind::Schedule, Permission::Propose)
            .with(ActionKind::AccountOrMoney, Permission::Propose)
            .with(ActionKind::Erase, Permission::Never)
            .with(ActionKind::ChangeDefinition, Permission::Never)
    }

    /// The same permissions with one kind set.
    #[must_use]
    pub fn with(mut self, action: ActionKind, permission: Permission) -> Permissions {
        self.rows.insert(action, permission);
        self
    }

    /// What the permissions say for one kind.
    #[must_use]
    pub fn get(&self, action: ActionKind) -> Permission {
        self.rows.get(&action).copied().unwrap_or(Permission::Never)
    }

    /// Every row, in the order of [`ActionKind`].
    #[must_use]
    pub fn rows(&self) -> Vec<PermissionRow> {
        self.rows
            .iter()
            .map(|(&action, &permission)| PermissionRow { action, permission })
            .collect()
    }
}

/// The longest line of recipients an email may be sent to, in bytes. The
/// protocol carries the same limit; it is one number.
pub use thread_flow_protocol::NAME_BYTES;

/// The longest summary of a tool call: a name of [`NAME_BYTES`], a text of
/// 1,000 bytes, and 16 bytes for the words between, so a summary of a call
/// that can be shown is never cut.
pub const SUMMARY_BYTES: usize = 1216;

/// Whether a text a person is shown may run over several lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lines {
    /// One line: no line break.
    One,
    /// Line breaks and tabs are fine.
    Many,
}

/// Checks that a text can be shown to a person whole and as written: not
/// empty, at most `most` bytes, and holding no control character, no
/// character that draws nothing, and none that changes the order of what is
/// read.
///
/// # Errors
///
/// A line saying why it cannot.
pub fn showable(text: &str, most: usize, lines: Lines) -> Result<(), String> {
    if text.is_empty() {
        return Err(String::from("a name, a text or a path is empty"));
    }
    if text.len() > most {
        return Err(String::from(
            "a name, a text or a path is too long to show whole",
        ));
    }
    let hidden = |c: char| {
        let breaks = lines == Lines::Many && (c == '\n' || c == '\t');
        (c.is_control() && !breaks)
            || matches!(
                c,
                // Soft hyphen, direction marks, zero-width characters, line
                // and paragraph separators, embeddings and overrides,
                // invisible operators and deprecated format characters, the
                // byte-order mark, fillers that draw nothing, and tags.
                '\u{00AD}'
                    | '\u{061C}'
                    | '\u{115F}'
                    | '\u{1160}'
                    | '\u{180E}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{2028}'..='\u{202E}'
                    | '\u{2060}'..='\u{206F}'
                    | '\u{3164}'
                    | '\u{FEFF}'
                    | '\u{FFA0}'
                    | '\u{E0000}'..='\u{E007F}'
            )
    };
    if text.chars().any(hidden) {
        return Err(String::from(
            "a name, a text or a path holds a character that does not show",
        ));
    }
    Ok(())
}

/// The check's answer for one tool call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    /// What happens to the call.
    pub permission: Permission,
    /// The kind of action, when the tool is one the check knows.
    pub action: Option<ActionKind>,
    /// What the call would do, in a line a person reads.
    pub summary: String,
    /// Why, when the answer is *never*.
    pub reason: String,
}

/// The question tool's name. It has no kind of action, and the check lets it
/// through whatever the permissions say (`CORE-ask`).
const ASK: &str = "ask";

/// The tool by which a character proposes that a weave be added. Its call
/// is never *alone*: whatever the permissions say, it waits for the
/// person's yes (`WEAVE-propose-yes`).
pub const ADD_WEAVE: &str = "add-weave";

/// The key of an `add-weave` call's arguments, written by the host alone,
/// that names the `stol` release that checked the weave's file; with none,
/// nothing checked it (`WEAVE-propose-check`).
pub const CHECKED_BY: &str = "checked_by";

/// The tool that lists the weaves Thread Flow knows. The check takes it as it
/// takes `ls` of the working folder (`WEAVE-list-tool`).
pub const WEAVES: &str = "weaves";

/// The tool by which a character looks something up in Thread Flow's own
/// words. The check takes it as it takes `ls` of the working folder
/// (`RUN-look-up`).
pub const LOOK_UP: &str = crate::look_up::LOOK_UP;

/// Whether the tool reads what Thread Flow holds rather than a file, and so
/// names no path: the check takes it as it takes `ls` of the working folder
/// (`WEAVE-list-tool`, `RUN-look-up`).
fn reads_no_path(tool: &str) -> bool {
    matches!(tool, WEAVES | LOOK_UP)
}

/// The most needs one proposed weave may state (`WEAVE-propose-tool`).
pub const NEEDS_MOST: usize = 32;

/// What an `add-weave` call would do, in the one line the person reads:
/// the weave, its file, its port, and each thing it needs to reach with
/// where that is stated (`WEAVE-propose-permit`).
///
/// # Errors
///
/// A line saying why the call cannot be shown whole.
pub fn weave_summary(args: &Value) -> Result<String, String> {
    let text = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or("");
    showable(text("name"), NAME_BYTES, Lines::One)?;
    showable(text("file"), LIMITS.text_bytes, Lines::One)?;
    let port = match args.get("port") {
        None | Some(Value::Null) => String::from("any free port"),
        Some(port) => match port.as_u64().filter(|port| (1..=65535).contains(port)) {
            Some(port) => format!("port {port}"),
            None => return Err(String::from("the port is a whole number from 1 to 65535")),
        },
    };
    let Some(list) = args.get("needs").and_then(Value::as_array) else {
        return Err(String::from("the needs are not a list"));
    };
    if list.len() > NEEDS_MOST {
        return Err(format!("a weave states at most {NEEDS_MOST} needs"));
    }
    let checked = match args.get(CHECKED_BY) {
        None | Some(Value::Null) => String::from("not checked: no stol is kept on this device"),
        Some(version) => {
            let version = version.as_str().unwrap_or("");
            showable(version, NAME_BYTES, Lines::One)?;
            format!("checked by stol {version}")
        }
    };
    let mut needs = Vec::with_capacity(list.len());
    for one in list {
        let what = one.get("what").and_then(Value::as_str).unwrap_or("");
        showable(what, NAME_BYTES, Lines::One)?;
        // A weave's file states nothing of what it reaches, and Thread Flow
        // reads no threading for it, so no place a need names is confirmed:
        // each reads as the character's claim (`WEAVE-propose-check`).
        match one.get("said_in").and_then(Value::as_str) {
            Some("weave" | "threading" | "character") => {}
            _ => return Err(String::from("a need does not say where it is stated")),
        }
        needs.push(format!("{what} (only the character says)"));
    }
    let needs = if needs.is_empty() {
        String::from("nothing stated")
    } else {
        needs.join("; ")
    };
    let summary = format!(
        "add the weave {} from {}, at {port}; {checked}; it may reach: {needs}",
        text("name"),
        text("file")
    );
    if summary.len() > SUMMARY_BYTES {
        return Err(String::from(
            "a name, a text or a path is too long to show whole",
        ));
    }
    Ok(summary)
}

/// The kind of action a tool is. A tool the check does not know has no
/// kind, and never runs.
#[must_use]
pub fn kind_of(tool: &str) -> Option<ActionKind> {
    match tool {
        "read" | "edit" | "write" | "ls" | "find" | "grep" | "run" | WEAVES | LOOK_UP => {
            Some(ActionKind::ChangeFile)
        }
        "email" => Some(ActionKind::Send),
        "propose" => Some(ActionKind::WriteEntry),
        ADD_WEAVE => Some(ActionKind::ChangeDefinition),
        _ => None,
    }
}

/// Whether the tool works in a folder, the working folder when it names
/// none: the three that look, and `run`, which runs a script there.
#[must_use]
pub fn looks_in_a_folder(tool: &str) -> bool {
    matches!(tool, "ls" | "find" | "grep" | "run")
}

/// The real place of a path a tool named, when it is inside `folder`.
/// A relative path is taken from `folder`. Links are followed first, so a
/// link inside the folder that points outside it is outside.
///
/// # Errors
///
/// A line saying why, when the path is outside or the device cannot say.
pub fn inside(files: &dyn Files, folder: &Path, path: &str) -> Result<PathBuf, String> {
    if path.is_empty() {
        return Err(String::from("the path is empty"));
    }
    let real = files
        .resolve(&folder.join(path))
        .map_err(|err| format!("the device could not find the path: {err}"))?;
    if real.starts_with(folder) {
        Ok(real)
    } else {
        Err(String::from("the path is outside the working folder"))
    }
}

/// Checks one tool call (`C-actions-checked`). The order: the question tool
/// is *alone*, since asking the person is no action of its own (`CORE-ask`);
/// a tool the check does not know is *never*; a file tool whose path is
/// outside the working folder is *never*; otherwise the permissions decide.
#[must_use]
pub fn check(
    permissions: &Permissions,
    files: &dyn Files,
    folder: &Path,
    tool: &str,
    args: &Value,
) -> Checked {
    if tool == ASK {
        return Checked {
            permission: Permission::Alone,
            action: None,
            summary: String::from(ASK),
            reason: String::new(),
        };
    }
    let Some(mut action) = kind_of(tool) else {
        return Checked {
            permission: Permission::Never,
            action: None,
            summary: cut(tool, LIMITS.text_bytes),
            reason: String::from("the permissions name no such tool"),
        };
    };
    // A read-only file tool is a source read when the character may never
    // change a file but may read the source it was given. That is how the
    // auditor reads a folder without a tool that could write (`AUD-template`).
    let source_read = (matches!(tool, "read" | "ls" | "find" | "grep") || reads_no_path(tool))
        && permissions.get(action) == Permission::Never
        && permissions.get(ActionKind::ReadSource) != Permission::Never;
    if source_read {
        action = ActionKind::ReadSource;
    }
    let text = |key: &str| match (key, args.get(key).and_then(Value::as_str)) {
        // The tool takes no path, so a path given to it names nothing.
        ("path", _) if reads_no_path(tool) => ".",
        ("path", None | Some("")) if looks_in_a_folder(tool) => ".",
        (_, found) => found.unwrap_or(""),
    };
    // An email's recipients are a list, and the person reads them joined.
    let recipients = || match args.get("to") {
        Some(Value::Array(list)) => list
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", "),
        _ => text("to").to_owned(),
    };
    if tool == ADD_WEAVE {
        return weave_checked(permissions, files, folder, args);
    }
    let summary = match action {
        ActionKind::WriteEntry if tool == "propose" => String::from("propose cards"),
        ActionKind::Send => {
            format!("{tool} {}: {}", recipients(), text("subject"))
        }
        _ if reads_no_path(tool) => tool.to_owned(),
        _ => format!("{tool} {}", text("path")),
    };
    // The person's yes covers the whole call, so the whole call must fit
    // what the person is shown, with nothing in it that hides or reorders
    // what they read. A call that does not is never proposed.
    let shown = match action {
        ActionKind::Send => showable(&recipients(), NAME_BYTES, Lines::One)
            .and_then(|()| showable(text("subject"), LIMITS.text_bytes, Lines::One))
            .and_then(|()| showable(text("body"), LIMITS.text_bytes, Lines::Many)),
        _ => showable(text("path"), LIMITS.text_bytes, Lines::One),
    };
    let summary = cut(&summary, SUMMARY_BYTES);
    if let Err(reason) = shown {
        return Checked {
            permission: Permission::Never,
            action: Some(action),
            summary,
            reason,
        };
    }
    if action == ActionKind::ChangeFile
        && let Err(reason) = inside(files, folder, text("path"))
    {
        return Checked {
            permission: Permission::Never,
            action: Some(action),
            summary,
            reason,
        };
    }
    let permission = permissions.get(action);
    let reason = match permission {
        Permission::Never => String::from("the permissions never allow this"),
        Permission::Alone | Permission::Propose => String::new(),
    };
    Checked {
        permission,
        action: Some(action),
        summary,
        reason,
    }
}

/// The check of one `add-weave` call: the call must be shown whole and its
/// file must be inside the working folder, or it is *never*; the
/// permissions then say *never* or let it be proposed, and *alone* is
/// proposed too, so no weave is added without the person's yes
/// (`WEAVE-propose-permit`, `WEAVE-propose-yes`).
fn weave_checked(
    permissions: &Permissions,
    files: &dyn Files,
    folder: &Path,
    args: &Value,
) -> Checked {
    let action = ActionKind::ChangeDefinition;
    let never = |summary: String, reason: String| Checked {
        permission: Permission::Never,
        action: Some(action),
        summary,
        reason,
    };
    let summary = match weave_summary(args) {
        Ok(summary) => summary,
        Err(reason) => return never(String::from(ADD_WEAVE), reason),
    };
    let file = args.get("file").and_then(Value::as_str).unwrap_or("");
    if let Err(reason) = inside(files, folder, file) {
        return never(summary, reason);
    }
    match permissions.get(action) {
        Permission::Never => never(summary, String::from("the permissions never allow this")),
        Permission::Alone | Permission::Propose => Checked {
            permission: Permission::Propose,
            action: Some(action),
            summary,
            reason: String::new(),
        },
    }
}
