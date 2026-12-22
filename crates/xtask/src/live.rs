// SPDX-License-Identifier: LicenseRef-Proprietary
//! One live hub from this worktree: `cargo xtask live [OPTIONS] [-- HUB_ARGS]`;
//! and the app, the Tauri shell with the core in its own process: `cargo
//! xtask app [OPTIONS]`, which takes the same options but a port, since the
//! app listens on none.
//! It builds the program and the screens, gives the instance its own port and
//! data folder, and runs `thread-flow-hub` in the foreground, so Ctrl-C stops
//! it and the trace shows on standard error. The provider keys reach the hub
//! from the environment it inherits; this command neither reads nor sets one.

use crate::machine::{self, Machine};
use crate::run::Failed;
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

/// The usage of `cargo xtask live`.
pub const USAGE: &str = "usage: cargo xtask live [--name N] [--port P] [--model M] \
[--folder DIR] [--log LEVEL] [--network] [--tape] [--record-context DIR] [--no-build] [--plan] [-- HUB_ARGS...]";

/// The usage of `cargo xtask app`.
pub const APP_USAGE: &str = "usage: cargo xtask app [--name N] [--model M] [--folder DIR] \
[--log LEVEL] [--network] [--dump] [--tape] [--record-context DIR] [--no-build] [--plan]";

/// Vite's port, which a hub never takes.
const VITE_PORT: u16 = 1420;

/// The token file the hub writes in its data folder at each start.
const TOKEN: &str = "protocol.token";

/// The sandbox runtime's entry file, under the worktree.
const SANDBOX: &str = "app/node_modules/@anthropic-ai/sandbox-runtime/dist/cli.js";

/// What `cargo xtask live` was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// The instance's name: `live` uses `~/thread-flow-data`, any other
    /// name `~/thread-flow-data-NAME`.
    pub name: String,
    /// The core protocol's port.
    pub port: u16,
    /// The model, or none to leave the hub's own default.
    pub model: Option<String>,
    /// The working folder, or none for the worktree.
    pub folder: Option<PathBuf>,
    /// The log's level.
    pub log: String,
    /// Whether the log holds every network access.
    pub network: bool,
    /// Whether the app's screens dump each page they draw.
    pub dump: bool,
    /// Whether the core keeps a tape of its edge.
    pub tape: bool,
    /// Where the core records the model boundary, one file for each run.
    pub record_context: Option<PathBuf>,
    /// Whether to build the program and the screens first.
    pub build: bool,
    /// Whether to print the command and run nothing.
    pub plan: bool,
    /// Words passed to the hub as they are.
    pub rest: Vec<String>,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            name: String::from("live"),
            port: 1421,
            model: None,
            folder: None,
            log: String::from("info"),
            network: false,
            dump: false,
            tape: false,
            record_context: None,
            build: true,
            plan: false,
            rest: Vec::new(),
        }
    }
}

/// Reads the arguments after `live`.
pub fn parse(args: &[String]) -> Result<Options, Failed> {
    let mut options = Options::default();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        let mut value = || {
            words
                .next()
                .cloned()
                .ok_or_else(|| Failed::new(format!("xtask live: {word} needs a value\n{USAGE}"), 2))
        };
        match word.as_str() {
            "--name" => options.name = value()?,
            "--port" => {
                let text = value()?;
                options.port = text
                    .parse()
                    .map_err(|_| Failed::new(format!("xtask live: '{text}' is not a port"), 2))?;
            }
            "--model" => options.model = Some(value()?),
            "--folder" => options.folder = Some(PathBuf::from(value()?)),
            "--log" => options.log = value()?,
            "--network" => options.network = true,
            "--dump" => options.dump = true,
            "--tape" => options.tape = true,
            "--record-context" => options.record_context = Some(PathBuf::from(value()?)),
            "--no-build" => options.build = false,
            "--plan" => options.plan = true,
            "--" => {
                options.rest = words.by_ref().cloned().collect();
            }
            other => {
                return Err(Failed::new(
                    format!("xtask live: no option '{other}'\n{USAGE}"),
                    2,
                ));
            }
        }
    }
    if options.port == VITE_PORT {
        return Err(Failed::new(
            format!("xtask live: {VITE_PORT} is Vite's port; choose 1421 or above"),
            2,
        ));
    }
    if !is_a_name(&options.name) {
        return Err(Failed::new(
            format!(
                "xtask live: '{}' is not a name for a data folder",
                options.name
            ),
            2,
        ));
    }
    Ok(options)
}

/// Whether `name` names one folder, and the same one, on every system:
/// letters and digits of ASCII, `-`, `_`, and `.` inside it. So no name
/// holds a separator of folders, a trailing one as in `a/` or `a/.`
/// included, nor a `:`, which on Windows names a stream of a file, nor an
/// ending `.`, which Windows drops; `.` and `..` are no names.
#[must_use]
pub fn is_a_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.ends_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// The path of `relative`, written with `/` as the tree's files name one,
/// under `root`, a part at a time, so it is written as this system writes
/// a path.
#[must_use]
pub fn under(root: &Path, relative: &str) -> PathBuf {
    relative
        .split('/')
        .fold(root.to_path_buf(), |path, part| path.join(part))
}

