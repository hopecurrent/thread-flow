// SPDX-License-Identifier: LicenseRef-Proprietary
//! The transport the inference adapters send through, over the one HTTP
//! client the program already logs. Every model call the program makes goes
//! through it, so `--network` sees it, and the unlinking route later wraps it
//! once.

use crate::inner::network::Sent;
use reqwest::Client;
use std::collections::BTreeMap;
use std::sync::Arc;
use thread_flow_inference::{Adapters, Profile, Reply, Request as Asked, Wire};

/// Hears each request as it ends, with the run it served.
pub type Hear = Arc<dyn Fn(&str, Sent) + Send + Sync>;

/// The program's own client, as a transport the inference crate takes. It
/// tells `hear` of every request it sends, which is the `--network` log
#[derive(Clone)]
pub struct Over {
    client: Client,
    hear: Option<Hear>,
}

impl Over {
    /// The transport over `client`.
    #[must_use]
    pub fn new(client: Client) -> Over {
        Over { client, hear: None }
    }

    /// The transport, telling `hear` of each request and how it ended, with
    /// the run the request served.
    #[must_use]
    pub fn heard_by(client: Client, hear: Hear) -> Over {
        Over {
            client,
            hear: Some(hear),
        }
    }
}

/// The run a transport serves; the loop sets it before each call, and the
/// transport reads it, so one transport can serve many runs.
static RUN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Says which run the next request serves.
pub fn serving(run: &str) {
    *RUN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(run.to_owned());
}

impl Wire for Over {
    fn post(&self, asked: Asked) -> futures::future::BoxFuture<'_, Result<Reply, String>> {
        let hear = self.hear.clone();
        let started = std::time::Instant::now();
        let run = RUN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
            .unwrap_or_default();
        let client = self.client.clone();
        Box::pin(async move {
            let mut request = client.post(&asked.url);
            for (name, value) in &asked.headers {
                request = request.header(name.as_str(), value.as_str());
            }
            let answer = match request.body(asked.body).send().await {
                Ok(answer) => answer,
                Err(err) => {
                    if let Some(hear) = hear.as_ref() {
                        hear(&run, sent(&asked.url, None, started));
                    }
                    return Err(format!("the request to {}: {err}", asked.url));
                }
            };
            let status = answer.status().as_u16();
            let headers = answer
                .headers()
                .iter()
                .map(|(name, value)| {
                    (
                        name.as_str().to_lowercase(),
                        value.to_str().unwrap_or_default().to_owned(),
                    )
                })
                .collect();
            let body = match answer.text().await {
                Ok(body) => body,
                Err(err) => {
                    if let Some(hear) = hear.as_ref() {
                        hear(&run, sent(&asked.url, Some(status), started));
                    }
                    return Err(format!("the answer from {}: {err}", asked.url));
                }
            };
            if let Some(hear) = hear {
                hear(&run, sent(&asked.url, Some(status), started));
            }
            Ok(Reply {
                status,
                headers,
                body,
            })
        })
    }
}

/// What the log says of one request to `url` that ended in `status`, `at` its
/// start.
fn sent(url: &str, status: Option<u16>, at: std::time::Instant) -> Sent {
    let uri: reqwest::Url = url
        .parse()
        .unwrap_or_else(|_| reqwest::Url::parse("http://nowhere/").expect("a url"));
    crate::inner::network::sent("POST", &uri, status, None, at)
}

/// The keys the settings hold for `profiles`: for each profile, the first of
/// its environment variables that is set.
#[must_use]
pub fn keys(
    profiles: &[Profile],
    env: &dyn Fn(&str) -> Option<String>,
) -> BTreeMap<String, String> {
    profiles
        .iter()
        .filter_map(|profile| {
            let key = profile
                .key_env
                .iter()
                .find_map(|name| env(name).filter(|key| !key.is_empty()))?;
            Some((profile.name.clone(), key))
        })
        .collect()
}

/// The adapters the program makes: the hosts thread-flow ships, their keys
/// from the environment, and the transport over `client`.
///
/// # Errors
///
/// Words for a shipped profile that does not read, which a test catches.
pub fn adapters(client: Client) -> Result<Adapters, String> {
    build(Arc::new(Over::new(client)))
}

/// The adapters over `transport`: the hosts thread-flow ships and their keys
/// from the environment.
///
/// # Errors
///
/// Words for a shipped profile that does not read, which a test catches.
pub fn build(transport: Arc<dyn Wire>) -> Result<Adapters, String> {
    let profiles = thread_flow_inference::profiles::resolved(
        thread_flow_inference::profiles::all().map_err(|why| format!("a profile: {why:?}"))?,
        &|name| std::env::var(name).ok(),
    );
    let keys = thread_flow_inference::profiles::keys(&profiles, &|name| std::env::var(name).ok());
    Ok(Adapters::new(transport, profiles, keys))
}
