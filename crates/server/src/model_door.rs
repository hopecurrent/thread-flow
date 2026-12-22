// SPDX-License-Identifier: LicenseRef-Proprietary
//! The model door (a Gateway): the one part that asks a model provider
//! anything (`specs/13-model-door.md`, `design/data.md`). A caller says what
//! the job is; the door holds everything that is the same for every call:
//! which provider, its address and key, the time limit, the wait a provider
//! asks for, and the most a small job may cost.
//!
//! Two kinds of call come through it. A [`Job`] is one small question with
//! one answer in a shape, asked of a character's model. A run's turn
//! ([`ModelDoor::turn`]) carries the conversation and the tools of a
//! character, whose model the person chose. Either way the model is a
//! character's, never the door's own (`DOOR-job`).

use crate::env_file::no_key;
use crate::registry::{Env, wire_profile};
use futures::future::BoxFuture;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};
use thread_flow_inference::ContextFrom;
use thread_flow_inference::{
    Adapters, Call, Failed, Hear, MaxPrice, Message, Model, Preferences, Providers, Reasoning,
    Role, Sampling, Shape, Stop, Turn, Wire, profiles,
};
use thread_flow_service::resources::Registry;
use tokio::sync::Semaphore;
use tokio::time::Instant;

/// The most a provider may charge for a small job, in dollars for a million
/// tokens.
pub const JOB_PRICE: MaxPrice = MaxPrice {
    input: 0.10,
    output: 0.30,
};

/// The most tokens a small job may send.
pub const JOB_IN_MOST: u32 = 16_000;

/// The most tokens a small job may be answered with.
pub const JOB_OUT_MOST: u32 = 4_000;

/// The longest a small job takes, every try and wait counted.
pub const JOB_TIME: Duration = Duration::from_secs(60);

/// The longest one turn of a run takes, every try and wait counted. A model
/// on the device may be slow, and a run's answer long.
pub const TURN_TIME: Duration = Duration::from_secs(600);

/// What a warm-up says: the fewest words a provider answers.
pub const WARM_WORDS: &str = "hi";

/// The most small jobs asked at once; the next waits for one to end.
pub const JOBS_AT_ONCE: usize = 8;

/// How many times one call is tried when the provider asks to be tried
/// again.
pub const TRIES: u32 = 3;

/// The wait before the second try when the provider names none; it doubles
/// for each try after.
const FIRST_WAIT: Duration = Duration::from_secs(1);

/// When to come back to a provider that names no time.
const COME_BACK: Duration = Duration::from_secs(60);

/// Why the door gives no answer. Each kind is one thing a caller can do
/// something about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The provider needs a key, and there is none or it is not accepted.
    NoKey(String),
    /// The provider is busy or did not answer in time; asking again at
    /// `until` may answer.
    Busy {
        /// The words.
        why: String,
        /// When to come back.
        until: SystemTime,
    },
    /// The model answered, and not in the shape the job asks for.
    WrongShape(String),
    /// The request is over its cap, or over what the model can read.
    TooLarge(String),
    /// The provider refused the request, and will refuse it again.
    Refused(String),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::NoKey(why)
            | Refusal::Busy { why, .. }
            | Refusal::WrongShape(why)
            | Refusal::TooLarge(why)
            | Refusal::Refused(why) => f.write_str(why),
        }
    }
}

/// One small job: the same instructions every time, one input, the shape of
/// the answer, and the model of the character it is asked of.
#[derive(Clone, Debug)]
pub struct Job {
    call: Call,
    shape: Arc<jsonschema::Validator>,
}