/// The program `name` in `folder`, by the file name this system gives it.
#[must_use]
pub fn executable_in(folder: &Path, name: &str) -> PathBuf {
    folder.join(Machine::this().executable(name))
}

/// The program `name` that cargo builds, under the worktree `root`.
#[must_use]
pub fn built(root: &Path, name: &str) -> PathBuf {
    executable_in(&under(root, "target/debug"), name)
}

/// The person's home folder, or a failure of `command` that says there is
/// none.
pub fn home(command: &str) -> Result<PathBuf, Failed> {
    machine::home().ok_or_else(|| {
        Failed::new(
            format!("xtask {command}: no home folder: HOME is not set"),
            2,
        )
    })
}

/// The instance's data folder under `home`.
#[must_use]
pub fn data_folder(home: &Path, name: &str) -> PathBuf {
    if name == "live" {
        home.join("thread-flow-data")
    } else {
        home.join(format!("thread-flow-data-{name}"))
    }
}

/// The hub's arguments for `options`, with the worktree at `root`, the
/// person's home at `home`, and the sandbox runtime when the desk has it.
#[must_use]
pub fn hub_args(
    options: &Options,
    root: &Path,
    home: &Path,
    sandbox: Option<&Path>,
) -> Vec<String> {
    let folder = options.folder.clone().unwrap_or_else(|| root.to_path_buf());
    let mut args = vec![
        String::from("--data"),
        data_folder(home, &options.name).display().to_string(),
        String::from("--folder"),
        folder.display().to_string(),
        String::from("--port"),
        options.port.to_string(),
        String::from("--screens"),
        under(root, "app/screens/dist").display().to_string(),
        String::from("--log"),
        options.log.clone(),
    ];
    if let Some(sandbox) = sandbox {
        args.push(String::from("--sandbox"));
        args.push(sandbox.display().to_string());
        // A card's build reads the Rust toolchain.
        args.extend([".cargo", ".rustup"].iter().flat_map(|dir| {
            [
                String::from("--script-read"),
                home.join(dir).display().to_string(),
            ]
        }));
    }
    if let Some(model) = &options.model {
        args.push(String::from("--model"));
        args.push(model.clone());
    }
    if options.network {
        args.push(String::from("--network"));
    }
    if options.tape {
        args.push(String::from("--tape"));
    }
    if let Some(record_context) = &options.record_context {
        args.push(String::from("--record-context"));
        args.push(record_context.display().to_string());
    }
    args.extend(options.rest.iter().cloned());
    args
}

/// The worktree's root: two folders above this crate's manifest.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// Runs `cargo xtask live`.
pub fn live(args: &[String]) -> Result<(), Failed> {
    let options = parse(args)?;
    if options.dump {
        return Err(Failed::new(
            format!("xtask live: only the app dumps its screens; see cargo xtask app\n{USAGE}"),
            2,
        ));
    }
    let root = root();
    let home = home("live")?;
    let sandbox = Some(under(&root, SANDBOX)).filter(|path| path.is_file());
    let words = hub_args(&options, &root, &home, sandbox.as_deref());
    let binary = built(&root, "thread-flow-hub");

    println!("== live {}", options.name);
    if options.plan {
        println!("   {} {}", binary.display(), words.join(" "));
        return Ok(());
    }
    std::env::set_current_dir(&root)
        .map_err(|err| Failed::new(format!("xtask live: {}: {err}", root.display()), 1))?;
    if options.build {
        crate::build::build(&[String::from("server"), String::from("screens")])?;
    }
    if TcpListener::bind(("127.0.0.1", options.port)).is_err() {
        return Err(Failed::new(
            format!("xtask live: port {} is already in use", options.port),
            3,
        ));
    }
    let data = data_folder(&home, &options.name);
    fs::create_dir_all(&data)
        .map_err(|err| Failed::new(format!("xtask live: {}: {err}", data.display()), 1))?;
    // A token left by the last hub is not this hub's.
    let token = data.join(TOKEN);
    if let Err(err) = fs::remove_file(&token)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        return Err(Failed::new(
            format!("xtask live: {}: {err}", token.display()),
            1,
        ));
    }
    let mut child = Command::new(&binary)
        .args(&words)
        .spawn()
        .map_err(|err| Failed::new(format!("xtask live: {}: {err}", binary.display()), 1))?;
    announce(&token, options.port);
    let status = child
        .wait()
        .map_err(|err| Failed::new(format!("xtask live: the hub: {err}"), 1))?;
    if status.success() {
        Ok(())
    } else {
        Err(Failed::new(
            format!("xtask live: the hub stopped with {status}"),
            status
                .code()
                .and_then(|code| u8::try_from(code).ok())
                .unwrap_or(1),
        ))
    }
}

