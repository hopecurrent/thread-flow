// SPDX-License-Identifier: LicenseRef-Proprietary
//! The model door (a Gateway): the one part that asks a model provider
//! anything (`specs/13-model-door.md`, `design/data.md`). A caller says what
//! the job is; the door holds everything that is the same for every call:
//! which provider, its address and key, the time limit, the wait a provider
//! asks for, and the most a small job may cost.
//!
//! Two kinds of call come through it. A [`Job`] is one small question with
//! one answer in a shape, and the door chooses its model. A run's turn
//! ([`ModelDoor::turn`]) carries the conversation and the tools of a
//! character, whose model the person chose.

use crate::keys::Keys;
use crate::registry::wire_profile;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};
use thread_flow_inference::{
    Adapters, Call, Failed, MaxPrice, Message, Model, Preferences, Providers, Reasoning, Role,
    Sampling, Shape, Stop, Turn, Wire,
};
use thread_flow_protocol::KeyState;
use thread_flow_service::resources::{ProviderProfile, ProviderTest, Registry};
use tokio::sync::Semaphore;
use tokio::time::Instant;

/// The provider a small job goes to, as its profile is named.
pub const JOB_PROVIDER: &str = "openrouter";

/// The model a small job goes to: the cheapest that does the small jobs.
pub const JOB_MODEL: &str = "deepseek/deepseek-v4-flash";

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

/// One small job: the same instructions every time, one input, and the shape
/// of the answer.
#[derive(Clone, Debug)]
pub struct Job {
    call: Call,
    shape: Arc<jsonschema::Validator>,
}

impl Job {
    /// The job that sends `instructions` first and `input` last, so a
    /// provider can reuse the repeated start, and asks for JSON that fits
    /// `schema`. It sends at most `most_in` tokens, counted as a token for
    /// every four bytes, and is answered with at most `most_out`.
    ///
    /// # Errors
    ///
    /// [`Refusal::TooLarge`] when the request is over `most_in`, and
    /// [`Refusal::Refused`] for a cap over the door's own or a schema that
    /// is not one.
    pub fn new(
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
                    profile: String::from(JOB_PROVIDER),
                    model: String::from(JOB_MODEL),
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
/// next call without a restart (`PROV-live`).
#[must_use]
pub fn registered(registry: Arc<Mutex<Registry>>, wire: Arc<dyn Wire>, keys: Keys) -> Reach {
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
        let key = keys
            .of(&profile)
            .map_err(|err| Refusal::NoKey(format!("the key for {provider}: {err}")))?;
        if key.is_none() && !profile.key_env.is_empty() {
            return Err(Refusal::NoKey(keys.missing(&profile)));
        }
        let profile = wire_profile(&profile, keys.env().as_ref());
        let keys = key
            .map(|key| (profile.name.clone(), key.reveal().to_owned()))
            .into_iter()
            .collect::<BTreeMap<String, String>>();
        Ok(Arc::new(Adapters::new(
            Arc::clone(&wire),
            vec![profile],
            keys,
        )))
    })
}

/// The door. A clone is the same door.
#[derive(Clone)]
pub struct ModelDoor {
    reach: Reach,
    now: Arc<dyn Fn() -> SystemTime + Send + Sync>,
    jobs: Arc<Semaphore>,
}

impl ModelDoor {
    /// The door to the hosts `reach` finds, telling the time by `now`.
    #[must_use]
    pub fn new(reach: Reach, now: Arc<dyn Fn() -> SystemTime + Send + Sync>) -> ModelDoor {
        ModelDoor {
            reach,
            now,
            jobs: Arc::new(Semaphore::new(JOBS_AT_ONCE)),
        }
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
        let turn = self.ask(&job.call, end, &Stop::new()).await?;
        job.answer(turn)
    }

