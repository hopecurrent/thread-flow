// SPDX-License-Identifier: LicenseRef-Proprietary
//! The local model the app starts on when the person names none: Ollama on
//! its default port, else llama.cpp's server. A local host is the default
//! because setup should not ask for a key before the person has seen the app
//! work.
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;
use thread_flow_ports::host::Model;

/// The port Ollama listens on.
const OLLAMA_PORT: u16 = 11434;
/// The port llama.cpp's server listens on.
const LLAMACPP_PORT: u16 = 8080;
/// The longest the app waits for one local host to answer.
const WAIT: Duration = Duration::from_millis(400);

/// The first local model that answers, if one does.
#[must_use]
pub fn detect() -> Option<Model> {
    local(OLLAMA_PORT, "/api/tags", "ollama", ollama_model)
        .or_else(|| local(LLAMACPP_PORT, "/v1/models", "llamacpp", llamacpp_model))
}

fn local(port: u16, path: &str, provider: &str, pick: fn(&str) -> Option<String>) -> Option<Model> {
    let body = get(port, path)?;
    pick(&body).map(|model| Model {
        provider: provider.to_owned(),
        model,
    })
}

/// One GET to the loopback address, and the body of a 200 answer.
fn get(port: u16, path: &str) -> Option<String> {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&address, WAIT).ok()?;
    stream.set_read_timeout(Some(WAIT)).ok()?;
    stream.set_write_timeout(Some(WAIT)).ok()?;
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
    )
    .ok()?;
    let mut text = String::new();
    stream.read_to_string(&mut text).ok()?;
    body_of(&text)
}
/// The body of a 200 answer, and nothing for another status or no split.
fn body_of(text: &str) -> Option<String> {
    let (head, body) = text.split_once("\r\n\r\n")?;
    let ok = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        == Some("200");
    ok.then(|| body.to_owned())
}

/// The first model Ollama lists that can call tools, else the first it lists.
fn ollama_model(body: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    let models = json.get("models")?.as_array()?;
    let tools = |one: &&serde_json::Value| {
        one.get("capabilities")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|all| all.iter().any(|one| one.as_str() == Some("tools")))
    };
    let pick = models.iter().find(tools).or_else(|| models.first())?;
    pick.get("name")?.as_str().map(str::to_owned)
}

/// The first model llama.cpp's server lists.
fn llamacpp_model(body: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    json.get("data")?
        .as_array()?
        .first()?
        .get("id")?
        .as_str()
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_200_answer_gives_its_body() {
        assert_eq!(
            body_of("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}").as_deref(),
            Some("{}")
        );
    }

    #[test]
    fn another_status_gives_nothing() {
        assert_eq!(body_of("HTTP/1.1 500 No\r\n\r\n{}"), None);
    }

    #[test]
    fn an_answer_with_no_split_gives_nothing() {
        assert_eq!(body_of("not an answer"), None);
    }

    #[test]
    fn ollama_gives_its_first_model() {
        assert_eq!(
            ollama_model(r#"{"models":[{"name":"qwen3:1.7b"},{"name":"llama3.2:3b"}]}"#).as_deref(),
            Some("qwen3:1.7b")
        );
    }

    #[test]
    fn ollama_prefers_a_model_that_can_call_tools() {
        assert_eq!(
            ollama_model(
                r#"{"models":[{"name":"plain"},{"name":"worker","capabilities":["completion","tools"]}]}"#
            )
            .as_deref(),
            Some("worker")
        );
    }

    #[test]
    fn ollama_with_no_model_gives_nothing() {
        assert_eq!(ollama_model(r#"{"models":[]}"#), None);
    }

    #[test]
    fn llama_cpp_gives_its_first_model() {
        assert_eq!(
            llamacpp_model(r#"{"object":"list","data":[{"id":"a.gguf"}]}"#).as_deref(),
            Some("a.gguf")
        );
    }
}
