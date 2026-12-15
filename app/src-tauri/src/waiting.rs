// SPDX-License-Identifier: LicenseRef-Proprietary
//! The shell's own page: what the window shows when the core could not
//! start, since there are then no screens to show. The page says why. The
//! words come from the screens' catalog (`C-own-language`).
//!
//! Pure but for [`serve`], which answers every request on a listener with
//! the page.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

/// The most bytes of a request the page's listener reads before it answers.
pub const REQUEST_BYTES: usize = 4096;

/// How long the listener waits for a request's bytes.
pub const REQUEST_WAIT: Duration = Duration::from_secs(1);

/// The page's words, from the catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    /// The catalog's language, for the page's `lang`.
    pub lang: String,
    /// The page's title.
    pub title: String,
    /// thread-flow could not start.
    pub down: String,
    /// What the person does next.
    pub again: String,
    /// The label of the reason.
    pub why: String,
}

/// The catalog the screens are built with.
const CATALOG: &str = include_str!("../../screens/src/strings.json");

/// Reads the page's words from the catalog's JSON.
///
/// # Errors
///
/// When the JSON does not parse or a word is missing, with which.
pub fn words_from(catalog: &str) -> Result<Words, String> {
    let all: serde_json::Value =
        serde_json::from_str(catalog).map_err(|err| format!("the catalog: {err}"))?;
    let word = |path: &str| {
        all.pointer(path)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| format!("the catalog has no text at {path}"))
    };
    Ok(Words {
        lang: word("/lang")?,
        title: word("/title")?,
        down: word("/shell/down")?,
        again: word("/shell/again")?,
        why: word("/shell/why")?,
    })
}

/// The page's words from the catalog the shell was built with.
///
/// # Errors
///
/// As [`words_from`]; a test holds that the built-in catalog reads.
pub fn words() -> Result<Words, String> {
    words_from(CATALOG)
}

/// Text made safe to stand inside HTML, as text or inside an attribute in
/// double quotes.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

const STYLE: &str = "body{font:1rem/1.5 system-ui,sans-serif;margin:3rem auto;max-width:44rem;\
padding:0 1.5rem;color:#1c1c1c;background:#fff}h1{font-size:1.5rem}h2{font-size:1rem;\
margin:1.5rem 0 .25rem}.why{overflow-wrap:anywhere}\
@media(prefers-color-scheme:dark){body{color:#eee;background:#161616}}";

/// The page that says the core could not start, and why. It loads nothing
/// and runs no script.
#[must_use]
pub fn page(why: &str, words: &Words) -> String {
    format!(
        "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width\"><title>{}</title>\
<style>{STYLE}</style></head><body><main><h1>{}</h1>\
<div role=\"alert\"><p>{}</p><p>{}</p></div><h2>{}</h2><p class=\"why\">{}</p>\
</main></body></html>",
        escape(&words.lang),
        escape(&words.title),
        escape(&words.title),
        escape(&words.down),
        escape(&words.again),
        escape(&words.why),
        escape(why),
    )
}

/// One HTTP answer that carries the page: never kept, and allowed to load
/// nothing but its own style.
#[must_use]
pub fn answer(page: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
Cache-Control: no-store\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\n\
Connection: close\r\n\r\n{page}",
        page.len()
    )
    .into_bytes()
}

/// Whether a read ended because the caller said nothing in time.
fn is_silence(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
    )
}

/// Answers every request on `listener` with `page`, one at a time, until
/// the listener fails. `tell` hears each request the listener could not
/// answer. A caller that connects and says nothing within [`REQUEST_WAIT`],
/// as a web view does to have a connection ready, is no failure and is not
/// told.
pub fn serve(listener: &TcpListener, page: &str, tell: &dyn Fn(String)) {
    let answered_with = answer(page);
    for stream in listener.incoming() {
        let mut stream = match stream {
            Ok(stream) => stream,
            Err(err) => return tell(format!("the shell's page stopped listening: {err}")),
        };
        // The request is read so the answer is not sent into a closed
        // door; what it asks for does not matter, since there is one page.
        let mut request = [0_u8; REQUEST_BYTES];
        let answered = stream
            .set_read_timeout(Some(REQUEST_WAIT))
            .and_then(|()| stream.read(&mut request))
            .and_then(|_| stream.write_all(&answered_with))
            .and_then(|()| stream.flush());
        match answered {
            Ok(()) => {}
            Err(err) if is_silence(&err) => {}
            Err(err) => tell(format!("the shell's page could not answer: {err}")),
        }
    }
}
