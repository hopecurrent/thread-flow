// SPDX-License-Identifier: LicenseRef-Proprietary
//! The one adapter of the weave port, over HTTP (`specs/11-weaves.md`,
//! `WEAVE-adapter`, `WEAVE-timeout`, `WEAVE-error`; `design/seams/weaves.md`).
//! It is the only module that talks to a running weave.
//!
//! Each call is one request to the weave's address and to nowhere else, with
//! the token read from the environment at that call. The adapter writes
//! nothing to the log: no token, no header, no body. An error's text is the
//! adapter's own words and the running weave's, never a header.
//!
//! The composition root makes it (`WEAVE-adapter`); nothing here does.

use std::time::{Duration, SystemTime};

use reqwest::{Client, Method, Response, Url};
use serde::Deserialize;
use serde_json::Value;
use thread_flow_ports::weave::{
    Fields, Health, LONGEST_WAIT, Post, Reason, Record, Running, Weave, WeaveError, answer_fits,
    fields_fit, id_fits, records_fit, state_fits, written_fits,
};
use tokio::runtime::Handle;

use crate::registry::Env;

/// The request header that carries a post's idempotency key, as a string in
/// double quotes (`WEAVE-adapter`, `WEAVE-key`).
pub const IDEMPOTENCY_KEY: &str = "Idempotency-Key";

/// An HTTP client fit for the adapter: one that follows no redirect, so a
/// request goes only to the weave's address (`WEAVE-adapter`).
///
/// # Errors
///
/// Words for a client that could not be made.
pub fn client() -> Result<Client, String> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|err| format!("the HTTP client for weaves: {err}"))
}

/// A port free on loopback at this moment, for an approved weave the call
/// gave no port: the system picks it for a listener the program lets go at
/// once (`WEAVE-propose-apply`). The core asks it through
/// `Core::set_free_port`, since the service holds no socket.
///
/// # Errors
///
/// Words for a port the system did not give.
pub fn free_port() -> Result<u16, String> {
    std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .and_then(|listener| listener.local_addr())
        .map(|address| address.port())
        .map_err(|err| format!("the system gave no free port: {err}"))
}

/// The weave port over HTTP. One adapter reaches every running weave: each
/// call names its weave.
///
/// A call blocks its thread on `runtime` until the answer or the longest
/// wait, so it is made from a thread that is not one of the runtime's own.
#[derive(Clone)]
pub struct HttpWeave {
    client: Client,
    runtime: Handle,
    env: Env,
    wait: Duration,
}

impl HttpWeave {
    /// The adapter over `client`, which must follow no redirect ([`client`]
    /// makes one), waiting on `runtime`, with each token read through `env`.
    /// A redirect is refused all the same, and never followed knowingly.
    #[must_use]
    pub fn new(client: Client, runtime: Handle, env: Env) -> HttpWeave {
        HttpWeave {
            client,
            runtime,
            env,
            wait: LONGEST_WAIT,
        }
    }

    /// The adapter with a longest wait of `wait`, or of [`LONGEST_WAIT`]
    /// when `wait` is longer: a wait is only ever shortened (`WEAVE-timeout`).
    #[must_use]
    pub fn waiting_at_most(self, wait: Duration) -> HttpWeave {
        HttpWeave {
            wait: wait.min(LONGEST_WAIT),
            ..self
        }
    }

    /// The longest wait of each call.
    #[must_use]
    pub fn longest_wait(&self) -> Duration {
        self.wait
    }

