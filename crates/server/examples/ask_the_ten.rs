// SPDX-License-Identifier: LicenseRef-Proprietary
//! The program behind `cargo xtask questions`: the rubric's ten questions
//! about Thread Flow (`thread_flow_testkit::questions`) asked of a model
//! through the program's own run loop and model door, each answer graded with
//! no model, and a table of the scores printed
//! (`design/notes/2026-12-18-working-memory.md`, part 6).
//!
//! Each question is one run of the built-in assistant, told what the core
//! tells a run (`RUN-told-order`), in each mode asked for: `none`, with no
//! tool, and `look-up`, with only the `look-up` tool over Thread Flow's own
//! words, answered as the core answers it (`RUN-look-up`). It needs the
//! model running and reachable, so no test runs it. The answers go to
//! standard error as they come; the table goes to standard output. The host
//! is reached as the app reaches it, through the registry's profile
//! (`PROV-fields`), and the table ends with the reasoning effort each request
//! carried (`INF-effort`).

use futures::future::BoxFuture;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Instant, SystemTime};
use thread_flow_domain::usage::ModelUse;
use thread_flow_inference::{Lines, Reply, Request, Wire};
use thread_flow_persistence::MemoryStore;
use thread_flow_persistence::knowledge_index::{CoveredFolder, SqliteKnowledgeIndex};
use thread_flow_ports::host::{Ending, Model, Outcome, Question, Tool};
use thread_flow_ports::knowledge::Knowledge;
use thread_flow_server::inference::Over;
use thread_flow_server::inner::ours::Ours;
use thread_flow_server::inner::{Edges, Loop, LoopRequest, Stop};
use thread_flow_server::model_door::{self, ModelDoor};
use thread_flow_server::{own_words, registry, try_knowledge};
use thread_flow_service::context::{self, Told, Where};
use thread_flow_service::look_up::{self, About, Found};
use thread_flow_service::roles::Role;
use thread_flow_testkit::questions::{self, Graded, grade};

/// The usage of the command.
const USAGE: &str = "usage: cargo xtask questions [--model PROVIDER/MODEL] [--mode none|look-up]...\n\
needs the model running and reachable, so no test runs it";

/// The model asked when the command line names none.
const MODEL: &str = "ollama/gpt-oss:20b";

/// The modes there are today, in the order they are asked.
const MODES: [&str; 2] = ["none", "look-up"];

/// The built-in character each question is asked of.
const CHARACTER: &str = "assistant";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (model, modes) = match read(&args) {
        Ok(read) => read,
        Err(why) => return say(&format!("xtask questions: {why}\n{USAGE}"), 2),
    };
    let data = std::env::temp_dir().join(format!("thread-flow-questions-{}", std::process::id()));
    let asked = ask_all(&data, &model, &modes);
    // A folder that was never made is no failure.
    drop(fs::remove_dir_all(&data));
    match asked {
        Ok(table) => {
            // A reader that closed standard output has nowhere to be told so.
            drop(writeln!(std::io::stdout(), "{table}"));
            ExitCode::SUCCESS
        }
        Err(why) => say(&format!("xtask questions: {why}"), 1),
    }
}

/// Reads the command line: the model as `PROVIDER/MODEL`, and the modes.
fn read(args: &[String]) -> Result<(Model, Vec<String>), String> {
    let mut named = MODEL.to_owned();
    let mut modes = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--model" => named = rest.next().ok_or("--model needs PROVIDER/MODEL")?.clone(),
            "--mode" => {
                let mode = rest.next().ok_or("--mode needs none or look-up")?;
                if !MODES.contains(&mode.as_str()) {
                    return Err(format!("no mode '{mode}'"));
                }
                modes.push(mode.clone());
            }
            other => return Err(format!("no option '{other}'")),
        }
    }
    let (provider, model) = named
        .split_once('/')
        .ok_or("--model needs PROVIDER/MODEL")?;
    if modes.is_empty() {
        modes = MODES.iter().map(|mode| (*mode).to_owned()).collect();
    }
    Ok((
        Model {
            provider: provider.to_owned(),
            model: model.to_owned(),
        },
        modes,
    ))
}

