// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The shell's own page, which says the core could not start and why: its
//! words from the catalog, its HTML, its answer, and its listener.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use thread_flow_shell_lib::waiting::{
    REQUEST_BYTES, Words, answer, escape, page, serve, words, words_from,
};

fn some_words() -> Words {
    Words {
        lang: String::from("en"),
        title: String::from("Thread Flow"),
        down: String::from("It could not start."),
        again: String::from("Put it right, then open it again."),
        why: String::from("Why"),
    }
}

#[test]
fn a_request_is_read_up_to_four_kilobytes() {
    assert_eq!(REQUEST_BYTES, 4096);
}

// The words.

#[test]
fn the_catalog_the_shell_was_built_with_holds_every_word_of_the_page() {
    let words = words().expect("the catalog reads");
    assert_eq!(
        (words.lang.as_str(), words.title.as_str()),
        ("en", "Thread Flow")
    );
    assert!(
        ![&words.down, &words.again, &words.why]
            .iter()
            .any(|word| word.is_empty())
    );
}

#[test]
fn words_from_reads_each_word_from_its_place() {
    let catalog = r#"{"lang":"cy","title":"t","shell":{"down":"d","again":"a","why":"w"}}"#;
    assert_eq!(
        words_from(catalog),
        Ok(Words {
            lang: String::from("cy"),
            title: String::from("t"),
            down: String::from("d"),
            again: String::from("a"),
            why: String::from("w"),
        })
    );
}

#[rstest::rstest]
fn words_from_names_the_word_a_catalog_lacks(#[values("down", "again", "why")] missing: &str) {
    let mut shell = serde_json::json!({ "down": "d", "again": "a", "why": "w" });
    shell.as_object_mut().expect("an object").remove(missing);
    let catalog = serde_json::json!({ "lang": "en", "title": "t", "shell": shell });
    assert_eq!(
        words_from(&catalog.to_string()),
        Err(format!("the catalog has no text at /shell/{missing}"))
    );
}

#[test]
fn words_from_names_a_missing_language_first() {
    assert_eq!(
        words_from(r#"{"title":"t"}"#),
        Err(String::from("the catalog has no text at /lang"))
    );
}

#[test]
fn words_from_refuses_what_is_not_json() {
    assert!(
        words_from("{")
            .expect_err("not JSON")
            .starts_with("the catalog: ")
    );
}

// Escaping.

#[test]
fn escape_turns_the_five_characters_html_reads_into_their_names() {
    assert_eq!(
        escape(r#"<a href="x" id='y'>&</a>"#),
        "&lt;a href=&quot;x&quot; id=&#39;y&#39;&gt;&amp;&lt;/a&gt;"
    );
}

// The page.

#[test]
fn the_page_says_so_as_an_alert_with_why() {
    let html = page("the store: a bad shape", &some_words());
    assert!(
        html.contains("<div role=\"alert\"><p>It could not start.</p><p>Put it right, then open it again.</p></div><h2>Why</h2><p class=\"why\">the store: a bad shape</p>"),
        "{html}"
    );
}

#[test]
fn the_page_escapes_the_reason_and_the_words() {
    let mut words = some_words();
    words.title = String::from("<t>");
    words.down = String::from("a & b");
    let html = page("<script>x</script>", &words);
    assert!(
        !["<script>", "<t>", "a & b"]
            .iter()
            .any(|raw| html.contains(raw)),
        "{html}"
    );
}

#[test]
fn the_page_loads_nothing_and_runs_no_script() {
    let html = page("why", &some_words());
    assert!(
        !["<script", "src=", "href=", "http-equiv", "url("]
            .iter()
            .any(|forbidden| html.contains(forbidden)),
        "{html}"
    );
}

// The answer.

#[test]
fn the_answer_is_one_html_page_never_kept_that_may_load_nothing() {
    let text = String::from_utf8(answer("<p>é</p>")).expect("the answer is UTF-8");
    let (head, body) = text.split_once("\r\n\r\n").expect("a head and a body");
    assert_eq!(body, "<p>é</p>");
    assert_eq!(
        head.split("\r\n").collect::<Vec<_>>(),
        [
            "HTTP/1.1 200 OK",
            "Content-Type: text/html; charset=utf-8",
            "Content-Length: 9",
            "Cache-Control: no-store",
            "Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'",
            "Connection: close",
        ]
    );
}

// The listener.

fn get(port: u16) -> String {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("the page listens");
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n")
        .expect("the request goes");
    let mut text = String::new();
    stream.read_to_string(&mut text).expect("the answer comes");
    text
}

#[test]
fn the_listener_answers_each_request_with_the_page() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a free port");
    let port = listener.local_addr().expect("an address").port();
    thread::spawn(move || serve(&listener, "<p>the page</p>", &|_| {}));
    let answers = [get(port), get(port)];
    assert!(
        answers.iter().all(
            |text| text.starts_with("HTTP/1.1 200 OK\r\n") && text.ends_with("<p>the page</p>")
        ),
        "{answers:?}"
    );
}

#[test]
fn the_listener_waits_out_a_caller_that_says_nothing_tells_no_failure_and_takes_the_next() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a free port");
    let port = listener.local_addr().expect("an address").port();
    let told = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&told);
    thread::spawn(move || {
        serve(&listener, "<p>the page</p>", &|what| {
            heard.lock().expect("the lock").push(what);
        });
    });
    // A caller that says nothing: the listener waits its second and goes on.
    let silent = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("the page listens");
    let answer = get(port);
    drop(silent);
    assert!(answer.contains("<p>the page</p>"));
    assert!(told.lock().expect("the lock").is_empty());
}
