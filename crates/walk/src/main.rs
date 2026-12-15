// SPDX-License-Identifier: LicenseRef-Proprietary
//! The entry point: the record on standard input, the new record on
//! standard output, and status 0 whenever a record is printed
//! (`WALK-command`).

use std::io::Read;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut input = String::new();
    let answered = std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|err| format!("the record on standard input: {err}"))
        .and_then(|_| {
            thread_flow_walk::http::answered(&input, &args, &|name| std::env::var(name).ok())
        });
    match answered {
        Ok(record) => {
            println!("{record}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("walk: {why}");
            ExitCode::from(1)
        }
    }
}
