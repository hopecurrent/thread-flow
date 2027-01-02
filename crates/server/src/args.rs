// SPDX-License-Identifier: LicenseRef-Proprietary
//! The command line of the core program. It reads no file and no
//! environment itself: the caller hands both in.

use crate::log::Level;
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;
use thread_flow_ports::host::Model;

/// The port the protocol listens on unless told otherwise.
pub const DEFAULT_PORT: u16 = 1421;

/// The name of the person's character unless told otherwise.
pub const DEFAULT_CHARACTER: &str = "character";

/// How often the outside is polled unless told otherwise.
pub const DEFAULT_POLL: Duration = Duration::from_secs(60);

/// What `--help` prints.
pub const HELP: &str = "\
thread-flow-hub: thread-flow's server.

Usage: thread-flow-hub [OPTIONS]

Options:
  --data DIR         Where the records are kept. Default: the person's data
                     folder for thread-flow on this system.
  --folder DIR       The working folder characters may read and change.
                     Default: DATA/work.
  --port N           The port of the protocol, on 127.0.0.1. Default: 1421.
  --screens DIR      The built screens to serve. Default: none served.
  --node PATH        The Node program that runs the sandbox runtime.
                     Default: node.
  --sandbox FILE     The sandbox runtime's entry file. A card's local scripts
                     run inside it, and with none given they are refused.
  --script-read DIR  A folder a card's local scripts may read, besides the
                     working folder, such as a toolchain's. Scripts run
                     only with --sandbox. May be given more than once.
  --model NAME       The model characters use: PROVIDER/MODEL, as rig's catalog
                     names it. The provider's key comes from its variable,
                     such as OPENROUTER_API_KEY, on a line NAME=value of
                     the file DATA/env, or in the environment. Default:
                     $THREAD_FLOW_MODEL, or none, and then no character runs.
  --character NAME   The name of the person's character. Default: character.
  --allow-origin URL An origin, besides the server's own and the shell's,
                     whose pages may use the protocol: a developer's server
                     for the screens. May be given more than once.
  --poll SECONDS     How often the folders outside are polled for what
                     happened to a card's work. Default: 60. Zero turns the
                     poll off.
  --log LEVEL        How much the log says, on standard error and in a file
                     a day in DATA/logs: error, warn, info or verbose. Each
                     level shows the levels before it. Default: warn. Each
                     line is one JSON object.
  --network          Log every network access as well: the protocol's
                     listener and each request it serves, and each HTTP
                     request a character's model makes.
                     Never a header, a query string or a body.
  --tape             Keep a tape of everything that crosses the service's edge,
                     in DATA/tapes, for a test to replay: each event, each
                     call through a port with its answer, and each view.
                     It holds what the person and the models wrote.
  --record-context DIR
                     Record each model request and its answer, whole, one
                     file for each run in DIR, for a person to read. Off by
                     default, and never a line in the log; a recording is
                     its own file, as a tape is.
  --migrate          Bring persistence in DATA forward to the shape this build
                     holds, keeping a copy of it as it was beside it, and
                     exit. A start does the same by itself; this does it
                     ahead of time.
  -h, --help         Print this help.
  -V, --version      Print the version.

The protocol takes intents only from a screen that shows its token. The
server makes a token at each start and keeps it in DATA/protocol.token,
unless THREAD_FLOW_TOKEN in the environment holds one of 32 characters or more.

Exit status: 0 after a clean stop, 2 for a bad command line, and 3 when the
server cannot start.";

/// What the program prints for `--version`.
pub const VERSION: &str = concat!("thread-flow-hub ", env!("CARGO_PKG_VERSION"));

/// The options of one run of the program.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// Where the records are kept.
    pub data: PathBuf,
    /// The working folder; `data/work` when not given.
    pub folder: Option<PathBuf>,
    /// The place the design-loop weave is read from: the folder that holds
    /// the weave. `THREAD_FLOW_DESIGN_LOOP` names it when this is not given,
    /// and a start with neither refuses, because the app reads no weave from
    /// its own tree (`WEAVE-builtin`).
    pub design_loop: Option<PathBuf>,
    /// The port of the protocol.
    pub port: u16,
    /// The built screens to serve.
    pub screens: Option<PathBuf>,
    /// The Node program, which runs the sandbox runtime.
    pub node: String,
    /// The sandbox runtime's entry file; a card's scripts run inside it,
    /// and are refused when none is given.
    pub sandbox: Option<PathBuf>,
    /// The folders a card's local scripts may read, besides the working
    /// folder: the toolchains.
    pub script_reads: Vec<PathBuf>,
    /// The model characters use.
    pub model: Option<Model>,
    /// The character's name.
    pub character: String,
    /// The origins whose pages may use the protocol, besides the program's
    /// own and the shell's.
    pub origins: Vec<String>,
    /// The protocol's token, when the shell that started the program chose
    /// it; else the program makes its own.
    pub token: Option<String>,
    /// How often the outside is polled.
    pub poll: Duration,
    /// How much the log says.
    pub log: Level,
    /// Whether the log holds every network access.
    pub network: bool,
    /// Whether to keep a tape of the core's edge.
    pub tape: bool,
    /// Where to record the model boundary, one file for each run; none when
    /// the flag is not given, and then nothing is recorded.
    pub record_context: Option<PathBuf>,
    /// Whether to bring the store forward and exit, instead of running.
    pub migrate: bool,
}

