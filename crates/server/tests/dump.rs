// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The screens' dumps: each kept as its HTML and its view, numbered on from
//! the dumps already there, the oldest going past the most kept.

mod common;

use common::Scratch;
use std::fs;
use thread_flow_server::dump::{DUMP_BYTES, DUMP_FOLDER, DUMPS_KEPT, Dump, Dumps};

fn drawn(html: &str) -> Dump {
    Dump {
        why: String::from("draw"),
        html: String::from(html),
        view: Some(String::from("{\"kind\":\"list\"}")),
    }
}

#[test]
fn a_dump_keeps_the_html_as_drawn() {
    let scratch = Scratch::new("dump-html");
    let dumps = Dumps::open(&scratch.join("data")).expect("the dumps open");
    let number = dumps.keep(&drawn("<p>a card</p>")).expect("kept");
    let html = fs::read_to_string(scratch.join(&format!("data/{DUMP_FOLDER}/{number:06}.html")));
    assert_eq!(html.expect("the html"), "<p>a card</p>");
}

#[test]
fn a_dump_keeps_the_view_that_drew_it() {
    let scratch = Scratch::new("dump-view");
    let dumps = Dumps::open(&scratch.join("data")).expect("the dumps open");
    let number = dumps.keep(&drawn("<p></p>")).expect("kept");
    let view =
        fs::read_to_string(scratch.join(&format!("data/{DUMP_FOLDER}/{number:06}.view.json")));
    assert_eq!(view.expect("the view"), "{\"kind\":\"list\"}");
}

#[test]
fn a_dump_with_no_view_keeps_no_view_file() {
    let scratch = Scratch::new("dump-no-view");
    let dumps = Dumps::open(&scratch.join("data")).expect("the dumps open");
    let alert = Dump {
        why: String::from("alert"),
        html: String::from("<p></p>"),
        view: None,
    };
    let number = dumps.keep(&alert).expect("kept");
    assert!(
        !scratch
            .join(&format!("data/{DUMP_FOLDER}/{number:06}.view.json"))
            .exists()
    );
}

#[test]
fn numbering_goes_on_after_the_dumps_already_there() {
    let scratch = Scratch::new("dump-numbering");
    let first = Dumps::open(&scratch.join("data")).expect("the dumps open");
    first.keep(&drawn("<p></p>")).expect("kept");
    let again = Dumps::open(&scratch.join("data")).expect("the dumps open again");
    assert_eq!(again.keep(&drawn("<p></p>")).expect("kept"), 2);
}

#[test]
fn the_oldest_dump_goes_past_the_most_kept() {
    let scratch = Scratch::new("dump-oldest");
    let dumps = Dumps::open(&scratch.join("data")).expect("the dumps open");
    let numbers: Vec<u64> = (0..=DUMPS_KEPT)
        .map(|_| dumps.keep(&drawn("<p></p>")).expect("kept"))
        .collect();
    let first = numbers.first().expect("a first dump");
    assert!(
        !scratch
            .join(&format!("data/{DUMP_FOLDER}/{first:06}.html"))
            .exists()
    );
}

#[test]
fn a_dump_past_the_most_bytes_is_cut() {
    let scratch = Scratch::new("dump-cut");
    let dumps = Dumps::open(&scratch.join("data")).expect("the dumps open");
    let number = dumps.keep(&drawn(&"é".repeat(DUMP_BYTES))).expect("kept");
    let size = fs::metadata(scratch.join(&format!("data/{DUMP_FOLDER}/{number:06}.html")))
        .expect("the html")
        .len();
    assert_eq!(size, DUMP_BYTES as u64);
}
