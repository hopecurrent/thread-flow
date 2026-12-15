// SPDX-License-Identifier: LicenseRef-Proprietary
//! The command's transport over HTTP, and the command run over it. The
//! server's transport belongs to the hub and its network log; this one is
//! the least a command run once for each answer needs: one client, made
//! only when a call is made, with one longest wait.

use crate::command;
use crate::settings::Settings;
use std::sync::Arc;
use std::time::Duration;
use thread_flow_inference::{Reply, Request, Wire};

/// A transport that posts each request with its own client.
#[derive(Clone, Copy, Debug)]
pub struct Http {
    /// The longest one request may take.
    pub wait: Duration,
}

impl Wire for Http {
    fn post(
        &self,
        request: Request,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<Reply, String>> + Send + '_>> {
        let wait = self.wait;
        Box::pin(async move {
            let client = reqwest::Client::builder()
                .timeout(wait)
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|err| format!("the client: {err}"))?;
            let mut asked = client.post(&request.url);
            for (name, value) in &request.headers {
                asked = asked.header(name.as_str(), value.as_str());
            }
            let answer = asked
                .body(request.body)
                .send()
                .await
                .map_err(|err| format!("the request to the model's host: {err}"))?;
            let status = answer.status().as_u16();
            let body = answer
                .text()
                .await
                .map_err(|err| format!("the answer of the model's host: {err}"))?;
            Ok(Reply {
                status,
                headers: Vec::new(),
                body,
            })
        })
    }
}

/// Runs the command once over HTTP: the record's text in, the record's text
/// out.
///
/// # Errors
///
/// Why the command cannot work, in one line for its standard error.
pub fn answered(
    input: &str,
    args: &[String],
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<String, String> {
    let settings = Settings::kept()?;
    let wire = Arc::new(Http {
        wait: Duration::from_secs(settings.seconds),
    });
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| format!("the runtime: {err}"))?
        .block_on(command::run(&settings, input, args, env, wire))
}
