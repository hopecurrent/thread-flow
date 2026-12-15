// SPDX-License-Identifier: LicenseRef-Proprietary
//! The model door (a Gateway): the one part that asks a model provider
//! anything (`specs/13-model-door.md`, `design/data.md`). A caller says what
//! the job is; the door holds everything that is the same for every call:
//! which provider, its address and key, the time limit, the wait a provider
//! asks for, the most a small job may cost, the most a day may cost, and
//! the one record of each call.
//!
//! Two kinds of call come through it. A [`Job`] is one small question with
//! one answer in a shape, and the door chooses its model. A run's turn
//! ([`ModelDoor::turn`]) carries the conversation and the tools of a
//! character, whose model the person chose.

use crate::registry::{Env, wire_profile};
use crate::writer::Writer;
use std::fmt;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};
use thread_flow_domain::usage::{
    CallEnd, Caller, MicroUsd, ModelCall, ModelUse, Priced, Usage, today,
};
use thread_flow_inference::{
    Adapters, Call, Failed, MaxPrice, Message, Model, Preferences, Providers, Reasoning, Role,
    Sampling, Shape, Stop, Turn, Wire, profiles,
};
use thread_flow_service::resources::Registry;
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

/// The most that is spent on hosted models in one UTC day, over every caller.
/// A call already on its way when the limit is reached is not cut off.
pub const DAILY_LIMIT: MicroUsd = MicroUsd::new(1_000_000);

/// A day, to the time the next one starts.
const DAY: Duration = Duration::from_secs(86_400);

/// How many times one call is tried when the provider asks to be tried
/// again.
pub const TRIES: u64 = 3;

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
    /// The day's limit is spent; asking again at `until` may answer.
    OverDailyLimit {
        /// The words.
        why: String,
        /// When the next day starts.
        until: SystemTime,
    },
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
    /// thread-flow's own store could not be read or written, so the call
    /// could not be counted.
    Store(String),
}

impl Refusal {
    /// The end its call's record holds.
    fn ended(&self) -> CallEnd {
        match self {
            Refusal::NoKey(_) => CallEnd::NoKey,
            Refusal::Busy { .. } => CallEnd::Busy,
            Refusal::WrongShape(_) => CallEnd::WrongShape,
            Refusal::TooLarge(_) => CallEnd::TooLarge,
            Refusal::OverDailyLimit { .. } | Refusal::Refused(_) | Refusal::Store(_) => {
                CallEnd::Refused
            }
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::NoKey(why)
            | Refusal::OverDailyLimit { why, .. }
            | Refusal::Busy { why, .. }
            | Refusal::WrongShape(why)
            | Refusal::TooLarge(why)
            | Refusal::Refused(why)
            | Refusal::Store(why) => f.write_str(why),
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
    fn answer(&self, turn: &Turn) -> Result<serde_json::Value, Refusal> {
        let Some(answer) = &turn.json else {
            return Err(Refusal::WrongShape(String::from(
                "the model's answer is not JSON",
            )));
        };
        // The error's own words quote the answer, which is the model's and
        // may hold the person's; where it went wrong is enough.
        if let Err(err) = self.shape.validate(answer) {
            return Err(Refusal::WrongShape(format!(
                "the model's answer does not fit the shape at {:?}",
                err.instance_path().to_string()
            )));
        }
        Ok(answer.clone())
    }
}

/// A host ready to be called.
#[derive(Clone)]
pub struct Reached {
    /// The host.
    pub host: Arc<dyn Providers>,
    /// Whether it bills for its answers, so the daily limit holds for it. A
    /// model on the device does not.
    pub billed: bool,
}

/// Finds the host a provider's name stands for, ready to be called, or says
/// why it cannot be.
pub type Reach = Arc<dyn Fn(&str) -> Result<Reached, Refusal> + Send + Sync>;

/// The hosts the registry holds, reached over `wire`. The profile and its
/// key are read for each call, so one changed in Settings is used by the
/// next call without a restart (`PROV-live`).
#[must_use]
pub fn registered(registry: Arc<Mutex<Registry>>, wire: Arc<dyn Wire>, env: Env) -> Reach {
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
        let billed = profile.hosted;
        let profile = wire_profile(&profile, env.as_ref());
        let keys = profiles::keys(std::slice::from_ref(&profile), env.as_ref());
        if keys.is_empty() && !profile.key_env.is_empty() {
            return Err(Refusal::NoKey(format!(
                "no key for {provider}: set {}",
                profile.key_env.join(" or ")
            )));
        }
        Ok(Reached {
            host: Arc::new(Adapters::new(Arc::clone(&wire), vec![profile], keys)),
            billed,
        })
    })
}