    /// Sends `ask` to the weave at `at`, and answers the status and the
    /// body, read up to the largest answer.
    fn send(&self, at: &Running, ask: Ask<'_>) -> Result<(u16, Vec<u8>), WeaveError> {
        let url = ask.url(&at.address)?;
        let mut request = self.client.request(ask.method.clone(), url.clone());
        if let (true, Some(variable)) = (ask.token, &at.token_variable) {
            let token = (self.env)(variable)
                .filter(|token| !token.is_empty())
                .ok_or_else(|| {
                    WeaveError::new(
                        Reason::NoToken,
                        &format!("the variable {variable} is not set, or is empty"),
                    )
                })?;
            request = request.bearer_auth(token);
        }
        if let Some(key) = ask.key {
            request = request.header(IDEMPOTENCY_KEY, quoted(key));
        }
        if let Some(body) = ask.body {
            request = request
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(body);
        }
        let wait = self.wait;
        self.runtime.block_on(async move {
            let deadline = tokio::time::Instant::now() + wait;
            reached(&url, deadline, wait).await?;
            let answered = tokio::time::timeout_at(deadline, async move {
                let answer = request.send().await.map_err(not_sent)?;
                if answer.url() != &url {
                    return Err(WeaveError::new(
                        Reason::Refused,
                        "the running weave sent the request on to another address",
                    ));
                }
                let status = answer.status().as_u16();
                Ok((status, body_of(answer).await?))
            })
            .await;
            answered.unwrap_or_else(|_| {
                Err(WeaveError::new(
                    Reason::TimedOut,
                    &format!("no answer within {}", humantime::format_duration(wait)),
                ))
            })
        })
    }
}

/// One request the adapter makes.
struct Ask<'a> {
    method: Method,
    /// The path's segments after the address.
    path: &'a [&'a str],
    /// The state the query names.
    state: Option<&'a str>,
    /// Whether the request carries the token, when the weave names one.
    token: bool,
    /// The idempotency key.
    key: Option<&'a str>,
    /// The JSON body.
    body: Option<Vec<u8>>,
}

impl<'a> Ask<'a> {
    /// A `GET` of `path`, with the token.
    fn get(path: &'a [&'a str]) -> Ask<'a> {
        Ask {
            method: Method::GET,
            path,
            state: None,
            token: true,
            key: None,
            body: None,
        }
    }

    /// The URL of the request at `address`: the address, then the path with
    /// each segment escaped, then the state as the query.
    fn url(&self, address: &str) -> Result<Url, WeaveError> {
        let unreadable = || {
            WeaveError::new(
                Reason::Unreachable,
                "the weave's address is not an http or https URL",
            )
        };
        let mut url = Url::parse(address).map_err(|_| unreadable())?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(unreadable());
        }
        url.path_segments_mut()
            .map_err(|()| unreadable())?
            .pop_if_empty()
            .extend(self.path);
        url.set_query(None);
        if let Some(state) = self.state {
            url.query_pairs_mut().append_pair("state", state);
        }
        Ok(url)
    }
}

