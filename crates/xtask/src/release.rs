// SPDX-License-Identifier: LicenseRef-Proprietary
//! A release: `cargo xtask release [--plan]`. The version being built is the
//! workspace's. When `CHANGELOG.md` exists, it holds a section for the
//! version, `## Version VERSION, not released`, with a line that says what
//! the release does to the store, `Store …`, such as `Store unchanged.`
//! The release checks the tree is clean, the section and its store line
//! when the changelog is there, and the full check passes; then it tags
//! `vVERSION`, starts the next version, one patch on, and commits. It never
//! pushes. Versions stay 0.0.x: anything may change between them.

use crate::run::{self, Failed};
use std::fs;

/// The usage of `cargo xtask release`.
pub const USAGE: &str = "usage: cargo xtask release [--plan]";

/// The files that state the version, each with the line that states it.
const STATED: [(&str, &str, &str); 3] = [
    ("Cargo.toml", "version = \"", "\""),
    ("app/src-tauri/tauri.conf.json", "\"version\": \"", "\""),
    ("app/screens/package.json", "\"version\": \"", "\""),
];

/// The version a file states after `before`, up to `after`.
#[must_use]
pub fn stated(text: &str, before: &str, after: &str) -> Option<String> {
    let start = text.find(before)? + before.len();
    let end = text[start..].find(after)? + start;
    Some(text[start..end].to_owned())
}

/// The next version, one patch on: `0.0.4` from `0.0.3`.
#[must_use]
pub fn next(version: &str) -> Option<String> {
    let mut parts: Vec<u64> = version
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    if parts.len() != 3 {
        return None;
    }
    parts[2] += 1;
    Some(format!("{}.{}.{}", parts[0], parts[1], parts[2]))
}

/// The heading of a version's section that is not released yet.
#[must_use]
pub fn unreleased(version: &str) -> String {
    format!("## Version {version}, not released")
}

/// Why the changelog is not ready for `version`, or none when it is: its
/// section is there, and says what the release does to the store.
#[must_use]
pub fn changelog_problem(changelog: &str, version: &str) -> Option<String> {
    let heading = unreleased(version);
    let Some(at) = changelog.find(&heading) else {
        return Some(format!("CHANGELOG.md has no section \"{heading}\""));
    };
    let section = &changelog[at + heading.len()..];
    let section = section.find("\n## ").map_or(section, |end| &section[..end]);
    if section.lines().any(|line| line.starts_with("Store ")) {
        None
    } else {
        Some(format!(
            "the section \"{heading}\" says nothing of the store: add a line \"Store …\", such as \"Store unchanged.\""
        ))
    }
}

/// The changelog with `version` marked released on `day`, and a section for
/// `following` above it.
#[must_use]
pub fn released(changelog: &str, version: &str, day: &str, following: &str) -> String {
    changelog.replacen(
        &unreleased(version),
        &format!(
            "{}\n\nStore unchanged.\n\n## Version {version}, released {day}",
            unreleased(following)
        ),
        1,
    )
}

/// The subjects of the release's two commits, in the form the commit hook
/// takes: a lowercase word first after the scope.
#[must_use]
pub fn subjects(version: &str, following: &str) -> (String, String) {
    (
        format!("chore(release): version {version}"),
        format!("chore(release): start version {following}"),
    )
}