/// Prints the page's address once the hub has written its token, or says it
/// did not within a few seconds.
fn announce(token: &Path, port: u16) {
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(10) {
        if let Ok(text) = fs::read_to_string(token) {
            let text = text.trim();
            if !text.is_empty() {
                eprintln!("== open http://127.0.0.1:{port}/#token={text}");
                return;
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
    eprintln!(
        "== no token at {} yet; the hub's log says why",
        token.display()
    );
}

/// The environment the shell hands the core it links, for `options`, with the
/// worktree at `root` and the person's home at `home`. The model goes as
/// `THREAD_FLOW_MODEL`; the provider keys are already in the environment.
#[must_use]
pub fn app_env(options: &Options, root: &Path, home: &Path) -> Vec<(String, String)> {
    let folder = options.folder.clone().unwrap_or_else(|| root.to_path_buf());
    let mut env = vec![
        (
            String::from("THREAD_FLOW_DATA"),
            data_folder(home, &options.name).display().to_string(),
        ),
        (
            String::from("THREAD_FLOW_FOLDER"),
            folder.display().to_string(),
        ),
        (String::from("THREAD_FLOW_LOG"), options.log.clone()),
    ];
    if let Some(model) = &options.model {
        env.push((String::from("THREAD_FLOW_MODEL"), model.clone()));
    }
    if options.network {
        env.push((String::from("THREAD_FLOW_NETWORK"), String::from("1")));
    }
    if options.dump {
        env.push((String::from("THREAD_FLOW_DUMP"), String::from("1")));
    }
    if options.tape {
        env.push((String::from("THREAD_FLOW_TAPE"), String::from("1")));
    }
    if let Some(record_context) = &options.record_context {
        env.push((
            String::from("THREAD_FLOW_RECORD_CONTEXT"),
            record_context.display().to_string(),
        ));
    }
    env
}

/// Runs `cargo xtask app`: builds the screens and the shell, which links
/// the core, and runs it in the foreground; closing its window, or Ctrl-C,
/// ends it.
pub fn app(args: &[String]) -> Result<(), Failed> {
    let options = parse(args)?;
    if args.iter().any(|arg| arg == "--port") {
        return Err(Failed::new(
            format!("xtask app: the app listens on no port\n{APP_USAGE}"),
            2,
        ));
    }
    if !options.rest.is_empty() {
        return Err(Failed::new(
            format!("xtask app: the app takes no words for the core\n{APP_USAGE}"),
            2,
        ));
    }
    let root = root();
    let home = home("app")?;
    let env = app_env(&options, &root, &home);
    let binary = built(&root, "thread-flow-shell");

    println!("== app {}", options.name);
    let words: Vec<String> = env
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    if options.plan {
        println!("   {} {}", words.join(" "), binary.display());
        return Ok(());
    }
    std::env::set_current_dir(&root)
        .map_err(|err| Failed::new(format!("xtask app: {}: {err}", root.display()), 1))?;
    if options.build {
        crate::build::build(&[String::from("screens")])?;
        // The screens built into the binary, as an installed app has them.
        crate::run::run(&[
            "cargo",
            "build",
            "-p",
            "thread-flow-shell",
            "--features",
            "custom-protocol",
        ])?;
    }
    let data = data_folder(&home, &options.name);
    fs::create_dir_all(&data)
        .map_err(|err| Failed::new(format!("xtask app: {}: {err}", data.display()), 1))?;
    let status = Command::new(&binary)
        .envs(env)
        .status()
        .map_err(|err| Failed::new(format!("xtask app: {}: {err}", binary.display()), 1))?;
    if status.success() {
        Ok(())
    } else {
        Err(Failed::new(
            format!("xtask app: the shell stopped with {status}"),
            status
                .code()
                .and_then(|code| u8::try_from(code).ok())
                .unwrap_or(1),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data folder's name is one folder on every system.
    #[test]
    fn a_name_is_one_folder_and_nothing_more() {
        assert_eq!(
            [
                is_a_name("demo"),
                is_a_name("demo-2"),
                is_a_name(""),
                is_a_name("a/b"),
                is_a_name(".."),
                is_a_name("."),
                is_a_name("/abs"),
            ],
            [true, true, false, false, false, false, false]
        );
    }

    /// A name with a trailing separator, a stream of a file, or a dot at
    /// either end names no one folder on every system.
    #[test]
    fn a_name_that_some_system_reads_otherwise_is_refused() {
        assert_eq!(
            [
                is_a_name("a/"),
                is_a_name("a/."),
                is_a_name(r"a\b"),
                is_a_name("x:y"),
                is_a_name("demo:stream"),
                is_a_name("demo."),
                is_a_name(".demo"),
                is_a_name("v1.2"),
                is_a_name("my_demo"),
            ],
            [false, false, false, false, false, false, false, true, true]
        );
    }

    /// A path of the tree is joined a part at a time, as the system writes
    /// one.
    #[test]
    fn a_path_of_the_tree_is_joined_a_part_at_a_time() {
        assert_eq!(
            under(Path::new("root"), "app/screens/dist"),
            Path::new("root").join("app").join("screens").join("dist")
        );
    }
}
