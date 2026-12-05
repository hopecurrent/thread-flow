// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! `C-generated-types`: the TypeScript the screens read is generated from
//! the core's types, and the copy in the repo is never stale.
//! To write the files again after a change, run this test with
//! `THREAD_FLOW_WRITE_TYPES=1`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use thread_flow_protocol::{Change, Intent, Primitive, Shape, View, Window};
use ts_rs::TS;

const HEADER: &str = "// SPDX-License-Identifier: LicenseRef-Proprietary\n";

/// Every generated file under `dir`, by name, with the licence line first.
fn read_all(dir: &Path) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    fs::read_dir(dir)
        .expect("the folder of generated types is readable")
        .for_each(|entry| {
            let path = entry.expect("a folder entry").path();
            if path.extension().is_some_and(|e| e == "ts") {
                let name = path
                    .file_name()
                    .expect("a file name")
                    .to_string_lossy()
                    .into_owned();
                files.insert(
                    name,
                    fs::read_to_string(&path).expect("a generated file is text"),
                );
            }
        });
    files
}

fn generate(dir: &Path) -> BTreeMap<String, String> {
    Intent::export_all(
        &ts_rs::Config::default()
            .with_out_dir(dir)
            .with_import_extension(Some("ts")),
    )
    .expect("the intents export");
    View::export_all(
        &ts_rs::Config::default()
            .with_out_dir(dir)
            .with_import_extension(Some("ts")),
    )
    .expect("the views export");
    Window::export_all(
        &ts_rs::Config::default()
            .with_out_dir(dir)
            .with_import_extension(Some("ts")),
    )
    .expect("the window exports");
    Change::export_all(
        &ts_rs::Config::default()
            .with_out_dir(dir)
            .with_import_extension(Some("ts")),
    )
    .expect("the change exports");
    Primitive::export_all(
        &ts_rs::Config::default()
            .with_out_dir(dir)
            .with_import_extension(Some("ts")),
    )
    .expect("the primitives export");
    Shape::export_all(
        &ts_rs::Config::default()
            .with_out_dir(dir)
            .with_import_extension(Some("ts")),
    )
    .expect("the shapes export");
    read_all(dir)
        .into_iter()
        .map(|(name, text)| {
            let text = if text.starts_with(HEADER) {
                text
            } else {
                format!("{HEADER}{text}")
            };
            (name, text)
        })
        .collect()
}

#[test]
fn c_generated_types_the_typescript_in_the_repo_matches_the_cores_types() {
    let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../app/generated");
    let scratch = std::env::temp_dir().join(format!("thread-flow-types-{}", std::process::id()));
    fs::create_dir_all(&scratch).expect("a scratch folder");
    let fresh = generate(&scratch);
    fs::remove_dir_all(&scratch).ok();
    if std::env::var_os("THREAD_FLOW_WRITE_TYPES").is_some() {
        fs::create_dir_all(&kept).expect("the folder of generated types");
        read_all(&kept).keys().for_each(|name| {
            fs::remove_file(kept.join(name)).expect("an old generated file goes");
        });
        fresh.iter().for_each(|(name, text)| {
            fs::write(kept.join(name), text).expect("a generated file is written");
        });
    }
    assert_eq!(
        read_all(&kept),
        fresh,
        "run with THREAD_FLOW_WRITE_TYPES=1 to write them again"
    );
}