    /// Makes one turn of a character's run: `call` names the model the
    /// character has. Once `stop` is thrown nothing more is asked.
    ///
    /// # Errors
    ///
    /// The [`Refusal`] that says why there is no turn.
    pub async fn turn(&self, call: Call, stop: &Stop) -> Result<Turn, Refusal> {
        self.ask(&call, Instant::now() + TURN_TIME, stop).await
    }

    /// Asks the provider, and again after the wait it asks for, until it
    /// answers, refuses, has been tried [`TRIES`] times, or would go past
    /// `end`.
    async fn ask(&self, call: &Call, end: Instant, stop: &Stop) -> Result<Turn, Refusal> {
        // The keychain may ask the person whether the key may be read, so
        // the wait is bounded and holds up no other work.
        let (reach, provider) = (Arc::clone(&self.reach), call.model.profile.clone());
        let reached = tokio::task::spawn_blocking(move || reach(&provider));
        let host = match tokio::time::timeout_at(end, reached).await {
            Ok(Ok(reached)) => reached?,
            Ok(Err(err)) => return Err(Refusal::Refused(format!("the provider: {err}"))),
            Err(_) => return Err(Refusal::NoKey(String::from("the keychain did not answer"))),
        };
        let mut backoff = FIRST_WAIT;
        for tries_left in (0..TRIES).rev() {
            let asked = host.call(call.clone(), stop.clone());
            let Ok(answered) = tokio::time::timeout_at(end, asked).await else {
                return Err(self.busy("the provider did not answer in time", COME_BACK));
            };
            let (why, after) = match answered {
                Ok(turn) => return Ok(turn),
                Err(Failed::Retryable { why, after }) => (why, after),
                Err(Failed::ContextTooLarge(why)) => return Err(Refusal::TooLarge(why)),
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

/// Tests a provider by asking for its model list, with no completion.
///
/// # Errors
///
/// Words for a request that could not be made.
pub fn test(
    profile: &ProviderProfile,
    client: &reqwest::Client,
    runtime: &tokio::runtime::Handle,
    keys: &Keys,
) -> Result<ProviderTest, String> {
    let key = keys.of(profile).map_err(|err| err.to_string())?;
    let profile = wire_profile(profile, keys.env().as_ref());
    let url = format!("{}/models", profile.base_url.trim_end_matches('/'));
    let answer = runtime.block_on(async {
        let mut request = client
            .get(&url)
            .timeout(Duration::from_secs(10))
            .header("user-agent", "thread-flow");
        if let Some(key) = key {
            request = request.bearer_auth(key.reveal());
        }
        request.send().await
    });
    let at = humantime::format_rfc3339_seconds(SystemTime::now()).to_string();
    match answer {
        Ok(answer) if answer.status().is_success() => Ok(ProviderTest {
            ok: true,
            text: format!("answered with {}", answer.status().as_u16()),
            at,
        }),
        Ok(answer) => Ok(ProviderTest {
            ok: false,
            text: format!("answered with {}", answer.status().as_u16()),
            at,
        }),
        Err(err) => Ok(ProviderTest {
            ok: false,
            text: format!("could not reach {url}: {err}"),
            at,
        }),
    }
}

/// What the core asks of a provider through its probe port. It is here since
/// the door alone reads a key.
pub struct Probe {
    client: reqwest::Client,
    runtime: tokio::runtime::Handle,
    keys: Keys,
}

impl Probe {
    /// A probe over `client`, `runtime`, and `keys`.
    #[must_use]
    pub fn new(client: reqwest::Client, runtime: tokio::runtime::Handle, keys: Keys) -> Probe {
        Probe {
            client,
            runtime,
            keys,
        }
    }
}

impl thread_flow_service::probe::ProviderProbe for Probe {
    fn test(&self, profile: &ProviderProfile) -> Result<ProviderTest, String> {
        test(profile, &self.client, &self.runtime, &self.keys)
    }

    fn key(&self, profile: &ProviderProfile) -> KeyState {
        self.keys.state(profile)
    }
}
