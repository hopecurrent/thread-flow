// SPDX-License-Identifier: LicenseRef-Proprietary
//! The wire: how a request leaves and an answer comes back, through a
//! transport the caller hands in. The crate opens no
//! socket of its own (`INF-nosocket`).

use crate::call::{Call, Usage};
use futures::future::BoxFuture;
use serde_json::{Value, json};

pub mod chat;
pub mod decisions;
pub mod recorded;

/// One request as it goes out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// Where it goes.
    pub url: String,
    /// The headers it carries.
    pub headers: Vec<(String, String)>,
    /// The body, as JSON.
    pub body: String,
}

/// What came back, before anyone reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// The status the host answered with.
    pub status: u16,
    /// The headers it carried, each name in lowercase.
    pub headers: Vec<(String, String)>,
    /// The body, as text.
    pub body: String,
}

/// The serving preferences the call asks for, in the one shape every wire that
/// takes them writes: the providers that may answer, the
/// order to try first, whether only a provider that keeps nothing may answer,
/// the most a provider may cost, with the cheapest first, and whether a
/// provider must take every part of the request. None when the call asks for nothing, so the body carries no field.
pub(crate) fn serving(call: &Call) -> Option<Value> {
    let mut serving = serde_json::Map::new();
    if !call.preferences.only.is_empty() {
        serving.insert(String::from("only"), json!(call.preferences.only));
    }
    if !call.preferences.first.is_empty() {
        serving.insert(String::from("order"), json!(call.preferences.first));
    }
    if call.preferences.zdr {
        serving.insert(String::from("zdr"), json!(true));
    }
    if let Some(most) = call.preferences.max_price {
        serving.insert(String::from("sort"), json!("price"));
        serving.insert(
            String::from("max_price"),
            json!({"prompt": most.input, "completion": most.output}),
        );
    }
    if call.preferences.require_parameters {
        serving.insert(String::from("require_parameters"), json!(true));
    }
    (!serving.is_empty()).then_some(Value::Object(serving))
}

/// What a reply says it used, read the same way by every wire: the tokens a
/// host names in its own way, the reasoning in `details`, and the company and
/// tier the body names.
pub(crate) fn usage(
    body: &Value,
    usage: &Value,
    input: u64,
    cached_input: u64,
    output: u64,
    details: &str,
) -> Usage {
    Usage {
        input,
        cached_input,
        output,
        reasoning: usage
            .get(details)
            .and_then(|details| details.get("reasoning_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(0),
        cost: usage.get("cost").and_then(Value::as_f64),
        provider: body
            .get("provider")
            .and_then(Value::as_str)
            .map(str::to_owned),
        tier: body
            .get("service_tier")
            .and_then(Value::as_str)
            .map(str::to_owned),
    }
}

impl Reply {
    /// One header's value, when the host sent it.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// What carries a request to a host. The program hands in one over its own
/// logged client; a test hands in a recording.
pub trait Wire: Send + Sync {
    /// Sends `request`, and answers with what the host said.
    fn post(&self, request: Request) -> BoxFuture<'_, Result<Reply, String>>;
}

use crate::failed::Failed;
use crate::port::{Providers, Stop};
use crate::profile::{Api, Profile};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The adapter every app uses: one transport, the profiles it may reach, and
/// a key for each. A call goes by the profile's wire, so a second wire costs
/// a function and not an interface.
#[derive(Clone)]
pub struct Adapters {
    wire: Arc<dyn Wire>,
    profiles: Vec<Profile>,
    keys: BTreeMap<String, String>,
}

impl std::fmt::Debug for Adapters {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Adapters")
            .field("profiles", &self.profiles.len())
            .field("keys", &self.keys.len())
            .finish_non_exhaustive()
    }
}

impl Adapters {
    /// An adapter over `wire`, reaching `profiles`, with a key for each
    /// profile's name. A key never travels in a call or a log.
    #[must_use]
    pub fn new(
        wire: Arc<dyn Wire>,
        profiles: Vec<Profile>,
        keys: BTreeMap<String, String>,
    ) -> Self {
        Adapters {
            wire,
            profiles,
            keys,
        }
    }

    /// The profile a call names, when this adapter holds one.
    #[must_use]
    pub fn profile(&self, name: &str) -> Option<&Profile> {
        self.profiles.iter().find(|one| one.name == name)
    }
}

impl Providers for Adapters {
    fn call(
        &self,
        call: crate::call::Call,
        stop: Stop,
    ) -> BoxFuture<'_, Result<crate::call::Turn, Failed>> {
        Box::pin(async move {
            if stop.is_stopped() {
                return Err(Failed::passing("the call was stopped"));
            }
            let profile = self
                .profile(&call.model.profile)
                .ok_or_else(|| {
                    Failed::Fatal(format!(
                        "the profile {} is not one this adapter holds",
                        call.model.profile
                    ))
                })?
                .clone();
            let key = self.keys.get(&profile.name).map(String::as_str);
            let request = match profile.api {
                Api::ChatCompletions => chat::request(&profile, &call, key)?,
                Api::Decisions => decisions::request(&profile, &call, key)?,
            };
            let reply = self.wire.post(request).await.map_err(Failed::passing)?;
            if stop.is_stopped() {
                return Err(Failed::passing("the call was stopped"));
            }
            match profile.api {
                Api::ChatCompletions => chat::read(reply, &call.shape),
                Api::Decisions => decisions::read(reply),
            }
        })
    }
}