/// The door. A clone is the same door.
#[derive(Clone)]
pub struct ModelDoor {
    reach: Reach,
    store: Writer,
    now: Arc<dyn Fn() -> SystemTime + Send + Sync>,
    jobs: Arc<Semaphore>,
}

/// What the tries of one call came to.
struct Asked {
    answer: Result<Turn, Refusal>,
    /// The requests sent.
    tries: u64,
    /// The time inside them.
    inside: Duration,
    /// Whether one was given up on, which the provider may bill for.
    given_up: bool,
}

impl ModelDoor {
    /// The door to the hosts `reach` finds, which keeps each call in `store`
    /// and tells the time by `now`.
    #[must_use]
    pub fn new(
        reach: Reach,
        store: Writer,
        now: Arc<dyn Fn() -> SystemTime + Send + Sync>,
    ) -> ModelDoor {
        ModelDoor {
            reach,
            store,
            now,
            jobs: Arc::new(Semaphore::new(JOBS_AT_ONCE)),
        }
    }

    /// Does one small job for `caller`, and gives its answer in its shape
    /// and what it used.
    ///
    /// # Errors
    ///
    /// The [`Refusal`] that says why there is no answer.
    pub async fn job(
        &self,
        job: Job,
        caller: Caller,
    ) -> Result<(serde_json::Value, ModelUse), Refusal> {
        let door = self.clone();
        outlived(async move {
            let end = Instant::now() + JOB_TIME;
            let place = tokio::time::timeout_at(end, door.jobs.acquire()).await;
            let Ok(Ok(_place)) = place else {
                return Err(door.busy("too many small jobs are asked at once", COME_BACK));
            };
            let stop = Stop::new();
            door.exchange(&job.call, caller, end, &stop, |turn| job.answer(turn))
                .await
        })
        .await
    }

    /// Makes one turn of a run of `caller`: `call` names the model the
    /// character has. Once `stop` is thrown nothing more is asked.
    ///
    /// # Errors
    ///
    /// The [`Refusal`] that says why there is no turn.
    pub async fn turn(&self, call: Call, caller: Caller, stop: &Stop) -> Result<Turn, Refusal> {
        let (door, stop) = (self.clone(), stop.clone());
        outlived(async move {
            let end = Instant::now() + TURN_TIME;
            door.exchange(&call, caller, end, &stop, |turn| Ok(turn.clone()))
                .await
                .map(|(turn, _)| turn)
        })
        .await
    }

    /// One call, from the daily limit to its record.
    async fn exchange<A>(
        &self,
        call: &Call,
        caller: Caller,
        end: Instant,
        stop: &Stop,
        read: impl Fn(&Turn) -> Result<A, Refusal>,
    ) -> Result<(A, ModelUse), Refusal> {
        let reached = (self.reach)(&call.model.profile)?;
        if reached.billed {
            self.within_the_day().await?;
        }
        let asked = self.ask(reached.host.as_ref(), call, end, stop).await;
        let used = used(call, &asked);
        let answer = asked.answer.and_then(|turn| read(&turn));
        let kept = ModelCall {
            at: (self.now)(),
            caller,
            used: used.clone(),
            ended: answer
                .as_ref()
                .err()
                .map_or(CallEnd::Answered, Refusal::ended),
        };
        self.stored(move |store| store.keep_call(&kept)).await?;
        Ok((answer?, used))
    }

    /// Refuses once the day's calls have cost [`DAILY_LIMIT`].
    async fn within_the_day(&self) -> Result<(), Refusal> {
        let start = today((self.now)());
        let calls = self.stored(move |store| store.calls(start)).await?;
        let spent = calls.iter().fold(MicroUsd::ZERO, |sum, call| {
            sum.saturating_add(call.used.usage.cost)
        });
        if spent < DAILY_LIMIT {
            return Ok(());
        }
        Err(Refusal::OverDailyLimit {
            why: format!("the day's limit of {DAILY_LIMIT} for models is spent"),
            until: start + DAY,
        })
    }