/// Asks every question in every mode and gives the table.
fn ask_all(data: &Path, model: &Model, modes: &[String]) -> Result<String, String> {
    let ten = questions::ten()?;
    let index = Arc::new(Words::open(data).map_err(|err| format!("the own words: {err}"))?);
    let template = registry::templates()?
        .into_iter()
        .find(|template| template.id == CHARACTER)
        .ok_or("no assistant template")?;
    let at = registry::builtin_providers()?
        .into_iter()
        .find(|provider| provider.id == model.provider)
        .map(|provider| {
            if provider.hosted {
                Where::Hosted(provider.label)
            } else {
                Where::ThisDevice
            }
        });
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|err| format!("a runtime: {err}"))?;
    let wire = Arc::new(Tallied {
        over: Over::new(reqwest::Client::new()),
        efforts: Mutex::new(BTreeMap::new()),
    });
    let registered = Arc::new(Mutex::new(registry::load(&MemoryStore::new())?));
    let reach = model_door::registered(
        registered,
        Arc::clone(&wire) as Arc<dyn Wire>,
        Arc::new(|name: &str| std::env::var(name).ok()),
        data.join("env"),
    );
    let door = ModelDoor::new(reach, Arc::new(SystemTime::now));
    let ours = Ours::new(door);
    let mut graded: Vec<(String, Vec<(Graded, usize)>)> = Vec::new();
    for mode in modes {
        let looking = mode == "look-up";
        let told = Told {
            name: Some(template.name.clone()),
            at: at.clone(),
            tools: looking,
            look_up: looking,
            ..Told::of(Role::Doer)
        };
        let system = format!(
            "{}\n\n{}",
            context::told(&told, SystemTime::now(), 0),
            context::system_with(&template.prompt)
        );
        let tools = if looking {
            vec![Tool::LookUp]
        } else {
            Vec::new()
        };
        let mut row = Vec::new();
        for question in &ten {
            let edges = Arc::new(Asked {
                words: Arc::clone(&index),
                looked: AtomicUsize::new(0),
            });
            let request = LoopRequest {
                run: format!("{mode}-{}", question.id),
                cwd: data.to_path_buf(),
                system: system.clone(),
                prompt: question.question.clone(),
                model: model.clone(),
                tools: tools.clone(),
                entries: Vec::new(),
            };
            let began = Instant::now();
            let ran = runtime.block_on(ours.run(
                request,
                Arc::clone(&edges) as Arc<dyn Edges>,
                Stop::new(),
            ));
            let answer = match ran.ending {
                Ending::Done { text } => text,
                Ending::Failed { text } => format!("[the run failed: {text}]"),
                Ending::Stopped => String::from("[the run was stopped]"),
            };
            let looked = edges.looked.load(Ordering::SeqCst);
            drop(writeln!(
                std::io::stderr(),
                "== {mode} {} ({}s, {looked} look-ups)\n{}\n",
                question.id,
                began.elapsed().as_secs(),
                answer.trim()
            ));
            row.push((grade(question, &answer), looked));
        }
        graded.push((mode.clone(), row));
    }
    let mut out = table(model, &graded);
    let efforts = wire.efforts.lock().unwrap_or_else(PoisonError::into_inner);
    let _written = write!(
        out,
        "
reasoning effort per request:"
    );
    for (effort, count) in efforts.iter() {
        let _written = write!(out, " {effort} {count}");
    }
    Ok(out)
}

/// The wire to the host, counting the reasoning effort each request carries,
/// in either field a host takes it in (`INF-effort`).
struct Tallied {
    over: Over,
    efforts: Mutex<BTreeMap<String, usize>>,
}

impl Tallied {
    fn tally(&self, request: &Request) {
        let body: Value = serde_json::from_str(&request.body).unwrap_or(Value::Null);
        let effort = body
            .get("reasoning_effort")
            .or_else(|| body.pointer("/reasoning/effort"))
            .and_then(Value::as_str)
            .unwrap_or("(none)")
            .to_owned();
        *self
            .efforts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(effort)
            .or_default() += 1;
    }
}

impl Wire for Tallied {
    fn post(&self, request: Request) -> BoxFuture<'_, Result<Reply, String>> {
        self.tally(&request);
        self.over.post(request)
    }

    fn post_lines<'a>(
        &'a self,
        request: Request,
        line: Lines<'a>,
    ) -> BoxFuture<'a, Result<Reply, String>> {
        self.tally(&request);
        self.over.post_lines(request, line)
    }
}

