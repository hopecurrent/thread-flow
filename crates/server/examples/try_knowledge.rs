// SPDX-License-Identifier: LicenseRef-Proprietary
//! The program behind `cargo xtask knowledge`: one question to the knowledge
//! index over Thread Flow's own words, answered on standard output
//! ([`thread_flow_server::try_knowledge`]). Without `--data` the words and
//! the index go to a folder of this run's own under the system's temporary
//! folder, removed when the run ends.

use std::fs;
use std::io::Write;
use std::process::ExitCode;
use thread_flow_server::try_knowledge::{USAGE, answer, read};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let asked = match read(&args) {
        Ok(asked) => asked,
        Err(why) => return say(&format!("xtask knowledge: {why}\n{USAGE}"), 2),
    };
    let own = std::env::temp_dir().join(format!("thread-flow-knowledge-{}", std::process::id()));
    let data = asked.data.as_ref().unwrap_or(&own);
    let answered = answer(data, &asked.question, asked.most);
    if asked.data.is_none() {
        // A folder that was never made is no failure.
        drop(fs::remove_dir_all(&own));
    }
    match answered {
        Ok(printed) => {
            // A reader that closed standard output has nowhere to be told so.
            drop(writeln!(std::io::stdout(), "{printed}"));
            ExitCode::SUCCESS
        }
        Err(why) => say(&format!("xtask knowledge: {why}"), 1),
    }
}

/// Writes `message` to standard error and gives `code` to end with.
fn say(message: &str, code: u8) -> ExitCode {
    // Standard error is the last place to report to.
    drop(writeln!(std::io::stderr(), "{message}"));
    ExitCode::from(code)
}