/// Runs `cargo xtask release`.
pub fn release(args: &[String]) -> Result<(), Failed> {
    let plan = match args {
        [] => false,
        [one] if one == "--plan" => true,
        _ => return Err(Failed::new(format!("xtask release: {USAGE}"), 2)),
    };
    let refuse = |why: String| Failed::new(format!("xtask release: {why}"), 1);
    std::env::set_current_dir(crate::live::root())
        .map_err(|err| refuse(format!("the repo: {err}")))?;
    let cargo =
        fs::read_to_string("Cargo.toml").map_err(|err| refuse(format!("Cargo.toml: {err}")))?;
    let version = stated(&cargo, STATED[0].1, STATED[0].2)
        .ok_or_else(|| refuse(String::from("Cargo.toml states no version")))?;
    let following =
        next(&version).ok_or_else(|| refuse(format!("'{version}' is not MAJOR.MINOR.PATCH")))?;
    let changelog = match fs::read_to_string("CHANGELOG.md") {
        Ok(text) => Some(text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => return Err(refuse(format!("CHANGELOG.md: {err}"))),
    };
    if let Some(problem) = changelog
        .as_deref()
        .and_then(|text| changelog_problem(text, &version))
    {
        return Err(refuse(problem));
    }
    let (_, porcelain) = run::capture(&["git", "status", "--porcelain"])
        .map_err(|err| refuse(format!("git: {err}")))?;
    let clean = porcelain.trim().is_empty();
    println!("== release {version}, then {following}");
    println!("   cargo xtask check");
    let (released_as, started_as) = subjects(&version, &following);
    if changelog.is_some() {
        println!(
            "   CHANGELOG.md: \"{}\" becomes released today",
            unreleased(&version)
        );
        println!("   git commit \"{released_as}\", git tag -a v{version}");
    } else {
        println!("   no CHANGELOG.md; the release leaves no changelog section");
        println!("   git tag -a v{version}");
    }
    println!("   {following} in Cargo.toml, tauri.conf.json, package.json");
    println!("   git commit \"{started_as}\"; nothing is pushed");
    if plan {
        if !clean {
            println!("   (the tree is not clean, so a release would stop here)");
        }
        return Ok(());
    }
    if !clean {
        return Err(refuse(String::from(
            "the tree is not clean; commit or stash first",
        )));
    }
    crate::check::check(&[])?;
    // The day in UTC, as the first ten characters of RFC 3339 write it.
    let now = humantime::format_rfc3339_seconds(std::time::SystemTime::now()).to_string();
    let day = now.get(..10).unwrap_or(&now);
    if let Some(changelog) = &changelog {
        fs::write(
            "CHANGELOG.md",
            released(changelog, &version, day, &following),
        )
        .map_err(|err| refuse(format!("CHANGELOG.md: {err}")))?;
        run::run(&["git", "commit", "--quiet", "--all", "-m", &released_as])?;
    }
    run::run(&[
        "git",
        "tag",
        "-a",
        &format!("v{version}"),
        "-m",
        &format!("thread-flow {version}"),
    ])?;
    for (file, before, after) in STATED {
        let text = fs::read_to_string(file).map_err(|err| refuse(format!("{file}: {err}")))?;
        let from = format!("{before}{version}{after}");
        let to = format!("{before}{following}{after}");
        fs::write(file, text.replacen(&from, &to, 1))
            .map_err(|err| refuse(format!("{file}: {err}")))?;
    }
    run::run(&["cargo", "update", "--workspace", "--quiet"])?;
    run::run(&["git", "commit", "--quiet", "--all", "-m", &started_as])?;
    println!("== released {version}; push with: git push && git push origin v{version}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANGES: &str = "# Changes\n\n## Version 0.0.1, not released\n\nStore shape 3.\n\n- a thing\n\n## Version 0.0.0, released 2026-11-01\n\nStore shape 1.\n";

    #[test]
    fn the_cargo_version_is_read() {
        assert_eq!(
            stated(
                "[workspace.package]\nversion = \"0.0.1\"\n",
                "version = \"",
                "\""
            )
            .as_deref(),
            Some("0.0.1")
        );
    }

    #[test]
    fn the_next_version_is_one_patch_on() {
        assert_eq!(next("0.0.9").as_deref(), Some("0.0.10"));
    }

    #[test]
    fn a_version_of_four_parts_has_no_next() {
        assert_eq!(next("0.0.0.1"), None);
    }

    #[test]
    fn a_changelog_with_its_section_and_store_line_is_ready() {
        assert_eq!(changelog_problem(CHANGES, "0.0.1"), None);
    }

    #[test]
    fn a_changelog_with_no_section_is_not_ready() {
        assert!(changelog_problem(CHANGES, "0.0.2").is_some());
    }

    #[test]
    fn a_section_that_says_nothing_of_the_store_is_not_ready() {
        let changes = CHANGES.replace("Store shape 3.\n", "");
        assert!(
            changelog_problem(&changes, "0.0.1").is_some_and(|why| why.contains("Store")),
            "the next section's store line does not count"
        );
    }

    #[test]
    fn releasing_marks_the_day_and_opens_the_next_section() {
        let after = released(CHANGES, "0.0.1", "2026-11-25", "0.0.2");
        assert!(after.contains(
            "## Version 0.0.2, not released\n\nStore unchanged.\n\n## Version 0.0.1, released 2026-11-25\n\nStore shape 3."
        ));
    }
}