impl Job {
    /// The job that asks `model`, a character's model (the run's own
    /// character, unless the job names another), sends `instructions` first
    /// and `input` last, so a provider can reuse the repeated start, and asks
    /// for JSON that fits `schema`. It sends at most `most_in` tokens, counted as a token for
    /// every four bytes, and is answered with at most `most_out`.
    ///
    /// # Errors
    ///
    /// [`Refusal::TooLarge`] when the request is over `most_in`, and
    /// [`Refusal::Refused`] for a cap over the door's own or a schema that
    /// is not one.
    pub fn new(
        model: &thread_flow_ports::host::Model,
        instructions: &str,
        input: &str,
        schema: serde_json::Value,
        most_in: u32,
        most_out: u32,
    ) -> Result<Job, Refusal> {
        if most_in > JOB_IN_MOST || !(1..=JOB_OUT_MOST).contains(&most_out) {
            return Err(Refusal::Refused(format!(
                "a job sends at most {JOB_IN_MOST} tokens and is answered with 1 to {JOB_OUT_MOST}"
            )));
        }
        let shape = jsonschema::validator_for(&schema)
            .map_err(|err| Refusal::Refused(format!("the answer's schema: {err}")))?;
        let bytes = instructions.len() + input.len() + schema.to_string().len();
        let tokens = bytes.div_ceil(4);
        if tokens > most_in as usize {
            return Err(Refusal::TooLarge(format!(
                "the request is about {tokens} tokens, over its cap of {most_in}"
            )));
        }
        Ok(Job {
            call: Call {
                model: Model {
                    profile: model.provider.clone(),
                    model: model.model.clone(),
                },
                messages: vec![
                    Message::text(Role::System, instructions),
                    Message::text(Role::Person, input),
                ],
                tools: Vec::new(),
                shape: Shape::Json { schema },
                sampling: Sampling {
                    temperature: Some(0.0),
                    max_tokens: Some(most_out),
                    stop: Vec::new(),
                    reasoning: Some(Reasoning::None),
                },
                preferences: Preferences {
                    zdr: true,
                    max_price: Some(JOB_PRICE),
                    require_parameters: true,
                    ..Preferences::default()
                },
            },
            shape: Arc::new(shape),
        })
    }

    /// The answer in `turn`, when it has the job's shape.
    fn answer(&self, turn: Turn) -> Result<serde_json::Value, Refusal> {
        let Some(answer) = turn.json else {
            return Err(Refusal::WrongShape(String::from(
                "the model's answer is not JSON",
            )));
        };
        // The error's own words quote the answer, which is the model's and
        // may hold the person's; where it went wrong is enough.
        if let Err(err) = self.shape.validate(&answer) {
            return Err(Refusal::WrongShape(format!(
                "the model's answer does not fit the shape at {:?}",
                err.instance_path().to_string()
            )));
        }
        Ok(answer)
    }
}

/// Finds the host a provider's name stands for, ready to be called, or says
/// why it cannot be.
pub type Reach = Arc<dyn Fn(&str) -> Result<Arc<dyn Providers>, Refusal> + Send + Sync>;

/// The hosts the registry holds, reached over `wire`. The profile and its
/// key are read for each call, so one changed in Settings is used by the
/// next call without a restart (`PROV-live`). `env_file` is where the person
/// is told to write a key that is missing (`PROG-env-file`).
#[must_use]
pub fn registered(
    registry: Arc<Mutex<Registry>>,
    wire: Arc<dyn Wire>,
    env: Env,
    env_file: PathBuf,
) -> Reach {
    Arc::new(move |provider| {
        let profile = registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .provider(provider)
            .filter(|one| one.enabled)
            .cloned();
        let Some(profile) = profile else {
            return Err(Refusal::Refused(format!(
                "the provider {provider} is missing or disabled"
            )));
        };
        let profile = wire_profile(&profile, env.as_ref());
        let keys = profiles::keys(std::slice::from_ref(&profile), env.as_ref());
        if let (true, Some(name)) = (keys.is_empty(), profile.key_env.first()) {
            return Err(Refusal::NoKey(no_key(
                provider,
                name,
                &env_file.display().to_string(),
            )));
        }
        Ok(Arc::new(Adapters::new(
            Arc::clone(&wire),
            vec![profile],
            keys,
        )))
    })
}

/// Finds how many tokens a provider's model reads as it runs now, by the
/// provider's name and the model's, when the provider's profile says where to
/// read it; none when it does not say, or the read fails.
pub type Reads = Arc<dyn Fn(&str, &str) -> BoxFuture<'static, Option<u64>> + Send + Sync>;

/// The longest the door waits for a host on the device to say how much its
/// model reads.
pub const READ_TIME: Duration = Duration::from_secs(2);