    /// Does `work` on the store, away from the threads that serve requests:
    /// the store's answer is waited for, not awaited.
    async fn stored<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Writer) -> io::Result<T> + Send + 'static,
    ) -> Result<T, Refusal> {
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || work(&store))
            .await
            .map_err(io::Error::other)
            .and_then(|done| done)
            .map_err(|err| Refusal::Store(format!("a model call could not be counted: {err}")))
    }

    /// Asks the provider, and again after the wait it asks for, until it
    /// answers, refuses, has been tried [`TRIES`] times, or would go past
    /// `end`.
    async fn ask(&self, host: &dyn Providers, call: &Call, end: Instant, stop: &Stop) -> Asked {
        let mut asked = Asked {
            answer: Err(self.busy("the provider was not asked", COME_BACK)),
            tries: 0,
            inside: Duration::ZERO,
            given_up: false,
        };
        let mut backoff = FIRST_WAIT;
        loop {
            asked.tries += 1;
            let began = Instant::now();
            // The host is never told to stop: an answer thrown away is
            // billed, and its cost would not be known.
            let answer = tokio::time::timeout_at(end, host.call(call.clone(), Stop::new())).await;
            asked.inside += began.elapsed();
            let Ok(answer) = answer else {
                asked.given_up = true;
                asked.answer = Err(self.busy("the provider did not answer in time", COME_BACK));
                return asked;
            };
            let (why, after) = match answer {
                Err(Failed::Retryable { why, after }) => (why, after),
                answer => {
                    asked.answer = answer.map_err(refused);
                    return asked;
                }
            };
            asked.answer = Err(self.busy(&why, after.unwrap_or(COME_BACK)));
            let wait = after.unwrap_or(backoff);
            if asked.tries >= TRIES || Instant::now() + wait >= end || stop.is_stopped() {
                return asked;
            }
            tokio::time::sleep(wait).await;
            if stop.is_stopped() {
                return asked;
            }
            backoff *= 2;
        }
    }

    fn busy(&self, why: &str, wait: Duration) -> Refusal {
        Refusal::Busy {
            why: why.to_owned(),
            until: (self.now)() + wait,
        }
    }
}

/// Does `work` to its end, even when whoever asked goes away: a call that was
/// sent is billed, so its record is kept.
async fn outlived<T: Send + 'static>(
    work: impl Future<Output = Result<T, Refusal>> + Send + 'static,
) -> Result<T, Refusal> {
    tokio::spawn(work)
        .await
        .unwrap_or_else(|err| Err(Refusal::Store(format!("a model call broke: {err}"))))
}

/// The refusal a host's failure is, when asking again would not help.
fn refused(failed: Failed) -> Refusal {
    match failed {
        Failed::ContextTooLarge(why) => Refusal::TooLarge(why),
        // The one such failure past `reach` is a key not accepted.
        Failed::Fatal(why) => Refusal::NoKey(why),
        Failed::Retryable { why, .. } | Failed::Quota(why) | Failed::Refused(why) => {
            Refusal::Refused(why)
        }
    }
}

/// What a call used. A host that answers and states no cost is counted at
/// the most the call let it cost, so the daily limit holds; a run's turn
/// lets it cost anything, and then its cost is not known.
fn used(call: &Call, asked: &Asked) -> ModelUse {
    let mut used = ModelUse {
        model: format!("{}/{}", call.model.profile, call.model.model),
        ..ModelUse::default()
    };
    if let Ok(turn) = &asked.answer {
        let tokens = &turn.usage;
        let billed = tokens.cost.and_then(MicroUsd::from_usd);
        // Dollars for a million tokens are millionths of a dollar for one.
        #[allow(
            clippy::cast_precision_loss,
            reason = "an estimate, and no request has tokens past 2^52"
        )]
        let listed = call.preferences.max_price.and_then(|most| {
            MicroUsd::from_usd(
                (tokens.input as f64 * most.input + tokens.output as f64 * most.output)
                    / 1_000_000.0,
            )
        });
        let priced = match (billed, listed) {
            (Some(billed), _) => Priced::Billed(billed),
            (None, Some(listed)) => Priced::Listed(listed),
            (None, None) => Priced::Unknown,
        };
        used.served_by.clone_from(&tokens.provider);
        used.tier.clone_from(&tokens.tier);
        used.usage = Usage {
            input_tokens: tokens.input,
            output_tokens: tokens.output,
            cached_input_tokens: tokens.cached_input,
            reasoning_tokens: tokens.reasoning,
            ..Usage::one(priced)
        };
    }
    used.usage.requests = asked.tries;
    used.usage.ms = u64::try_from(asked.inside.as_millis()).unwrap_or(u64::MAX);
    used.usage.unpriced += u64::from(asked.given_up);
    used
}
