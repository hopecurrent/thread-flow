// SPDX-License-Identifier: LicenseRef-Proprietary
//! The shell's entry point. Everything is in the library, as Tauri's mobile
//! targets ask; the library sets up the log the core writes.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    thread_flow_shell_lib::run()
}