/// The common shape of a [`Reads`] that asks a host on the device: find the
/// provider's profile, and hand `ask` the host's base URL (its
/// OpenAI-compatible address with `/v1` stripped), the model, and a client.
/// `ask` gives back what the host says, or none.
fn host_reads<F>(registry: Arc<Mutex<Registry>>, client: reqwest::Client, env: Env, ask: F) -> Reads
where
    F: Fn(String, String, reqwest::Client) -> BoxFuture<'static, Option<u64>>
        + Send
        + Sync
        + 'static,
{
    let ask = Arc::new(ask);
    Arc::new(move |provider, model| {
        let profile = registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .provider(provider)
            .cloned();
        let model = model.to_owned();
        let client = client.clone();
        let place = profile.map(|profile| wire_profile(&profile, env.as_ref()));
        let ask = Arc::clone(&ask);
        Box::pin(async move {
            let place = place?;
            match place.context_from? {
                ContextFrom::OllamaLoaded => {
                    let base = place.base_url.trim_end_matches('/');
                    let base = base.strip_suffix("/v1").unwrap_or(base).to_owned();
                    ask(base, model, client).await
                }
            }
        })
    })
}

/// What the registry's hosts say their models read as they run, asked over
/// `client`: for a profile whose context is Ollama's, the context `/api/ps`
/// names for the loaded model (`DOOR-reads`). Nothing is guessed: a model
/// that is not loaded, or a host that does not answer, reads none.
#[must_use]
pub fn loaded_context(registry: Arc<Mutex<Registry>>, client: reqwest::Client, env: Env) -> Reads {
    host_reads(registry, client, env, |base, model, client| {
        Box::pin(async move {
            let url = format!("{base}/api/ps");
            let answer = client.get(&url).timeout(READ_TIME).send().await.ok()?;
            if !answer.status().is_success() {
                return None;
            }
            ollama_loaded(&answer.text().await.ok()?, &model)
        })
    })
}

/// The context Ollama's `/api/ps` names for `model` while it is loaded.
#[must_use]
pub fn ollama_loaded(body: &str, model: &str) -> Option<u64> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    json.get("models")?
        .as_array()?
        .iter()
        .find(|one| {
            [one.get("name"), one.get("model")]
                .into_iter()
                .flatten()
                .any(|name| name.as_str() == Some(model))
        })?
        .get("context_length")?
        .as_u64()
}

/// What the registry's hosts say a model itself was built to read, asked
/// over `client`: for a profile whose context is Ollama's, the context
/// `/api/show` names for the model (`DOOR-reads`). Nothing is guessed: a
/// host that does not answer within [`READ_TIME`] reads none.
#[must_use]
pub fn declared_context(
    registry: Arc<Mutex<Registry>>,
    client: reqwest::Client,
    env: Env,
) -> Reads {
    host_reads(registry, client, env, |base, model, client| {
        Box::pin(async move {
            let url = format!("{base}/api/show");
            let answer = client
                .post(&url)
                .timeout(READ_TIME)
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(serde_json::json!({ "model": model }).to_string())
                .send()
                .await
                .ok()?;
            if !answer.status().is_success() {
                return None;
            }
            ollama_declared(&answer.text().await.ok()?)
        })
    })
}

/// The context Ollama's `/api/show` says `model` was built to read, from its
/// `model_info`: the largest number any `<architecture>.context_length` key
/// names. None when it says none.
#[must_use]
pub fn ollama_declared(body: &str) -> Option<u64> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    json.get("model_info")?
        .as_object()?
        .iter()
        .filter(|(key, _)| key.ends_with(".context_length"))
        .filter_map(|(_, value)| value.as_u64())
        .max()
}