/// `key` as the header carries it: in double quotes, with `"` and `\`
/// escaped (RFC 9651, a String).
fn quoted(key: &str) -> String {
    format!("\"{}\"", key.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Whether a connection to the address of `url` is made by `deadline`,
/// before the request is sent: `Unreachable` when none is, refused or not
/// made in time, so the reason is the same on every system
/// (`WEAVE-error`). A system may try a refused connection again before it
/// says so: Windows does, for about two seconds, on the loopback address
/// too, so a call with a shorter wait would otherwise run out of time
/// without having had a connection, and fail as `TimedOut`. Once there is a
/// connection, a call that runs out of time is `TimedOut`. The connection
/// made here carries nothing, and is closed at once.
async fn reached(
    url: &Url,
    deadline: tokio::time::Instant,
    wait: Duration,
) -> Result<(), WeaveError> {
    // An IPv6 address is in brackets in a URL, and without them in a
    // socket's address.
    let host = url
        .host_str()
        .map(|host| host.trim_start_matches('[').trim_end_matches(']'))
        .ok_or_else(|| WeaveError::new(Reason::Unreachable, "the weave's address names no host"))?;
    let port = url.port_or_known_default().unwrap_or(80);
    match tokio::time::timeout_at(deadline, tokio::net::TcpStream::connect((host, port))).await {
        Ok(Ok(_connected)) => Ok(()),
        Ok(Err(err)) => Err(WeaveError::new(
            Reason::Unreachable,
            &format!("no connection to the weave's address: {err}"),
        )),
        Err(_) => Err(WeaveError::new(
            Reason::Unreachable,
            &format!(
                "no connection to the weave's address within {}",
                humantime::format_duration(wait)
            ),
        )),
    }
}

/// Why a request that got no answer's head failed: in time, or with no
/// connection. The words name no address and no header.
fn not_sent(err: reqwest::Error) -> WeaveError {
    let err = err.without_url();
    if err.is_timeout() {
        return WeaveError::new(Reason::TimedOut, &format!("no answer in time: {err}"));
    }
    WeaveError::new(
        Reason::Unreachable,
        &format!("no connection to the weave's address: {err}"),
    )
}

/// The answer's body, read no further than the largest answer.
async fn body_of(mut answer: Response) -> Result<Vec<u8>, WeaveError> {
    let said = answer
        .content_length()
        .map_or(0, |length| usize::try_from(length).unwrap_or(usize::MAX));
    answer_fits(said)?;
    let mut body = Vec::new();
    loop {
        let chunk = answer.chunk().await.map_err(|err| {
            WeaveError::new(
                Reason::Unreadable,
                &format!("the answer's body ended early: {}", err.without_url()),
            )
        })?;
        let Some(chunk) = chunk else {
            return Ok(body);
        };
        answer_fits(body.len().saturating_add(chunk.len()))?;
        body.extend_from_slice(&chunk);
    }
}

/// What a call asked about, which says what a refusal means.
#[derive(Clone, Copy, PartialEq, Eq)]
enum About {
    /// Nothing a status has a special meaning for.
    Nothing,
    /// One record, by its id: 404 is `NotHeld`.
    Record,
    /// One record, patched: 404 is `NotHeld` and 409 is `Busy`.
    Patch,
    /// A state, by its name: 422 is `NoSuchState`.
    State,
}

/// The body of an answer with a 2xx status, or the one error an answer with
/// any other status is.
fn accepted(about: About, (status, body): (u16, Vec<u8>)) -> Result<Vec<u8>, WeaveError> {
    let reason = match (status, about) {
        (200..=299, _) => return Ok(body),
        (401, _) => Reason::Unauthorized,
        (404, About::Record | About::Patch) => Reason::NotHeld,
        (409, About::Patch) => Reason::Busy,
        (422, About::State) => Reason::NoSuchState,
        (413, _) => Reason::TooLarge,
        _ => Reason::Refused,
    };
    Err(WeaveError::new(
        reason,
        &format!("the running weave answered {status}: {}", said(&body)),
    ))
}

/// What a refusal's body says: its `error` when it is JSON with one, and
/// the body as text otherwise. [`WeaveError::new`] bounds it.
fn said(body: &[u8]) -> String {
    let read: Option<Value> = serde_json::from_slice(body).ok();
    read.as_ref()
        .and_then(|read| read.get("error"))
        .and_then(Value::as_str)
        .map_or_else(|| String::from_utf8_lossy(body).into_owned(), str::to_owned)
}

/// `body` read as the JSON `what` is answered as.
fn read<'a, T: Deserialize<'a>>(what: &str, body: &'a [u8]) -> Result<T, WeaveError> {
    serde_json::from_slice(body)
        .map_err(|err| WeaveError::new(Reason::Unreadable, &format!("{what} does not read: {err}")))
}

/// The health answer as a running weave writes it.
#[derive(Deserialize)]
struct SaidHealth {
    #[serde(rename = "releaseId")]
    release_id: String,
    version: Value,
    weave: SaidWeave,
}

/// What a health answer says of the weave.
#[derive(Deserialize)]
struct SaidWeave {
    name: String,
    sha256: String,
}

/// The answer to a post.
#[derive(Deserialize)]
struct SaidId {
    id: String,
}

/// One record as a running weave writes it. A get answers its log too,
/// which the port does not carry.
#[derive(Deserialize)]
struct SaidRecord {
    id: String,
    state: String,
    since: String,
    record: Fields,
}

impl SaidRecord {
    /// The record as the port carries it.
    fn record(self) -> Result<Record, WeaveError> {
        let since: SystemTime = humantime::parse_rfc3339(&self.since).map_err(|err| {
            WeaveError::new(
                Reason::Unreadable,
                &format!("the time a record entered its state does not read: {err}"),
            )
        })?;
        Ok(Record {
            id: self.id,
            state: self.state,
            since,
            fields: self.record,
        })
    }
}

/// One record read from `body`, within its sizes.
fn one_record(body: &[u8]) -> Result<Record, WeaveError> {
    let record = read::<SaidRecord>("the record", body)?.record()?;
    record.fits()?;
    Ok(record)
}

/// `fields` as the JSON body of a request.
fn json(fields: &Fields) -> Vec<u8> {
    Value::Object(fields.clone()).to_string().into_bytes()
}

/// Fails an id no path can name: a segment of dots alone is read as a step
/// in the path, not as a name, so no record is reached under it.
fn nameable(id: &str) -> Result<(), WeaveError> {
    if matches!(id, "." | "..") {
        return Err(WeaveError::new(
            Reason::NotHeld,
            &format!("no record can be asked for under {id:?}"),
        ));
    }
    Ok(())
}

impl Weave for HttpWeave {
    fn health(&self, at: &Running) -> Result<Health, WeaveError> {
        let ask = Ask {
            token: false,
            ..Ask::get(&["health"])
        };
        let body = accepted(About::Nothing, self.send(at, ask)?)?;
        let said: SaidHealth = read("the health answer", &body)?;
        let health = Health {
            build: said.release_id,
            weavecode: said
                .version
                .as_str()
                .map_or_else(|| said.version.to_string(), str::to_owned),
            name: said.weave.name,
            sha256: said.weave.sha256,
        };
        health.fits()?;
        Ok(health)
    }

    fn weave(&self, at: &Running) -> Result<Vec<u8>, WeaveError> {
        let written = accepted(About::Nothing, self.send(at, Ask::get(&["weave"]))?)?;
        written_fits(&written)?;
        Ok(written)
    }

    fn post(&self, at: &Running, post: &Post) -> Result<String, WeaveError> {
        post.fits()?;
        let ask = Ask {
            method: Method::POST,
            state: post.state.as_deref(),
            key: Some(&post.key),
            body: Some(json(&post.record)),
            ..Ask::get(&["records"])
        };
        let about = post.state.as_ref().map_or(About::Nothing, |_| About::State);
        let body = accepted(about, self.send(at, ask)?)?;
        let said: SaidId = read("the answer to a post", &body)?;
        id_fits(&said.id)?;
        Ok(said.id)
    }

    fn record(&self, at: &Running, id: &str) -> Result<Record, WeaveError> {
        id_fits(id)?;
        nameable(id)?;
        let answer = self.send(at, Ask::get(&["records", id]))?;
        one_record(&accepted(About::Record, answer)?)
    }

    fn patch(&self, at: &Running, id: &str, patch: &Fields) -> Result<Record, WeaveError> {
        id_fits(id)?;
        fields_fit(patch)?;
        nameable(id)?;
        let path = ["records", id];
        let ask = Ask {
            method: Method::PATCH,
            body: Some(json(patch)),
            ..Ask::get(&path)
        };
        one_record(&accepted(About::Patch, self.send(at, ask)?)?)
    }

    fn records(&self, at: &Running, state: &str) -> Result<Vec<Record>, WeaveError> {
        state_fits(state)?;
        let ask = Ask {
            state: Some(state),
            ..Ask::get(&["records"])
        };
        let body = accepted(About::State, self.send(at, ask)?)?;
        let said: Vec<SaidRecord> = read("the records of one state", &body)?;
        let records = said
            .into_iter()
            .map(SaidRecord::record)
            .collect::<Result<Vec<Record>, WeaveError>>()?;
        records_fit(&records)?;
        Ok(records)
    }
}