impl Options {
    /// The options of a command line that names only the data folder.
    #[must_use]
    pub fn with_defaults(data: PathBuf) -> Options {
        Options {
            data,
            folder: None,
            design_loop: None,
            port: DEFAULT_PORT,
            screens: None,
            node: String::from("node"),
            sandbox: None,
            script_reads: Vec::new(),
            model: None,
            character: String::from(DEFAULT_CHARACTER),
            origins: Vec::new(),
            token: None,
            poll: DEFAULT_POLL,
            log: Level::Warn,
            network: false,
            tape: false,
            record_context: None,
            migrate: false,
        }
    }
}

/// What the command line asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    /// Print the help.
    Help,
    /// Print the version.
    Version,
    /// Run the program.
    Run(Box<Options>),
}

/// Reads a model's name: `PROVIDER/MODEL`.
///
/// # Errors
///
/// A line for the person when the name is not `PROVIDER/MODEL`.
pub fn model(name: &str) -> Result<Model, String> {
    match name.split_once('/') {
        Some((provider, model)) if !provider.is_empty() && !model.is_empty() => Ok(Model {
            provider: provider.to_owned(),
            model: model.to_owned(),
        }),
        _ => Err(format!("the model {name:?} is not PROVIDER/MODEL")),
    }
}

/// The person's data folder for thread-flow: `thread-flow` in the folder
/// this system keeps a person's data of apps in
/// ([`thread_flow_system::app_data_folder`]): `%APPDATA%\thread-flow` on
/// Windows, `~/Library/Application Support/thread-flow` on a Mac,
/// `$XDG_DATA_HOME/thread-flow` or `~/.local/share/thread-flow` elsewhere.
///
/// # Errors
///
/// A line for the person when the environment does not name that folder.
pub fn default_data(env: &dyn Fn(&str) -> Option<String>) -> Result<PathBuf, String> {
    thread_flow_system::app_data_folder(&|name| env(name).map(OsString::from))
        .map(|base| base.join("thread-flow"))
        .map_err(|unset| format!("no --data was given and {unset} is not set"))
}

/// Reads the command line.
///
/// # Errors
///
/// A line for the person when an option is unknown, lacks its value, or
/// holds a value that cannot be read.
pub fn read(args: &[String], env: &dyn Fn(&str) -> Option<String>) -> Result<Asked, String> {
    let mut data = None;
    let mut folder = None;
    let mut port = DEFAULT_PORT;
    let mut screens = None;
    let mut node = String::from("node");
    let mut sandbox = None;
    let mut script_reads = Vec::new();
    let mut model_name = env("THREAD_FLOW_MODEL").filter(|name| !name.is_empty());
    let mut character = String::from(DEFAULT_CHARACTER);
    let mut origins = Vec::new();
    let mut poll = DEFAULT_POLL;
    let mut log = Level::Warn;
    let mut network = false;
    let mut tape = false;
    let mut record_context = None;
    let mut migrate = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || {
            rest.next()
                .cloned()
                .ok_or_else(|| format!("{arg} needs a value"))
        };
        match arg.as_str() {
            "-h" | "--help" => return Ok(Asked::Help),
            "-V" | "--version" => return Ok(Asked::Version),
            "--data" => data = Some(PathBuf::from(value()?)),
            "--folder" => folder = Some(PathBuf::from(value()?)),
            "--screens" => screens = Some(PathBuf::from(value()?)),
            "--node" => node = value()?,
            "--sandbox" => sandbox = Some(PathBuf::from(value()?)),
            "--script-read" => {
                script_reads.push(PathBuf::from(value()?));
                if script_reads.len() > 16 {
                    return Err(String::from("--script-read was given more than 16 times"));
                }
            }
            "--allow-origin" => {
                let origin = value()?;
                let named = origin.starts_with("http://") || origin.starts_with("https://");
                if !named || origin.ends_with('/') || origins.len() == 8 {
                    return Err(format!(
                        "--allow-origin {origin:?} is not an origin, or is one too many"
                    ));
                }
                origins.push(origin);
            }
            "--model" => model_name = Some(value()?),
            "--poll" => {
                let text = value()?;
                let seconds = text
                    .parse::<u64>()
                    .map_err(|_| format!("--poll {text:?} is not a number of seconds"))?;
                poll = Duration::from_secs(seconds);
            }
            "--network" => network = true,
            "--tape" => tape = true,
            "--record-context" => record_context = Some(PathBuf::from(value()?)),
            "--migrate" => migrate = true,
            "--log" => {
                let name = value()?;
                log = Level::named(&name)
                    .ok_or_else(|| format!("--log {name:?} is not error, warn, info or verbose"))?;
            }
            "--character" => {
                character = value()?;
                if character.is_empty() || character.len() > 64 {
                    return Err(String::from("--character needs a name of 1 to 64 bytes"));
                }
            }
            "--port" => {
                let text = value()?;
                port = text
                    .parse()
                    .ok()
                    .filter(|&p| p != 0)
                    .ok_or_else(|| format!("--port {text:?} is not a port"))?;
            }
            other => return Err(format!("unknown option {other:?}; try --help")),
        }
    }
    // Read after the options, so a bad token does not keep the help away.
    let token = env("THREAD_FLOW_TOKEN").filter(|token| !token.is_empty());
    let plain = |token: &String| {
        token.len() >= 32
            && token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    };
    if token.as_ref().is_some_and(|token| !plain(token)) {
        return Err(String::from(
            "THREAD_FLOW_TOKEN needs 32 plain characters or more",
        ));
    }
    let data = match data {
        Some(data) => data,
        None => default_data(env)?,
    };
    let model = model_name.as_deref().map(model).transpose()?;
    Ok(Asked::Run(Box::new(Options {
        data,
        folder,
        design_loop: None,
        port,
        screens,
        node,
        sandbox,
        script_reads,
        model,
        character,
        origins,
        token,
        poll,
        log,
        network,
        tape,
        record_context,
        migrate,
    })))
}