/// The words for a model its provider runs with less context than a run
/// needs (`DOOR-context`): the model, the context it is loaded with, what the
/// run needs, and what to set. `declared` is the context the model itself was
/// built to read, when its provider says it.
#[must_use]
pub fn too_small(
    model: &thread_flow_ports::host::Model,
    loaded: u64,
    needs: u64,
    declared: Option<u64>,
) -> String {
    let name = format!("{}/{}", model.provider, model.model);
    match declared {
        Some(reads) if reads >= needs => {
            let set = if model.provider == "ollama" {
                format!("set OLLAMA_CONTEXT_LENGTH to at least {needs} and start Ollama again")
            } else {
                format!("start its provider with a context of at least {needs}")
            };
            format!(
                "the model {name} is loaded with a context of {loaded} tokens, less than the \
                 {needs} a run needs for its instructions, its tools and room for its answer; \
                 {set} (the model reads {reads})"
            )
        }
        Some(reads) => format!(
            "the model {name} reads {reads} tokens, less than the {needs} a run needs for its \
             instructions, its tools and room for its answer; give the character a model that \
             reads more"
        ),
        None => format!(
            "the model {name} is loaded with a context of {loaded} tokens, less than the {needs} \
             a run needs for its instructions, its tools and room for its answer; start its \
             provider with a larger context"
        ),
    }
}

/// The door. A clone is the same door.
#[derive(Clone)]
pub struct ModelDoor {
    reach: Reach,
    now: Arc<dyn Fn() -> SystemTime + Send + Sync>,
    jobs: Arc<Semaphore>,
    reads: Option<Reads>,
    declared: Option<Reads>,
}

impl ModelDoor {
    /// The door to the hosts `reach` finds, telling the time by `now`.
    #[must_use]
    pub fn new(reach: Reach, now: Arc<dyn Fn() -> SystemTime + Send + Sync>) -> ModelDoor {
        ModelDoor {
            reach,
            now,
            jobs: Arc::new(Semaphore::new(JOBS_AT_ONCE)),
            reads: None,
            declared: None,
        }
    }

    /// The same door, asking `reads` how many tokens a run's model reads.
    #[must_use]
    pub fn reading(mut self, reads: Reads) -> ModelDoor {
        self.reads = Some(reads);
        self
    }

    /// The same door, asking `reads` how many tokens a run's model was built
    /// to read (`DOOR-reads`).
    #[must_use]
    pub fn declaring(mut self, reads: Reads) -> ModelDoor {
        self.declared = Some(reads);
        self
    }

    /// How many tokens `model` reads as its provider runs it now, when the
    /// provider says (`DOOR-reads`).
    pub async fn reads(&self, model: &thread_flow_ports::host::Model) -> Option<u64> {
        let reads = self.reads.as_ref()?;
        reads(&model.provider, &model.model).await
    }

    /// How many tokens `model` itself was built to read, when the provider
    /// says (`DOOR-reads`).
    pub async fn declared(&self, model: &thread_flow_ports::host::Model) -> Option<u64> {
        let reads = self.declared.as_ref()?;
        reads(&model.provider, &model.model).await
    }

    /// Whether a run that needs `needs` tokens beside its conversation can
    /// be answered by `model` as its provider runs it now, checked once
    /// before the run's first request (`DOOR-context`). `Ok` when the
    /// provider says nothing of its model's context, or the model reads
    /// enough; `Err` with the words when it does not.
    ///
    /// # Errors
    ///
    /// The words naming the model, the context read, and what the run needs.
    pub async fn fits(
        &self,
        model: &thread_flow_ports::host::Model,
        needs: u64,
    ) -> Result<(), String> {
        let Some(loaded) = self.reads(model).await else {
            return Ok(());
        };
        if loaded >= needs {
            return Ok(());
        }
        let declared = self.declared(model).await;
        Err(too_small(model, loaded, needs, declared))
    }

    /// Does one small job, and gives its answer in its shape.
    ///
    /// # Errors
    ///
    /// The [`Refusal`] that says why there is no answer.
    pub async fn job(&self, job: Job) -> Result<serde_json::Value, Refusal> {
        let end = Instant::now() + JOB_TIME;
        let place = tokio::time::timeout_at(end, self.jobs.acquire()).await;
        let Ok(Ok(_place)) = place else {
            return Err(self.busy("too many small jobs are asked at once", COME_BACK));
        };
        let turn = self.ask(&job.call, end, &Stop::new(), None).await?;
        job.answer(turn)
    }

