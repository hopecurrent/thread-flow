// SPDX-License-Identifier: LicenseRef-Proprietary
//! One run of the command, or a whole talk of several, over a scripted
//! stand-in for the model's wire. No test here reaches a model or holds a
//! key, and the home is a scratch folder of the test's own.

use super::{Scratch, host_says, weave_folder};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use thread_flow_inference::{Adapters, Reply, Request, Wire, profiles};
use thread_flow_walk::find::Places;
use thread_flow_walk::job::{Job, jobs};
use thread_flow_walk::settings::Settings;
use thread_flow_walk::walk::Walk;

pub const Q_FILE: &str = "Which file holds the weave? For example ~/work/tiny.stol.json.";
/// What the walk asks once the file `~/Desktop/tiny.stol.json` is taken.
pub fn q_name() -> String {
    format!(
        "What do you want to call the weave at {}?",
        super::tilde("Desktop/tiny.stol.json")
    )
}
pub const WHICH: &str = "Which of these do you want? 1. Add a folder Thread Flow works in. 2. Add a weave Thread Flow runs.";

/// A wire that answers each request with the next of its bodies, the last
/// one again after that, and keeps each request.
struct Scripted {
    status: u16,
    bodies: Vec<String>,
    sent: Mutex<Vec<Request>>,
}

impl Wire for Scripted {
    fn post(
        &self,
        request: Request,
    ) -> Pin<Box<dyn Future<Output = Result<Reply, String>> + Send + '_>> {
        let mut sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        let body = self.bodies.get(sent.len()).or(self.bodies.last());
        let reply = Reply {
            status: self.status,
            headers: Vec::new(),
            body: body.cloned().unwrap_or_default(),
        };
        sent.push(request);
        Box::pin(async move { Ok(reply) })
    }
}

/// The kept jobs.
pub fn kept_jobs() -> Vec<Job> {
    jobs(&weave_folder().join("jobs").to_string_lossy()).expect("the kept jobs")
}

/// The facts of the kept job `add-a-weave`: a file, then a name.
pub fn wanted() -> Value {
    let text = std::fs::read_to_string(weave_folder().join("jobs/add-a-weave.json"));
    let job: Value = serde_json::from_str(&text.expect("the job")).expect("JSON");
    job["wanted"].clone()
}

/// One fact of `form`, with `more` laid over it.
pub fn fact(name: &str, form: &str, more: &Value) -> Value {
    let mut fact = json!({
        "name": name,
        "question": format!("What {name}?"),
        "description": format!("The {name} of it."),
        "example": "Red",
        "form": form,
    });
    fact.as_object_mut()
        .expect("an object")
        .extend(more.as_object().expect("an object").clone());
    fact
}

/// One fact of each form the model reads with no path.
pub fn plain() -> Value {
    json!([
        fact("name", "text", &json!({"example": "Tiny"})),
        fact("port", "port", &json!({"example": "8080"})),
        fact("colour", "one-of", &json!({"choices": ["Red", "green"]})),
    ])
}

/// A home with one weave's file on its desktop, and one in a folder of its
/// own.
pub fn home() -> Scratch {
    let home = Scratch::new("walking");
    home.file("Desktop/tiny.stol.json", "{}");
    home.file("work/other.stol.json", "{}");
    home
}

/// A home with two weaves' files on its desktop.
pub fn home_of_two() -> Scratch {
    let home = home();
    home.file("Desktop/loop.stol.json", "{}");
    home
}

/// What one run gave, and what went to the model's wire.
#[derive(Debug)]
pub struct Ran {
    pub record: Result<Value, String>,
    pub sent: Vec<Request>,
}

impl Ran {
    /// One field of the record printed.
    pub fn field(&self, name: &str) -> Value {
        self.record
            .as_ref()
            .expect("a record")
            .get(name)
            .cloned()
            .unwrap_or(Value::Null)
    }

    /// One working field of the record printed, under `walk`.
    pub fn working(&self, name: &str) -> Value {
        self.field("walk").get(name).cloned().unwrap_or(Value::Null)
    }

    /// The question and the sentence beside it.
    pub fn asks(&self) -> (Value, Value) {
        (self.field("question"), self.field("said"))
    }

    /// The body of the request at `at`.
    pub fn body(&self, at: usize) -> Value {
        serde_json::from_str(&self.sent.get(at).expect("a request").body).expect("JSON")
    }

    /// What the model was handed beside the prompt, in the request at `at`.
    pub fn handed(&self, at: usize) -> String {
        self.body(at)["messages"][1]["content"]
            .as_str()
            .expect("the text")
            .to_owned()
    }

    /// The prompt of the request at `at`.
    pub fn prompt(&self, at: usize) -> Value {
        self.body(at)["messages"][0]["content"].clone()
    }
}

