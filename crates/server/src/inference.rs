// SPDX-License-Identifier: LicenseRef-Proprietary
//! The transport the inference adapters send through, over the one HTTP
//! client the program already logs. Every model call the program makes goes
//! through it, so `--network` sees it, and the unlinking route later wraps it
//! once.

use crate::inner::network::Sent;
use reqwest::Client;
use std::sync::Arc;
use thread_flow_inference::{Lines, Reply, Request as Asked, Wire};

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
        Box::pin(self.send(asked, None))
    }

    fn post_lines<'a>(
        &'a self,
        asked: Asked,
        line: Lines<'a>,
    ) -> futures::future::BoxFuture<'a, Result<Reply, String>> {
        Box::pin(self.send(asked, Some(line)))
    }
}

impl Over {
    /// Sends `asked` over the client, and reads the body as it arrives,
    /// telling `line` each line of it. The log hears of the request once it
    /// ends, as for a body read whole.
    async fn send(&self, asked: Asked, line: Option<Lines<'_>>) -> Result<Reply, String> {
        let hear = self.hear.clone();
        let started = std::time::Instant::now();
        let run = RUN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
            .unwrap_or_default();
        let mut request = self.client.post(&asked.url);
        for (name, value) in &asked.headers {
            request = request.header(name.as_str(), value.as_str());
        }
        let told = |status| {
            if let Some(hear) = hear.as_ref() {
                hear(&run, sent(&asked.url, status, started));
            }
        };
        let mut answer = match request.body(asked.body.clone()).send().await {
            Ok(answer) => answer,
            Err(err) => {
                told(None);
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
        let mut bytes = Vec::new();
        let mut told_up_to = 0;
        loop {
            match answer.chunk().await {
                Ok(Some(chunk)) => {
                    bytes.extend_from_slice(&chunk);
                    if let Some(line) = line {
                        told_up_to = tell_lines(&bytes, told_up_to, line);
                    }
                }
                Ok(None) => break,
                Err(err) => {
                    told(Some(status));
                    return Err(format!("the answer from {}: {err}", asked.url));
                }
            }
        }
        if let Some(line) = line
            && told_up_to < bytes.len()
        {
            line(String::from_utf8_lossy(&bytes[told_up_to..]).trim_end_matches('\r'));
        }
        told(Some(status));
        Ok(Reply {
            status,
            headers,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        })
    }
}

/// Tells `line` each whole line of `bytes` past `from`, and gives where the
/// next line starts.
fn tell_lines(bytes: &[u8], from: usize, line: Lines<'_>) -> usize {
    let mut at = from;
    while let Some(end) = bytes[at..].iter().position(|byte| *byte == b'\n') {
        line(String::from_utf8_lossy(&bytes[at..at + end]).trim_end_matches('\r'));
        at += end + 1;
    }
    at
}

/// What the log says of one request to `url` that ended in `status`, `at` its
/// start.
fn sent(url: &str, status: Option<u16>, at: std::time::Instant) -> Sent {
    let uri = url.parse::<reqwest::Url>().ok();
    crate::inner::network::sent("POST", uri.as_ref(), status, None, at)
}
