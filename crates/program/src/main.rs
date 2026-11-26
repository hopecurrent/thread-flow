// SPDX-License-Identifier: LicenseRef-Proprietary
//! The entry point: reads the command line and the environment, and hands
//! them to the composition root.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    thread_flow_program::run::main(&args, &|name| std::env::var(name).ok())
}