/// What a run is given beside the record.
pub struct Given<'a> {
    pub status: u16,
    pub bodies: Vec<String>,
    pub key: bool,
    pub home: Option<&'a Scratch>,
    pub folders: Vec<PathBuf>,
    pub jobs: Vec<Job>,
    pub settings: Settings,
}

impl<'a> Given<'a> {
    /// A host that answers 200 with the model saying each of `contents` in
    /// turn, a key, no home, and no job.
    pub fn says(contents: &[&str]) -> Given<'a> {
        Given {
            status: 200,
            bodies: contents.iter().map(|content| host_says(content)).collect(),
            key: true,
            home: None,
            folders: Vec::new(),
            jobs: Vec::new(),
            settings: Settings::kept().expect("the kept settings"),
        }
    }

    /// The same on a device whose home is `home`.
    pub fn at(self, home: &'a Scratch) -> Given<'a> {
        Given {
            home: Some(home),
            ..self
        }
    }

    /// The same with the kept jobs.
    pub fn with_jobs(self) -> Given<'a> {
        Given {
            jobs: kept_jobs(),
            ..self
        }
    }

    /// Runs once over `record`.
    pub fn run(&self, record: Value) -> Ran {
        let wire = Arc::new(Scripted {
            status: self.status,
            bodies: self.bodies.clone(),
            sent: Mutex::new(Vec::new()),
        });
        let profile = profiles::all()
            .expect("the profiles")
            .into_iter()
            .find(|profile| profile.name == self.settings.profile)
            .expect("the profile");
        let keys = BTreeMap::from([(profile.name.clone(), String::from("sk-test"))]);
        let adapters = Adapters::new(wire.clone(), vec![profile], keys);
        let places = Places {
            home: self.home.map(|home| home.root().to_path_buf()),
            folders: self.folders.clone(),
        };
        let walk = Walk {
            settings: &self.settings,
            providers: &adapters,
            no_key: (!self.key).then_some("OPENROUTER_API_KEY"),
            places: &places,
            jobs: &self.jobs,
        };
        let record = futures::executor::block_on(walk.run(record));
        let sent = wire
            .sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        Ran { record, sent }
    }
}

/// A talk: a record that goes from one run to the next, as the weave and the
/// card take it there.
pub struct Talk<'a> {
    home: &'a Scratch,
    jobs: Vec<Job>,
    record: Value,
}

impl<'a> Talk<'a> {
    /// A talk that begins with a card's `statement`, and the model's
    /// `replies` to it: the talk, and what its first run gave.
    pub fn opens(
        home: &'a Scratch,
        jobs: Vec<Job>,
        statement: &str,
        replies: &[&str],
    ) -> (Talk<'a>, Ran) {
        let record = json!({"statement": statement});
        let mut talk = Talk { home, jobs, record };
        let ran = talk.run(replies);
        (talk, ran)
    }

    /// A talk of one job's facts whose first question was asked.
    pub fn of(home: &'a Scratch, wanted: &Value) -> Talk<'a> {
        let mut talk = Talk {
            home,
            jobs: Vec::new(),
            record: json!({"walk": {"wanted": wanted}}),
        };
        talk.run(&[]);
        talk
    }

    /// A talk of the job `add-a-weave` whose first question was asked.
    pub fn of_a_weave(home: &'a Scratch) -> Talk<'a> {
        let reply = r#"{"job": "add-a-weave", "slots": {"file": null, "name": null}}"#;
        Talk::opens(home, kept_jobs(), "add a weave", &[reply]).0
    }

    /// A talk of the job `add-a-weave` in which the tiny file on the desktop
    /// was taken and its name asked for.
    pub fn of_the_tiny_one(home: &'a Scratch) -> Talk<'a> {
        let chosen = r#"{"job": "add-a-weave", "slots": {"file": {"in": "desktop"}}}"#;
        let picked = r#"{"slots": {"file": "~/Desktop/tiny.stol.json"}}"#;
        let statement = "add the tiny weave on my desktop";
        Talk::opens(home, kept_jobs(), statement, &[chosen, picked]).0
    }

    /// The person types `answer`, and the model says each of `replies`.
    pub fn answer(&mut self, answer: &str, replies: &[&str]) -> Ran {
        self.record["answer"] = json!(answer);
        self.record["answered"] = json!(true);
        self.run(replies)
    }

    fn run(&mut self, replies: &[&str]) -> Ran {
        let given = Given {
            jobs: self.jobs.clone(),
            ..Given::says(replies).at(self.home)
        };
        let ran = given.run(self.record.clone());
        self.record = ran.record.clone().expect("a record");
        ran
    }
}
