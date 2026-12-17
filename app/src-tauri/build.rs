// SPDX-License-Identifier: LicenseRef-Proprietary
//! Tauri's build step: it reads tauri.conf.json and the capabilities.
//!
//! On Windows Tauri calls a function only Common Controls 6 has, and a
//! program is given that version only when its manifest asks for it. Tauri's
//! build puts that manifest on the app's own program alone, so each test
//! program of this crate stopped before its first test, unable to find the
//! function. Here the same manifest goes into every program the crate links
//! instead: what one system alone has (decision 0025, point 1).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let target = |key: &str| std::env::var(key).unwrap_or_default();
    let mut attributes = tauri_build::Attributes::new();
    if target("CARGO_CFG_TARGET_OS") == "windows" && target("CARGO_CFG_TARGET_ENV") == "msvc" {
        attributes = attributes
            .windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg=/MANIFESTDEPENDENCY:type='win32' \
             name='Microsoft.Windows.Common-Controls' version='6.0.0.0' \
             processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
        );
    }
    tauri_build::try_build(attributes)?;
    Ok(())
}