    /// Makes one turn of a character's run: `call` names the model the
    /// character has. Once `stop` is thrown nothing more is asked.
    ///
    /// # Errors
    ///
    /// The [`Refusal`] that says why there is no turn.
    pub async fn turn(&self, call: Call, stop: &Stop) -> Result<Turn, Refusal> {
        self.ask(&call, Instant::now() + TURN_TIME, stop, None)
            .await
    }

    /// Makes one turn of a character's run as [`ModelDoor::turn`] does, and
    /// tells `hear` each piece of the answer's words as the provider writes
    /// them, when it streams (`DOOR-stream`).
    ///
    /// # Errors
    ///
    /// The [`Refusal`] that says why there is no turn.
    pub async fn turn_heard(&self, call: Call, stop: &Stop, hear: Hear) -> Result<Turn, Refusal> {
        self.ask(&call, Instant::now() + TURN_TIME, stop, Some(hear))
            .await
    }

    /// Loads `model` at its provider before a person's first request, so the
    /// wait for a model on the device to load is not inside that request: the
    /// smallest call a provider takes, a word in and one token back, with no
    /// tools (`DOOR-warm`). It is no run: nothing keeps it, and no use of it
    /// is told.
    ///
    /// # Errors
    ///
    /// The [`Refusal`] that says why the model is not loaded.
    pub async fn warm(&self, model: &thread_flow_ports::host::Model) -> Result<(), Refusal> {
        let call = Call {
            model: Model {
                profile: model.provider.clone(),
                model: model.model.clone(),
            },
            messages: vec![Message::text(Role::Person, WARM_WORDS)],
            tools: Vec::new(),
            shape: Shape::Text,
            sampling: Sampling {
                max_tokens: Some(1),
                ..Sampling::default()
            },
            preferences: Preferences::default(),
        };
        match self
            .ask(&call, Instant::now() + TURN_TIME, &Stop::new(), None)
            .await
        {
            // A model that answered with no text, such as one that reasoned
            // through its one token, is loaded (`DOOR-warm`).
            Ok(_) | Err(Refusal::WrongShape(_)) => Ok(()),
            Err(refusal) => Err(refusal),
        }
    }

    /// Asks the provider, and again after the wait it asks for, until it
    /// answers, refuses, has been tried [`TRIES`] times, or would go past
    /// `end`. With `hear`, each piece of the answer's words is told as it
    /// comes.
    async fn ask(
        &self,
        call: &Call,
        end: Instant,
        stop: &Stop,
        hear: Option<Hear>,
    ) -> Result<Turn, Refusal> {
        let host = (self.reach)(&call.model.profile)?;
        let mut backoff = FIRST_WAIT;
        for tries_left in (0..TRIES).rev() {
            let asked = match &hear {
                Some(hear) => host.call_heard(call.clone(), stop.clone(), Arc::clone(hear)),
                None => host.call(call.clone(), stop.clone()),
            };
            let Ok(answered) = tokio::time::timeout_at(end, asked).await else {
                return Err(self.busy("the provider did not answer in time", COME_BACK));
            };
            let (why, after) = match answered {
                Ok(turn) => return Ok(turn),
                Err(Failed::Retryable { why, after }) => (why, after),
                Err(Failed::ContextTooLarge(why)) => return Err(Refusal::TooLarge(why)),
                // The model answered, with no text: not the shape asked for.
                Err(Failed::Empty(why)) => return Err(Refusal::WrongShape(why)),
                // The one such failure past `reach` is a key not accepted.
                Err(Failed::Fatal(why)) => return Err(Refusal::NoKey(why)),
                Err(Failed::Quota(why) | Failed::Refused(why)) => {
                    return Err(Refusal::Refused(why));
                }
            };
            let wait = after.unwrap_or(backoff);
            if tries_left == 0 || stop.is_stopped() || Instant::now() + wait >= end {
                return Err(self.busy(&why, after.unwrap_or(COME_BACK)));
            }
            tokio::time::sleep(wait).await;
            backoff *= 2;
        }
        Err(self.busy("the provider was not asked", COME_BACK))
    }

    fn busy(&self, why: &str, wait: Duration) -> Refusal {
        Refusal::Busy {
            why: why.to_owned(),
            until: (self.now)() + wait,
        }
    }
}
