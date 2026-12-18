// SPDX-License-Identifier: LicenseRef-Proprietary
//! The shell's entry point on a desktop. Everything is in the library, as
//! Tauri's mobile targets ask: a phone or tablet starts the library itself
//! (`one_system::phone::start`), and the tests drive what the app runs. The library
//! sets up the log the core writes.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    thread_flow_shell_lib::run()
}
