// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! `C-generated-types`, as  and  decided:
//! the template's TypeScript is generated at build time and kept in
//! `app/generated/rubric/`, and a test fails a stale copy. It mirrors the core
//! protocol's own check rather than crossing it: these files are the
//! template's, and the screens read them with the core carrying none of the
//! template.
//! To write the files again after a change, run this test with
//! `THREAD_FLOW_WRITE_TYPES=1`.

use std::fs;
use std::path::{Path, PathBuf};

use rubric::Template;
use ts_rs::TS;

const HEADER: &str = "// SPDX-License-Identifier: LicenseRef-Proprietary\n";

/// Each generated file's name and its text, with the licence line in front.
fn generate(dir: &Path) -> Vec<(String, String)> {
    Template::export_all(
        &ts_rs::Config::default()
            .with_out_dir(dir)
            .with_import_extension(Some("ts")),
    )
    .expect("the template's types export");
    let mut files: Vec<(String, String)> = fs::read_dir(dir)
        .expect("the folder of generated types is readable")
        .filter_map(|entry| {
            let path = entry.expect("a folder entry").path();
            let name = path.file_name()?.to_string_lossy().into_owned();
            let text = fs::read_to_string(&path).ok()?;
            Some((name, format!("{HEADER}{text}")))
        })
        .filter(|(name, _)| name.ends_with(".ts"))
        .collect();
    files.sort();
    files
}

/// What the repo keeps for `name`, when it keeps the file at all.
fn kept(dir: &Path, name: &str) -> Option<String> {
    fs::read_to_string(dir.join(name)).ok()
}

#[test]
fn c_generated_types_the_typescript_in_the_repo_matches_the_templates_types() {
    // The core protocol's types own `app/generated/` whole, and its
    // own test removes any other file there. The template's types are not the
    // core's and do not cross its protocol, so they keep a folder of their own.
    let kept_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../app/generated/rubric");
    let scratch = std::env::temp_dir().join(format!("gt-rubric-types-{}", std::process::id()));
    fs::create_dir_all(&scratch).expect("a scratch folder");
    let fresh = generate(&scratch);
    fs::remove_dir_all(&scratch).ok();
    assert!(!fresh.is_empty(), "the template exported no type");
    let write = std::env::var_os("THREAD_FLOW_WRITE_TYPES").is_some();
    let stale: Vec<&(String, String)> = fresh
        .iter()
        .filter(|(name, text)| kept(&kept_dir, name).as_deref() != Some(text.as_str()))
        .collect();
    if write {
        if stale.is_empty() {
            return;
        }
        fs::create_dir_all(&kept_dir).expect("the folder of the template's types");
        fresh.iter().for_each(|(name, text)| {
            fs::write(kept_dir.join(name), text).expect("a generated file is written")
        });
    }
    assert!(
        stale.is_empty(),
        "stale: {:?}; run with THREAD_FLOW_WRITE_TYPES=1 to write them again",
        stale.iter().map(|(name, _)| name).collect::<Vec<_>>()
    );
}