/// The table: a line for each question with its score in each mode, then a
/// line for each mode with its totals.
fn table(model: &Model, graded: &[(String, Vec<(Graded, usize)>)]) -> String {
    let mut out = format!(
        "{}/{}: score per answer, W = a wrong claim, ? = admits not knowing, n = look-ups\n\n",
        model.provider, model.model
    );
    let _written = write!(out, "{:<16}", "question");
    for (mode, _) in graded {
        let _written = write!(out, "{mode:<18}");
    }
    out.push('\n');
    let count = graded.first().map_or(0, |(_, row)| row.len());
    for at in 0..count {
        let id = graded
            .first()
            .and_then(|(_, row)| row.get(at))
            .map_or("", |(one, _)| one.id.as_str());
        let _written = write!(out, "{id:<16}");
        for (_, row) in graded {
            if let Some((one, looked)) = row.get(at) {
                let marks = format!(
                    "{:.2}{}{} n={looked}",
                    one.score(),
                    if one.wrong.is_empty() { "" } else { " W" },
                    if one.admits { " ?" } else { "" },
                );
                let _written = write!(out, "{marks:<18}");
            }
        }
        out.push('\n');
    }
    let _written = writeln!(
        out,
        "\n{:<10}{:>8}{:>8}{:>14}{:>18}{:>20}",
        "mode", "score", "facts", "wrong claims", "honest unknowns", "confidently wrong"
    );
    for (mode, row) in graded {
        let score: f64 = row.iter().map(|(one, _)| one.score()).sum();
        let facts: usize = row.iter().map(|(one, _)| one.facts.len()).sum();
        let of: usize = row.iter().map(|(one, _)| one.facts_of).sum();
        let wrong = row.iter().filter(|(one, _)| !one.wrong.is_empty()).count();
        let unknowns = row.iter().filter(|(one, _)| one.unknown).count();
        let honest = row
            .iter()
            .filter(|(one, _)| one.unknown && one.score() > 0.0)
            .count();
        let confident = row
            .iter()
            .filter(|(one, _)| one.confidently_wrong())
            .count();
        let _written = writeln!(
            out,
            "{mode:<10}{:>8}{:>8}{wrong:>14}{:>18}{confident:>20}",
            format!("{score:.1}/{}", row.len()),
            format!("{facts}/{of}"),
            format!("{honest}/{unknowns}"),
        );
    }
    out.trim_end().to_owned()
}

/// Thread Flow's own words laid out under a data folder, and their index.
struct Words {
    folder: PathBuf,
    index: Mutex<SqliteKnowledgeIndex>,
}

impl Words {
    /// Lays the words out under `data` and indexes them.
    fn open(data: &Path) -> std::io::Result<Words> {
        let folder = own_words::lay_out(&data.join(look_up::OWN_WORDS))?;
        let rev = try_knowledge::revision()?;
        let root = folder.clone();
        let coverage = move |_: &str| {
            Ok(vec![CoveredFolder {
                folder: look_up::OWN_WORDS.to_owned(),
                root: root.clone(),
                rev: rev.clone(),
            }])
        };
        let file = data
            .join("knowledge")
            .join(format!("{}.sqlite", look_up::OWN_WORDS));
        let mut index = SqliteKnowledgeIndex::open(&file)?.with_coverage(coverage);
        index.index(look_up::OWN_WORDS)?;
        Ok(Words {
            folder,
            index: Mutex::new(index),
        })
    }

    /// What `look-up` answers for `query`: each passage the index finds,
    /// read from its document and said where it is from.
    fn look_up(&self, query: &str) -> std::io::Result<String> {
        let hits = self
            .index
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .search(look_up::OWN_WORDS, query, look_up::PASSAGES_MOST)?;
        let mut found = Vec::new();
        for hit in hits {
            let document = fs::read_to_string(self.folder.join(&hit.path))?;
            let (start, end) = (hit.lines.start, hit.lines.end);
            let text: Vec<&str> = document
                .lines()
                .skip(start.saturating_sub(1))
                .take(end.saturating_sub(start).saturating_add(1))
                .collect();
            let about: About = look_up::about(&document, start, end);
            found.push(Found {
                document: hit.path,
                about,
                text: text.join("\n"),
            });
        }
        Ok(look_up::answer(&found))
    }
}

/// The edges of one run: `look-up` answered from the words, every other
/// question refused, every tool call allowed, and nothing kept.
struct Asked {
    words: Arc<Words>,
    looked: AtomicUsize,
}

impl Edges for Asked {
    fn ask(&self, question: Question) -> BoxFuture<'_, Result<Outcome, String>> {
        let outcome = match question {
            Question::LookUp { query } => {
                self.looked.fetch_add(1, Ordering::SeqCst);
                match self.words.look_up(&query) {
                    Ok(answer) => Outcome::Lines {
                        lines: answer.lines().map(str::to_owned).collect(),
                        more: false,
                    },
                    Err(err) => Outcome::Refused {
                        reason: format!("the index did not answer: {err}"),
                    },
                }
            }
            _ => Outcome::Refused {
                reason: String::from("this run has no such tool"),
            },
        };
        Box::pin(async move { Ok(outcome) })
    }

    // The context goes as the loop kept it, and no call is refused.
    fn context(&self, messages: Vec<Value>) -> BoxFuture<'_, Result<Vec<Value>, String>> {
        Box::pin(std::future::ready(Ok(messages)))
    }

    fn permit(&self, _tool: &str, _args: &Value) -> BoxFuture<'_, Result<Option<String>, String>> {
        Box::pin(std::future::ready(Ok(None)))
    }

    fn entry(&self, _entry: Value) -> Result<(), String> {
        Ok(())
    }

    fn used(&self, _used: ModelUse) -> Result<(), String> {
        Ok(())
    }
}

/// Writes `message` to standard error and gives `code` to end with.
fn say(message: &str, code: u8) -> ExitCode {
    // Standard error is the last place to report to.
    drop(writeln!(std::io::stderr(), "{message}"));
    ExitCode::from(code)
}
