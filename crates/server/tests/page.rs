// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The page: the address of each place, the escaping, and the HTML page for
//! a screen. Every
//! screen is built by hand from its public fields.

use thread_flow_domain::commitment::State;
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::needs::Need;
use thread_flow_server::page::{at, escape, notice, page, path};
use thread_flow_server::screen::{
    At, Card, Decision, Line, Main, Move, Moves, Note, Screen, Step, Tile,
};

/// Text with every character `escape` changes, and its escaped form.
const RAW: &str = "a<i>&\"'z";
const ESC: &str = "a&lt;i&gt;&amp;&quot;&#39;z";

fn id(n: u64) -> TaskId {
    TaskId::numbered(n)
}

fn card(n: u64, what: &str, need: Need) -> Card {
    Card {
        task: id(n),
        what: what.to_string(),
        need,
        doer: "you".to_string(),
        detail: None,
        path: Vec::new(),
        waiters: Vec::new(),
    }
}

fn tile(n: u64, what: &str, state: State) -> Tile {
    Tile {
        task: id(n),
        what: what.to_string(),
        state,
        doer: "you".to_string(),
        parts: 0,
        need: None,
    }
}

fn line(n: u64, what: &str, note: Note) -> Line {
    Line {
        task: id(n),
        what: what.to_string(),
        note,
    }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_string()).collect()
}

fn screen(at: At, main: Main) -> Screen {
    Screen {
        at,
        main,
        then: Vec::new(),
        then_more: 0,
        working: Vec::new(),
        working_more: 0,
        moves: Moves::default(),
    }
}

fn pass_of(cards: Vec<Card>, current: usize, pending: Option<Decision>) -> Screen {
    let task = cards[current].task;
    screen(
        At::Pass { task, pending },
        Main::Pass {
            cards,
            current,
            pending,
        },
    )
}

/// The `owes` text of a card with nothing pending.
fn owes_of(c: &Card) -> String {
    match c.need {
        Need::Answer => "A question for you.".to_string(),
        Need::Accept => format!("Reported done by {}. Accept?", c.doer),
        Need::Counter => format!("{} offers other terms. Accept?", c.doer),
        Need::Wait => "Waiting on someone or something.".to_string(),
    }
}

fn pass_one(c: Card) -> Screen {
    pass_of(vec![c], 0, None)
}

fn levels_of(path: Vec<String>, list: Vec<Tile>, current: usize, parts: Vec<Tile>) -> Screen {
    let task = list[current].task;
    screen(
        At::Levels { task },
        Main::Levels {
            path,
            list,
            current,
            parts,
        },
    )
}

fn levels_one(t: Tile) -> Screen {
    levels_of(Vec::new(), vec![t], 0, Vec::new())
}

fn empty() -> Screen {
    screen(At::Start, Main::Empty)
}

fn mv(label: &'static str, step: Step) -> Option<Move> {
    Some(Move { label, step })
}

fn go(label: &'static str, place: At) -> Option<Move> {
    mv(label, Step::Go(place))
}

fn assert_in_order(text: &str, parts: &[&str]) {
    let mut rest = 0;
    parts.iter().for_each(|part| {
        let found = text[rest..]
            .find(part)
            .unwrap_or_else(|| panic!("`{part}` is not after the part before it in:\n{text}"));
        rest += found + part.len();
    });
}

fn assert_has(text: &str, part: &str) {
    assert!(text.contains(part), "`{part}` is not in the page:\n{text}");
}

fn assert_lacks(text: &str, part: &str) {
    assert!(!text.contains(part), "`{part}` is in the page:\n{text}");
}

fn count(text: &str, part: &str) -> usize {
    text.matches(part).count()
}

// ---- path ----

#[test]
fn the_start_has_the_path_slash() {
    assert_eq!(path(At::Start), "/");
}

#[test]
fn the_pass_with_nothing_pending_has_the_path_pass_n() {
    let place = At::Pass {
        task: id(5),
        pending: None,
    };
    assert_eq!(path(place), "/pass/5");
}

#[test]
fn the_pass_with_yes_pending_has_the_path_pass_n_yes() {
    let place = At::Pass {
        task: id(5),
        pending: Some(Decision::Yes),
    };
    assert_eq!(path(place), "/pass/5/yes");
}

#[test]
fn the_pass_with_no_pending_has_the_path_pass_n_no() {
    let place = At::Pass {
        task: id(5),
        pending: Some(Decision::No),
    };
    assert_eq!(path(place), "/pass/5/no");
}

#[test]
fn the_pass_with_answer_pending_has_the_path_pass_n_answer() {
    let place = At::Pass {
        task: id(5),
        pending: Some(Decision::Answer),
    };
    assert_eq!(path(place), "/pass/5/answer");
}

#[test]
fn the_levels_have_the_path_levels_n() {
    assert_eq!(path(At::Levels { task: id(12) }), "/levels/12");
}

#[test]
fn task_zero_is_written_as_a_single_zero() {
    assert_eq!(path(At::Levels { task: id(0) }), "/levels/0");
}

#[test]
fn the_number_is_decimal_with_every_digit_of_the_largest_task() {
    let task = id(u64::MAX);
    assert_eq!(path(At::Levels { task }), format!("/levels/{}", u64::MAX));
}

// ---- at ----

fn places() -> Vec<At> {
    let mut all = vec![At::Start];
    [0, 1, 9, 10, 4_000_000_000].into_iter().for_each(|n| {
        all.push(At::Pass {
            task: id(n),
            pending: None,
        });
        all.push(At::Pass {
            task: id(n),
            pending: Some(Decision::Yes),
        });
        all.push(At::Pass {
            task: id(n),
            pending: Some(Decision::No),
        });
        all.push(At::Pass {
            task: id(n),
            pending: Some(Decision::Answer),
        });
        all.push(At::Levels { task: id(n) });
    });
    all
}

#[test]
fn at_gives_back_the_place_of_every_path() {
    places().into_iter().for_each(|place| {
        assert_eq!(at(&path(place)), Some(place), "{place:?}");
    });
}

#[test]
fn at_takes_the_path_slash_as_the_start() {
    assert_eq!(at("/"), Some(At::Start));
}

#[test]
fn at_takes_pass_n_as_the_pass_with_nothing_pending() {
    assert_eq!(
        at("/pass/7"),
        Some(At::Pass {
            task: id(7),
            pending: None
        })
    );
}

#[test]
fn at_takes_pass_n_yes_as_yes_pending() {
    assert_eq!(
        at("/pass/7/yes"),
        Some(At::Pass {
            task: id(7),
            pending: Some(Decision::Yes)
        })
    );
}

#[test]
fn at_takes_pass_n_no_as_no_pending() {
    assert_eq!(
        at("/pass/7/no"),
        Some(At::Pass {
            task: id(7),
            pending: Some(Decision::No)
        })
    );
}

#[test]
fn at_takes_pass_n_answer_as_answer_pending() {
    assert_eq!(
        at("/pass/7/answer"),
        Some(At::Pass {
            task: id(7),
            pending: Some(Decision::Answer)
        })
    );
}

#[test]
fn at_refuses_near_misses_of_pass_n_answer() {
    [
        "/pass/5/answers",
        "/pass/5/answer/",
        "/pass/5/Answer",
        "/pass/5/ANSWER",
        "/pass/5/answe",
        "/pass/5/ answer",
        "/pass/5/answer ",
        "/pass/5/answer?then=/",
        "/pass/5/answer/yes",
        "/pass/05/answer",
        "/pass/+5/answer",
        "/pass//answer",
        "/pass/answer",
        "/levels/5/answer",
        "/answer",
    ]
    .into_iter()
    .for_each(|text| {
        assert_eq!(at(text), None, "{text:?}");
    });
}

#[test]
fn at_takes_levels_n_as_the_levels() {
    assert_eq!(at("/levels/7"), Some(At::Levels { task: id(7) }));
}

#[test]
fn at_takes_the_largest_number_of_a_u64() {
    assert_eq!(
        at(&format!("/levels/{}", u64::MAX)),
        Some(At::Levels { task: id(u64::MAX) })
    );
}

#[test]
fn at_takes_zero() {
    assert_eq!(at("/levels/0"), Some(At::Levels { task: id(0) }));
}

#[test]
fn at_refuses_a_number_too_large_for_a_u64() {
    assert_eq!(at("/pass/18446744073709551616"), None);
    assert_eq!(at("/levels/18446744073709551616"), None);
    assert_eq!(at("/pass/99999999999999999999999/yes"), None);
}

#[test]
fn at_refuses_a_leading_zero() {
    assert_eq!(at("/pass/05"), None);
    assert_eq!(at("/pass/00"), None);
    assert_eq!(at("/pass/05/yes"), None);
    assert_eq!(at("/levels/05"), None);
}

#[test]
fn at_refuses_a_sign() {
    assert_eq!(at("/pass/+5"), None);
    assert_eq!(at("/pass/-5"), None);
    assert_eq!(at("/levels/+5"), None);
    assert_eq!(at("/levels/-0"), None);
}

#[test]
fn at_refuses_a_space() {
    assert_eq!(at("/pass/ 5"), None);
    assert_eq!(at("/pass/5 "), None);
    assert_eq!(at(" /pass/5"), None);
    assert_eq!(at("/pass/5/ yes"), None);
    assert_eq!(at(" /"), None);
}

#[test]
fn at_refuses_a_trailing_slash() {
    assert_eq!(at("/pass/5/"), None);
    assert_eq!(at("/pass/5/yes/"), None);
    assert_eq!(at("/pass/5/no/"), None);
    assert_eq!(at("/levels/5/"), None);
}

#[test]
fn at_refuses_a_query() {
    assert_eq!(at("/?x=1"), None);
    assert_eq!(at("/pass/5?x=1"), None);
    assert_eq!(at("/pass/5/yes?then=/pass/6"), None);
    assert_eq!(at("/levels/5?"), None);
}

#[test]
fn at_refuses_any_other_text() {
    [
        "",
        "pass/5",
        "/pass",
        "/pass/",
        "/levels",
        "/levels/",
        "/pass/x",
        "/pass/5/maybe",
        "/pass/5/YES",
        "/levels/5/yes",
        "/levels/5/no",
        "/Pass/5",
        "//",
        "/other",
        "/pass/5/yes/no",
    ]
    .into_iter()
    .for_each(|text| {
        assert_eq!(at(text), None, "{text:?}");
    });
}

#[test]
fn at_refuses_digits_that_are_not_ascii() {
    assert_eq!(at("/pass/\u{663}"), None);
    assert_eq!(at("/levels/\u{ff15}"), None);
}

// ---- escape ----

#[test]
fn escape_turns_an_ampersand_into_amp() {
    assert_eq!(escape("&"), "&amp;");
}

#[test]
fn escape_turns_a_less_than_into_lt() {
    assert_eq!(escape("<"), "&lt;");
}

#[test]
fn escape_turns_a_greater_than_into_gt() {
    assert_eq!(escape(">"), "&gt;");
}

#[test]
fn escape_turns_a_double_quote_into_quot() {
    assert_eq!(escape("\""), "&quot;");
}

#[test]
fn escape_turns_a_single_quote_into_numeric_39() {
    assert_eq!(escape("'"), "&#39;");
}

#[test]
fn escape_changes_nothing_else() {
    let text = "plain text, 123 \u{e9}\u{2192} / \\ = ; # \n\t `x`";
    assert_eq!(escape(text), text);
}

#[test]
fn escape_of_nothing_is_nothing() {
    assert_eq!(escape(""), "");
}

#[test]
fn escape_does_not_escape_its_own_output_twice() {
    assert_eq!(escape("<&>"), "&lt;&amp;&gt;");
}

#[test]
fn escape_changes_each_character_where_it_stands() {
    assert_eq!(escape(RAW), ESC);
}

// ---- the head, and the whole page ----

#[test]
fn the_page_has_the_lines_of_the_head_in_order() {
    let html = page(&pass_one(card(5, "paint", Need::Answer)));
    assert_in_order(
        &html,
        &[
            "<!doctype html>",
            "<html lang=\"en\">",
            "<head>",
            "<meta charset=\"utf-8\">",
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">",
            "<title>paint</title>",
            "<link rel=\"stylesheet\" href=\"/page.css\">",
            "<script src=\"/page.js\" defer></script>",
            "</head>",
            "<body class=\"pass\">",
            "<main>",
            "</main>",
            "</body>",
            "</html>",
        ],
    );
}

#[test]
fn the_page_starts_with_the_doctype() {
    let html = page(&empty());
    assert!(html.starts_with("<!doctype html>"), "{html}");
}

#[test]
fn the_page_ends_with_the_closing_html() {
    [empty(), pass_one(card(1, "a", Need::Answer))]
        .into_iter()
        .for_each(|s| {
            let html = page(&s);
            assert!(html.trim_end().ends_with("</html>"), "{html}");
        });
}

#[test]
fn each_line_of_the_head_stands_once() {
    let html = page(&levels_one(tile(1, "a", State::Requested)));
    [
        "<!doctype html>",
        "<html lang=\"en\">",
        "<head>",
        "<meta charset=\"utf-8\">",
        "<link rel=\"stylesheet\" href=\"/page.css\">",
        "<script src=\"/page.js\" defer></script>",
        "</head>",
        "</body>",
        "</html>",
    ]
    .into_iter()
    .for_each(|part| {
        assert_eq!(count(&html, part), 1, "{part}");
    });
}

#[test]
fn the_title_of_the_pass_is_the_what_of_the_current_card() {
    let s = pass_of(
        vec![
            card(1, "first", Need::Answer),
            card(2, "second", Need::Answer),
        ],
        1,
        None,
    );
    assert_has(&page(&s), "<title>second</title>");
}

#[test]
fn the_title_of_the_levels_is_the_what_of_the_current_tile() {
    let s = levels_of(
        Vec::new(),
        vec![
            tile(1, "first", State::Promised),
            tile(2, "second", State::Promised),
        ],
        1,
        vec![tile(3, "part", State::Promised)],
    );
    assert_has(&page(&s), "<title>second</title>");
}

#[test]
fn the_title_of_the_empty_view_is_thread_flow() {
    assert_has(&page(&empty()), "<title>thread-flow-cli</title>");
}

#[test]
fn the_title_is_escaped() {
    let html = page(&pass_one(card(1, RAW, Need::Answer)));
    assert_has(&html, &format!("<title>{ESC}</title>"));
}

#[test]
fn the_title_of_the_levels_is_escaped() {
    let html = page(&levels_one(tile(1, RAW, State::Requested)));
    assert_has(&html, &format!("<title>{ESC}</title>"));
}

#[test]
fn the_body_class_of_the_pass_is_pass() {
    assert_has(
        &page(&pass_one(card(1, "a", Need::Answer))),
        "<body class=\"pass\">",
    );
}

#[test]
fn the_body_class_of_the_levels_is_levels() {
    assert_has(
        &page(&levels_one(tile(1, "a", State::Requested))),
        "<body class=\"levels\">",
    );
}

#[test]
fn the_body_class_of_the_empty_view_is_empty() {
    assert_has(&page(&empty()), "<body class=\"empty\">");
}

// ---- the empty view ----

#[test]
fn the_empty_view_says_no_tasks_yet() {
    assert_has(
        &page(&empty()),
        "<main><p class=\"empty\">No tasks yet</p></main>",
    );
}

#[test]
fn the_empty_view_has_no_aside() {
    let mut s = empty();
    s.then = vec![line(1, "a", Note::Waits)];
    s.working = vec![line(2, "b", Note::Waits)];
    assert_lacks(&page(&s), "<aside");
}

#[test]
fn the_empty_view_has_no_nav_when_there_is_no_move() {
    assert_lacks(&page(&empty()), "<nav");
}

#[test]
fn the_empty_view_has_the_nav_of_its_moves() {
    let mut s = empty();
    s.moves.up = go("Open", At::Levels { task: id(2) });
    let html = page(&s);
    assert_has(
        &html,
        "<nav><a class=\"up\" href=\"/levels/2\">Open</a></nav>",
    );
}

// ---- a card ----

fn pass_html(c: Card) -> String {
    page(&pass_one(c))
}

#[test]
fn a_card_has_its_article_with_its_need() {
    let s = pass_of(
        vec![
            card(1, "a", Need::Answer),
            card(2, "b", Need::Accept),
            card(3, "c", Need::Counter),
        ],
        0,
        None,
    );
    let html = page(&s);
    assert_has(
        &html,
        "<article class=\"card current\" data-need=\"answer\">",
    );
    assert_has(&html, "<article class=\"card\" data-need=\"accept\">");
    assert_has(&html, "<article class=\"card\" data-need=\"counter\">");
    assert_eq!(count(&html, "</article>"), 3);
}

#[test]
fn a_current_counter_card_has_its_need() {
    let s = pass_of(vec![card(1, "a", Need::Counter)], 0, None);
    assert_has(
        &page(&s),
        "<article class=\"card current\" data-need=\"counter\">",
    );
}

#[test]
fn the_current_card_is_the_one_at_current() {
    let s = pass_of(
        vec![
            card(1, "a", Need::Answer),
            card(2, "b", Need::Answer),
            card(3, "c", Need::Answer),
        ],
        1,
        None,
    );
    let html = page(&s);
    assert_eq!(count(&html, "card current"), 1);
    assert_in_order(
        &html,
        &[
            "<article class=\"card\" data-need=\"answer\">",
            "<article class=\"card current\" data-need=\"answer\">",
            "<a href=\"/pass/3\">c</a>",
        ],
    );
}

#[test]
fn the_cards_stand_in_order_between_main_and_its_end() {
    let s = pass_of(
        vec![
            card(1, "first", Need::Answer),
            card(2, "second", Need::Answer),
            card(3, "third", Need::Answer),
        ],
        0,
        None,
    );
    assert_in_order(
        &page(&s),
        &[
            "<main>",
            "<a href=\"/levels/1\" aria-current=\"true\">first</a>",
            "<a href=\"/pass/2\">second</a>",
            "<a href=\"/pass/3\">third</a>",
            "</main>",
        ],
    );
}

#[test]
fn the_link_of_the_current_card_carries_aria_current() {
    assert_has(
        &pass_html(card(5, "paint", Need::Answer)),
        "<h1><a href=\"/levels/5\" aria-current=\"true\">paint</a></h1>",
    );
}

#[test]
fn the_link_of_another_card_has_no_aria_current_and_no_pending() {
    let s = pass_of(
        vec![card(5, "a", Need::Accept), card(6, "b", Need::Accept)],
        0,
        Some(Decision::Yes),
    );
    assert_has(&page(&s), "<h1><a href=\"/pass/6\">b</a></h1>");
}

/// The page of a pass whose cards are tasks 5, 6 and 7, the one at `current`
/// the current one.
fn three_cards(current: usize, pending: Option<Decision>) -> String {
    let cards = vec![
        card(5, "a", Need::Accept),
        card(6, "b", Need::Accept),
        card(7, "c", Need::Accept),
    ];
    let task = cards[0].task;
    let mut s = pass_of(cards, 0, pending);
    s.at = At::Pass { task, pending };
    if let Main::Pass { current: c, .. } = &mut s.main {
        *c = current;
    }
    page(&s)
}

fn assert_current_levels(html: &str, n: u64, what: &str) {
    assert_has(
        html,
        &format!("<a href=\"/levels/{n}\" aria-current=\"true\">{what}</a>"),
    );
    assert_lacks(html, &format!("/pass/{n}\""));
}

#[test]
fn the_link_of_the_current_card_goes_to_the_levels_with_nothing_pending() {
    assert_current_levels(&three_cards(1, None), 6, "b");
}

#[test]
fn the_link_of_the_current_card_goes_to_the_levels_with_yes_pending() {
    assert_current_levels(&three_cards(1, Some(Decision::Yes)), 6, "b");
}

#[test]
fn the_link_of_the_current_card_goes_to_the_levels_with_no_pending() {
    assert_current_levels(&three_cards(1, Some(Decision::No)), 6, "b");
}

#[test]
fn the_link_of_the_current_card_goes_to_the_levels_with_answer_pending() {
    let s = pass_of(vec![card(5, "a", Need::Answer)], 0, Some(Decision::Answer));
    assert_current_levels(&page(&s), 5, "a");
}

#[test]
fn only_the_current_card_links_to_the_levels() {
    [None, Some(Decision::Yes), Some(Decision::No)]
        .into_iter()
        .for_each(|pending| {
            (0..3).for_each(|current| {
                let html = three_cards(current, pending);
                assert_eq!(count(&html, "href=\"/levels/"), 1);
                assert_eq!(count(&html, "<a href=\"/pass/"), 2);
                assert_current_levels(&html, 5 + current as u64, ["a", "b", "c"][current]);
            });
        });
}

#[test]
fn a_card_that_is_not_current_links_to_the_pass_with_nothing_pending() {
    let html = three_cards(1, Some(Decision::No));
    assert_has(&html, "<a href=\"/pass/5\">a</a>");
    assert_has(&html, "<a href=\"/pass/7\">c</a>");
}

#[test]
fn a_current_that_is_no_place_in_the_cards_leaves_every_link_at_the_pass() {
    let html = three_cards(3, None);
    assert_has(&html, "<a href=\"/pass/5\">a</a>");
    assert_has(&html, "<a href=\"/pass/6\">b</a>");
    assert_has(&html, "<a href=\"/pass/7\">c</a>");
    assert_lacks(&html, "/levels/");
    assert_lacks(&html, "aria-current");
}

#[test]
fn yes_pending_marks_the_current_article() {
    let s = pass_of(vec![card(5, "a", Need::Accept)], 0, Some(Decision::Yes));
    assert_has(
        &page(&s),
        "<article class=\"card current\" data-need=\"accept\" data-pending=\"yes\">",
    );
}

#[test]
fn no_pending_marks_the_current_article() {
    let s = pass_of(vec![card(5, "a", Need::Accept)], 0, Some(Decision::No));
    assert_has(
        &page(&s),
        "<article class=\"card current\" data-need=\"accept\" data-pending=\"no\">",
    );
}

#[test]
fn nothing_pending_leaves_no_pending_mark() {
    assert_lacks(&pass_html(card(5, "a", Need::Accept)), "data-pending");
}

#[test]
fn only_the_current_card_carries_the_pending_mark() {
    let s = pass_of(
        vec![card(5, "a", Need::Accept), card(6, "b", Need::Accept)],
        1,
        Some(Decision::No),
    );
    let html = page(&s);
    assert_eq!(count(&html, "data-pending"), 1);
    assert_has(&html, "<article class=\"card\" data-need=\"accept\">");
    assert_has(
        &html,
        "<article class=\"card current\" data-need=\"accept\" data-pending=\"no\">",
    );
}

#[test]
fn an_answer_card_owes_a_question_for_you() {
    assert_has(
        &pass_html(card(1, "a", Need::Answer)),
        "<p class=\"owes\">A question for you.</p>",
    );
}

#[test]
fn an_accept_card_owes_the_report_of_its_doer() {
    let mut c = card(1, "a", Need::Accept);
    c.doer = "opus".to_string();
    assert_has(
        &pass_html(c),
        "<p class=\"owes\">Reported done by opus. Accept?</p>",
    );
}

#[test]
fn a_counter_card_owes_the_offer_of_its_doer() {
    let mut c = card(1, "a", Need::Counter);
    c.doer = "opus".to_string();
    assert_has(
        &pass_html(c),
        "<p class=\"owes\">opus offers other terms. Accept?</p>",
    );
}

#[test]
fn the_doer_in_the_owes_text_is_escaped() {
    let mut c = card(1, "a", Need::Accept);
    c.doer = RAW.to_string();
    assert_has(
        &pass_html(c),
        &format!("<p class=\"owes\">Reported done by {ESC}. Accept?</p>"),
    );
    let mut c = card(1, "a", Need::Counter);
    c.doer = RAW.to_string();
    assert_has(
        &pass_html(c),
        &format!("<p class=\"owes\">{ESC} offers other terms. Accept?</p>"),
    );
}

#[test]
fn yes_pending_makes_the_current_card_owe_accepted() {
    [Need::Accept, Need::Counter].into_iter().for_each(|need| {
        let s = pass_of(vec![card(1, "a", need)], 0, Some(Decision::Yes));
        assert_has(&page(&s), "<p class=\"owes\">Accepted.</p>");
    });
}

#[test]
fn no_pending_makes_the_current_card_owe_to_refine() {
    let s = pass_of(vec![card(1, "a", Need::Accept)], 0, Some(Decision::No));
    assert_has(&page(&s), "<p class=\"owes\">To refine.</p>");
}

#[test]
fn a_pending_answer_leaves_the_text_of_other_cards() {
    let s = pass_of(
        vec![card(1, "a", Need::Accept), card(2, "b", Need::Answer)],
        0,
        Some(Decision::Yes),
    );
    let html = page(&s);
    assert_has(&html, "<p class=\"owes\">A question for you.</p>");
    assert_eq!(count(&html, "Accepted."), 1);
}

#[test]
fn a_current_card_with_nothing_pending_keeps_its_own_owes_text() {
    let s = pass_of(vec![card(1, "a", Need::Accept)], 0, None);
    let html = page(&s);
    assert_has(&html, "Reported done by you. Accept?");
    assert_lacks(&html, "Accepted.");
    assert_lacks(&html, "To refine.");
}

#[test]
fn a_card_with_a_path_has_the_path_line_joined_by_arrows() {
    let mut c = card(1, "a", Need::Answer);
    c.path = names(&["A", "B", "C"]);
    assert_has(
        &pass_html(c),
        "<p class=\"path\">A \u{203a} B \u{203a} C</p>",
    );
}

#[test]
fn a_card_with_one_name_in_its_path_has_no_separator() {
    let mut c = card(1, "a", Need::Answer);
    c.path = names(&["A"]);
    assert_has(&pass_html(c), "<p class=\"path\">A</p>");
}

#[test]
fn a_card_with_an_empty_path_has_no_path_line() {
    assert_lacks(&pass_html(card(1, "a", Need::Answer)), "class=\"path\"");
}

#[test]
fn the_names_in_a_path_are_escaped() {
    let mut c = card(1, "a", Need::Answer);
    c.path = vec![RAW.to_string(), RAW.to_string()];
    let html = pass_html(c);
    assert_has(
        &html,
        &format!("<p class=\"path\">{ESC} \u{203a} {ESC}</p>"),
    );
    assert_lacks(&html, "<i>");
}

#[test]
fn the_what_of_a_card_is_escaped() {
    let html = pass_html(card(1, RAW, Need::Answer));
    assert_has(&html, &format!(">{ESC}</a></h1>"));
    assert_lacks(&html, "<i>");
}

#[test]
fn a_card_with_a_detail_has_the_detail_line() {
    let mut c = card(1, "a", Need::Accept);
    c.detail = Some("the fence is red".to_string());
    assert_has(&pass_html(c), "<p class=\"detail\">the fence is red</p>");
}

#[test]
fn a_card_without_a_detail_has_no_detail_line() {
    assert_lacks(&pass_html(card(1, "a", Need::Accept)), "class=\"detail\"");
}

#[test]
fn a_detail_that_is_empty_text_still_has_its_line() {
    let mut c = card(1, "a", Need::Accept);
    c.detail = Some(String::new());
    assert_has(&pass_html(c), "<p class=\"detail\"></p>");
}

#[test]
fn the_detail_is_escaped() {
    let mut c = card(1, "a", Need::Accept);
    c.detail = Some(RAW.to_string());
    let html = pass_html(c);
    assert_has(&html, &format!("<p class=\"detail\">{ESC}</p>"));
    assert_lacks(&html, "<i>");
}

#[test]
fn a_card_with_one_waiter_says_one_task_waits() {
    let mut c = card(1, "a", Need::Answer);
    c.waiters = names(&["A"]);
    assert_has(
        &pass_html(c),
        "<p class=\"waiters\">1 task waits on this: A.</p>",
    );
}

#[test]
fn a_card_with_two_waiters_says_tasks_wait() {
    let mut c = card(1, "a", Need::Answer);
    c.waiters = names(&["A", "B"]);
    assert_has(
        &pass_html(c),
        "<p class=\"waiters\">2 tasks wait on this: A, B.</p>",
    );
}

#[test]
fn a_card_with_three_waiters_counts_and_joins_them() {
    let mut c = card(1, "a", Need::Answer);
    c.waiters = names(&["A", "B", "C"]);
    assert_has(
        &pass_html(c),
        "<p class=\"waiters\">3 tasks wait on this: A, B, C.</p>",
    );
}

#[test]
fn a_card_without_waiters_has_no_waiters_line() {
    assert_lacks(&pass_html(card(1, "a", Need::Answer)), "class=\"waiters\"");
}

#[test]
fn the_waiters_are_escaped() {
    let mut c = card(1, "a", Need::Answer);
    c.waiters = vec![RAW.to_string(), RAW.to_string()];
    let html = pass_html(c);
    assert_has(
        &html,
        &format!("<p class=\"waiters\">2 tasks wait on this: {ESC}, {ESC}.</p>"),
    );
    assert_lacks(&html, "<i>");
}

#[test]
fn the_parts_of_a_card_stand_in_order() {
    let mut c = card(5, "paint", Need::Accept);
    c.path = names(&["A"]);
    c.detail = Some("done".to_string());
    c.waiters = names(&["W"]);
    assert_in_order(
        &pass_html(c),
        &[
            "<article class=\"card current\" data-need=\"accept\">",
            "<p class=\"path\">A</p>",
            "<h1><a href=\"/levels/5\" aria-current=\"true\">paint</a></h1>",
            "<p class=\"owes\">Reported done by you. Accept?</p>",
            "<p class=\"detail\">done</p>",
            "<p class=\"waiters\">1 task waits on this: W.</p>",
            "</article>",
        ],
    );
}

// ---- the box for the person's words ----

const BOX: &str = "<textarea name=\"words\" maxlength=\"1000\" rows=\"3\" placeholder=\"What is not right, or what is missing?\" aria-label=\"What is not right, or what is missing?\"></textarea>";
const KEYS: &str = "<p class=\"keys\">Enter sends. Esc takes back.</p>";
const CURRENT: &str = "<article class=\"card current\" data-need=\"accept\" data-pending=\"no\">";

fn no_html(c: Card) -> String {
    page(&pass_of(vec![c], 0, Some(Decision::No)))
}

fn assert_no_box(html: &str) {
    assert_lacks(html, "<textarea");
    assert_lacks(html, "class=\"keys\"");
}

#[test]
fn with_no_pending_the_current_card_holds_the_box_exactly() {
    let html = no_html(card(5, "a", Need::Accept));
    assert_eq!(count(&html, BOX), 1);
    assert_eq!(count(&html, "<textarea"), 1);
}

#[test]
fn with_no_pending_the_current_card_holds_the_keys_line_exactly() {
    let html = no_html(card(5, "a", Need::Accept));
    assert_eq!(count(&html, KEYS), 1);
    assert_eq!(count(&html, "class=\"keys\""), 1);
}

#[test]
fn the_keys_line_stands_after_the_box() {
    assert_in_order(&no_html(card(5, "a", Need::Accept)), &[BOX, KEYS]);
}

#[test]
fn the_box_and_its_line_stand_after_the_detail_and_before_the_waiters() {
    let mut c = card(5, "paint", Need::Accept);
    c.path = names(&["A"]);
    c.detail = Some("done".to_string());
    c.waiters = names(&["W"]);
    assert_in_order(
        &no_html(c),
        &[
            CURRENT,
            "<p class=\"path\">A</p>",
            "<h1><a href=\"/levels/5\" aria-current=\"true\">paint</a></h1>",
            "<p class=\"owes\">To refine.</p>",
            "<p class=\"detail\">done</p>",
            BOX,
            KEYS,
            "<p class=\"waiters\">1 task waits on this: W.</p>",
            "</article>",
        ],
    );
}

#[test]
fn with_no_detail_the_box_and_its_line_stand_after_the_owes_line() {
    let mut c = card(5, "paint", Need::Accept);
    c.waiters = names(&["W"]);
    assert_in_order(
        &no_html(c),
        &[
            "<p class=\"owes\">To refine.</p>",
            BOX,
            KEYS,
            "<p class=\"waiters\">1 task waits on this: W.</p>",
        ],
    );
}

#[test]
fn with_no_waiters_the_box_and_its_line_stand_before_the_end_of_the_card() {
    let mut c = card(5, "paint", Need::Accept);
    c.detail = Some("done".to_string());
    let html = no_html(c);
    assert_in_order(
        &html,
        &["<p class=\"detail\">done</p>", BOX, KEYS, "</article>"],
    );
    assert_lacks(&html, "class=\"waiters\"");
}

#[test]
fn an_empty_detail_still_comes_before_the_box() {
    let mut c = card(5, "paint", Need::Accept);
    c.detail = Some(String::new());
    assert_in_order(&no_html(c), &["<p class=\"detail\"></p>", BOX, KEYS]);
}

#[test]
fn only_the_current_card_holds_the_box() {
    let s = pass_of(
        vec![
            card(4, "a", Need::Accept),
            card(5, "b", Need::Accept),
            card(6, "c", Need::Accept),
        ],
        1,
        Some(Decision::No),
    );
    let html = page(&s);
    assert_eq!(count(&html, "<textarea"), 1);
    assert_eq!(count(&html, "class=\"keys\""), 1);
    assert_in_order(
        &html,
        &[
            CURRENT,
            BOX,
            KEYS,
            "</article>",
            "<a href=\"/pass/6\">c</a>",
        ],
    );
    let before = &html[..html.find(CURRENT).expect("the current card")];
    assert_no_box(before);
}

#[test]
fn a_card_that_is_not_current_has_no_box_when_no_is_pending() {
    let s = pass_of(
        vec![card(4, "a", Need::Accept), card(5, "b", Need::Accept)],
        0,
        Some(Decision::No),
    );
    let html = page(&s);
    let after = &html[html.find("</article>").expect("a first end")..];
    assert_no_box(after);
}

#[test]
fn with_yes_pending_the_current_card_has_no_box() {
    let s = pass_of(vec![card(5, "a", Need::Accept)], 0, Some(Decision::Yes));
    assert_no_box(&page(&s));
}

#[test]
fn with_nothing_pending_no_card_has_a_box() {
    let s = pass_of(
        vec![card(5, "a", Need::Accept), card(6, "b", Need::Answer)],
        0,
        None,
    );
    assert_no_box(&page(&s));
}

#[test]
fn the_box_comes_with_no_pending_whatever_the_need_of_the_card() {
    [Need::Answer, Need::Accept, Need::Counter]
        .into_iter()
        .for_each(|need| {
            let html = no_html(card(5, "a", need));
            assert_eq!(count(&html, BOX), 1, "{need:?}");
            assert_eq!(count(&html, KEYS), 1, "{need:?}");
        });
}

#[test]
fn the_levels_and_the_empty_page_have_no_box() {
    let html = levels_html(
        Vec::new(),
        vec![tile(1, "a", State::Promised)],
        0,
        Vec::new(),
    );
    assert_lacks(&html, "<textarea");
    assert_lacks(&html, KEYS);
    assert_lacks(&html, AKEYS);
    assert_no_box(&page(&empty()));
}

// ---- the box for the person's answer ----

const ABOX: &str = "<textarea name=\"words\" maxlength=\"1000\" rows=\"3\" placeholder=\"Your answer\" aria-label=\"Your answer\"></textarea>";
const AKEYS: &str = "<p class=\"keys\">Enter sends. Esc clears.</p>";
const QUESTION: &str = "<article class=\"card current\" data-need=\"answer\">";

fn question_html(pending: Option<Decision>) -> String {
    page(&pass_of(vec![card(5, "a", Need::Answer)], 0, pending))
}

fn assert_answer_box_once(html: &str) {
    assert_eq!(count(html, ABOX), 1, "{html}");
    assert_eq!(count(html, AKEYS), 1, "{html}");
    assert_eq!(count(html, "<textarea"), 1, "{html}");
    assert_eq!(count(html, "class=\"keys\""), 1, "{html}");
}

#[test]
fn with_nothing_pending_the_current_question_holds_the_answer_box_and_its_line() {
    assert_answer_box_once(&question_html(None));
}

#[test]
fn with_an_answer_pending_the_current_question_holds_the_answer_box_and_its_line() {
    assert_answer_box_once(&question_html(Some(Decision::Answer)));
}

#[test]
fn the_answer_keys_line_stands_after_its_box() {
    [None, Some(Decision::Answer)]
        .into_iter()
        .for_each(|pending| {
            assert_in_order(&question_html(pending), &[ABOX, AKEYS]);
        });
}

#[test]
fn the_answer_box_and_its_line_stand_after_the_detail_and_before_the_waiters() {
    let mut c = card(5, "pick", Need::Answer);
    c.path = names(&["A"]);
    c.detail = Some("why".to_string());
    c.waiters = names(&["W"]);
    [None, Some(Decision::Answer)]
        .into_iter()
        .for_each(|pending| {
            let html = page(&pass_of(vec![c.clone()], 0, pending));
            assert_in_order(
                &html,
                &[
                    QUESTION,
                    "<p class=\"owes\">A question for you.</p>",
                    "<p class=\"detail\">why</p>",
                    ABOX,
                    AKEYS,
                    "<p class=\"waiters\">1 task waits on this: W.</p>",
                    "</article>",
                ],
            );
        });
}

#[test]
fn with_no_detail_the_answer_box_stands_after_the_owes_line() {
    let html = question_html(None);
    assert_in_order(
        &html,
        &[
            "<p class=\"owes\">A question for you.</p>",
            ABOX,
            AKEYS,
            "</article>",
        ],
    );
    assert_lacks(&html, "class=\"detail\"");
    assert_lacks(&html, "class=\"waiters\"");
}

#[test]
fn only_the_current_question_holds_the_answer_box() {
    [None, Some(Decision::Answer)]
        .into_iter()
        .for_each(|pending| {
            let s = pass_of(
                vec![
                    card(4, "a", Need::Answer),
                    card(5, "b", Need::Answer),
                    card(6, "c", Need::Answer),
                ],
                1,
                pending,
            );
            let html = page(&s);
            assert_answer_box_once(&html);
            let before = &html[..html.find(ABOX).expect("the box")];
            assert_eq!(count(before, "</article>"), 1);
            assert_in_order(
                &html,
                &[ABOX, AKEYS, "</article>", "<a href=\"/pass/6\">c</a>"],
            );
        });
}

#[test]
fn a_current_question_has_the_answer_box_among_cards_of_other_needs() {
    let s = pass_of(
        vec![card(4, "a", Need::Accept), card(5, "b", Need::Answer)],
        1,
        None,
    );
    assert_answer_box_once(&page(&s));
}

#[test]
fn a_question_that_is_not_current_has_no_box_with_nothing_or_an_answer_pending() {
    [None, Some(Decision::Answer)]
        .into_iter()
        .for_each(|pending| {
            let s = pass_of(
                vec![card(4, "a", Need::Accept), card(5, "b", Need::Answer)],
                0,
                pending,
            );
            assert_no_box(&page(&s));
        });
}

#[test]
fn the_current_card_of_a_task_to_accept_or_a_counter_has_no_box_with_nothing_pending() {
    [Need::Accept, Need::Counter].into_iter().for_each(|need| {
        assert_no_box(&pass_html(card(5, "a", need)));
    });
}

#[test]
fn with_yes_pending_a_question_has_no_box() {
    assert_no_box(&question_html(Some(Decision::Yes)));
}

#[test]
fn with_no_pending_a_question_holds_the_box_for_a_refinement_and_not_the_one_for_an_answer() {
    let html = question_html(Some(Decision::No));
    assert_eq!(count(&html, BOX), 1);
    assert_eq!(count(&html, KEYS), 1);
    assert_lacks(&html, "Your answer");
    assert_lacks(&html, "Enter sends.</p>");
    assert_lacks(&html, "Esc clears");
}

#[test]
fn the_answer_keys_line_is_not_the_old_line() {
    [None, Some(Decision::Answer)]
        .into_iter()
        .for_each(|pending| {
            let html = question_html(pending);
            assert_lacks(&html, "Enter sends.</p>");
            assert_lacks(&html, "Esc takes back");
        });
}

#[test]
fn with_no_pending_no_need_holds_the_box_for_an_answer() {
    [Need::Answer, Need::Accept, Need::Counter]
        .into_iter()
        .for_each(|need| {
            assert_lacks(&no_html(card(5, "a", need)), "Your answer");
        });
}

#[test]
fn with_a_pending_answer_the_current_question_owes_as_with_nothing_pending() {
    let html = question_html(Some(Decision::Answer));
    assert_has(&html, "<p class=\"owes\">A question for you.</p>");
    assert_lacks(&html, "Accepted.");
    assert_lacks(&html, "To refine.");
}

#[test]
fn a_pending_answer_adds_no_pending_mark() {
    let html = question_html(Some(Decision::Answer));
    assert_has(&html, QUESTION);
    assert_lacks(&html, "data-pending");
}

#[test]
fn a_pending_answer_on_a_card_that_is_not_a_question_changes_neither_owes_nor_the_mark() {
    [Need::Accept, Need::Counter].into_iter().for_each(|need| {
        let c = card(5, "a", need);
        let html = page(&pass_of(vec![c.clone()], 0, Some(Decision::Answer)));
        assert_lacks(&html, "data-pending");
        assert_lacks(&html, "Accepted.");
        assert_lacks(&html, "To refine.");
        assert_has(&html, &format!("<p class=\"owes\">{}</p>", owes_of(&c)));
    });
}

#[test]
fn a_pending_answer_on_a_card_that_is_not_a_question_has_no_box() {
    [Need::Accept, Need::Counter].into_iter().for_each(|need| {
        let s = pass_of(vec![card(5, "a", need)], 0, Some(Decision::Answer));
        assert_no_box(&page(&s));
    });
}

#[test]
fn an_answer_of_words_pending_leaves_the_text_of_other_cards() {
    let s = pass_of(
        vec![card(1, "a", Need::Answer), card(2, "b", Need::Accept)],
        0,
        Some(Decision::Answer),
    );
    let html = page(&s);
    assert_has(&html, "<p class=\"owes\">Reported done by you. Accept?</p>");
    assert_eq!(count(&html, "A question for you."), 1);
}

#[test]
fn a_pending_answer_with_a_current_that_is_no_place_marks_no_card_and_does_not_panic() {
    let main = Main::Pass {
        cards: vec![card(1, "a", Need::Answer)],
        current: 3,
        pending: Some(Decision::Answer),
    };
    let html = page(&screen(At::Start, main));
    assert_lacks(&html, "card current");
    assert_no_box(&html);
}

// ---- the levels ----

fn levels_html(path: Vec<String>, list: Vec<Tile>, current: usize, parts: Vec<Tile>) -> String {
    page(&levels_of(path, list, current, parts))
}

#[test]
fn the_levels_have_the_path_line() {
    let html = levels_html(
        names(&["A", "B"]),
        vec![tile(1, "a", State::Promised)],
        0,
        Vec::new(),
    );
    assert_has(&html, "<p class=\"path\">A \u{203a} B</p>");
}

#[test]
fn the_levels_have_no_path_line_with_an_empty_path() {
    let html = levels_html(
        Vec::new(),
        vec![tile(1, "a", State::Promised)],
        0,
        Vec::new(),
    );
    assert_lacks(&html, "class=\"path\"");
}

#[test]
fn the_names_in_the_path_of_the_levels_are_escaped() {
    let html = levels_html(
        vec![RAW.to_string(), RAW.to_string()],
        vec![tile(1, "a", State::Promised)],
        0,
        Vec::new(),
    );
    assert_has(
        &html,
        &format!("<p class=\"path\">{ESC} \u{203a} {ESC}</p>"),
    );
    assert_lacks(&html, "<i>");
}

#[test]
fn a_tile_has_its_exact_element() {
    let html = page(&levels_one(tile(3, "paint", State::Promised)));
    assert_has(
        &html,
        "<li class=\"tile\"><a href=\"/levels/3\" aria-current=\"true\">paint</a><span class=\"state\">promised</span><span class=\"who\">you</span></li>",
    );
}

#[test]
fn the_list_stands_in_an_ol_of_class_list() {
    let html = levels_html(
        Vec::new(),
        vec![tile(1, "a", State::Promised), tile(2, "b", State::Promised)],
        0,
        Vec::new(),
    );
    assert_in_order(
        &html,
        &[
            "<main>",
            "<ol class=\"list\">",
            "<a href=\"/levels/1\"",
            "<a href=\"/levels/2\">b</a>",
            "</ol>",
            "</main>",
        ],
    );
    assert_eq!(count(&html, "<li class=\"tile"), 2);
}

#[test]
fn the_path_line_comes_before_the_list_and_the_list_before_the_parts() {
    let html = levels_html(
        names(&["A"]),
        vec![tile(1, "a", State::Promised)],
        0,
        vec![tile(2, "b", State::Promised)],
    );
    assert_in_order(
        &html,
        &[
            "<main>",
            "<p class=\"path\">A</p>",
            "<ol class=\"list\">",
            "</ol>",
            "<ol class=\"parts\">",
            "</ol>",
            "</main>",
        ],
    );
}

#[test]
fn the_parts_stand_in_an_ol_of_class_parts() {
    let html = levels_html(
        Vec::new(),
        vec![tile(1, "a", State::Promised)],
        0,
        vec![tile(7, "p", State::Promised), tile(8, "q", State::Promised)],
    );
    assert_in_order(
        &html,
        &[
            "<ol class=\"parts\">",
            "<li class=\"tile\"><a href=\"/levels/7\">p</a>",
            "<li class=\"tile\"><a href=\"/levels/8\">q</a>",
            "</ol>",
        ],
    );
    assert_eq!(count(&html, "<li class=\"tile"), 3);
}

#[test]
fn the_levels_without_parts_have_no_parts_list() {
    let html = page(&levels_one(tile(1, "a", State::Promised)));
    assert_lacks(&html, "class=\"parts\"");
    assert_eq!(count(&html, "<ol"), 1);
}

#[test]
fn only_the_current_tile_of_the_list_carries_aria_current() {
    let html = levels_html(
        Vec::new(),
        vec![
            tile(1, "a", State::Promised),
            tile(2, "b", State::Promised),
            tile(3, "c", State::Promised),
        ],
        1,
        vec![tile(4, "d", State::Promised)],
    );
    assert_eq!(count(&html, "aria-current"), 1);
    assert_has(&html, "<a href=\"/levels/2\" aria-current=\"true\">b</a>");
    assert_has(&html, "<a href=\"/levels/1\">a</a>");
    assert_has(&html, "<a href=\"/levels/3\">c</a>");
    assert_has(&html, "<a href=\"/levels/4\">d</a>");
}

#[test]
fn the_state_word_of_each_state_is_shown() {
    let words = [
        (State::Requested, "requested"),
        (State::Countered, "countered"),
        (State::Promised, "promised"),
        (State::ReportedDone, "reported done"),
        (State::Accepted, "accepted"),
        (State::Declined, "declined"),
        (State::Withdrawn, "withdrawn"),
        (State::Released, "released"),
        (State::Lapsed, "lapsed"),
    ];
    words.into_iter().for_each(|(state, word)| {
        let html = page(&levels_one(tile(1, "a", state)));
        assert_has(&html, &format!("<span class=\"state\">{word}</span>"));
    });
}

#[test]
fn a_tile_whose_state_has_not_ended_has_the_class_tile() {
    [
        State::Requested,
        State::Countered,
        State::Promised,
        State::ReportedDone,
    ]
    .into_iter()
    .for_each(|state| {
        let html = page(&levels_one(tile(1, "a", state)));
        assert_has(&html, "<li class=\"tile\">");
        assert_lacks(&html, "ended");
    });
}

#[test]
fn a_tile_whose_state_has_ended_has_the_class_tile_ended() {
    [
        State::Accepted,
        State::Declined,
        State::Withdrawn,
        State::Released,
        State::Lapsed,
    ]
    .into_iter()
    .for_each(|state| {
        let html = page(&levels_one(tile(1, "a", state)));
        assert_has(&html, "<li class=\"tile ended\">");
    });
}

#[test]
fn a_tile_with_a_need_has_the_class_tile_needs() {
    [Need::Answer, Need::Accept, Need::Counter]
        .into_iter()
        .for_each(|need| {
            let mut t = tile(1, "a", State::ReportedDone);
            t.need = Some(need);
            let html = page(&levels_one(t));
            assert_has(&html, "<li class=\"tile needs\">");
        });
}

#[test]
fn a_tile_that_has_ended_and_has_a_need_has_the_class_tile_ended_needs() {
    let mut t = tile(1, "a", State::Accepted);
    t.need = Some(Need::Answer);
    assert_has(&page(&levels_one(t)), "<li class=\"tile ended needs\">");
}

#[test]
fn the_class_of_a_tile_in_the_parts_follows_the_same_rules() {
    let needy = needs_tile(8, "b", State::Promised, Need::Answer);
    let html = levels_html(
        Vec::new(),
        vec![tile(1, "a", State::Promised)],
        0,
        vec![tile(7, "p", State::Lapsed), needy],
    );
    assert_has(
        &html,
        "<li class=\"tile ended\"><a href=\"/levels/7\">p</a><span class=\"state\">lapsed</span>",
    );
    assert_has(
        &html,
        "<li class=\"tile needs\"><a href=\"/levels/8\">b</a><span class=\"state\">answer</span>",
    );
}

// ---- the keys line, the current tile's need, and the need's word ----

const LKEYS: &str = "<p class=\"keys\">Esc goes back.</p>";

fn needs_tile(n: u64, what: &str, state: State, need: Need) -> Tile {
    let mut t = tile(n, what, state);
    t.need = Some(need);
    t
}

fn need_word(need: Need) -> &'static str {
    match need {
        Need::Answer => "answer",
        Need::Accept => "accept?",
        Need::Counter => "counter",
        Need::Wait => "waiting",
    }
}

const NEEDS: [Need; 3] = [Need::Answer, Need::Accept, Need::Counter];

/// The levels with the list, current at `current`, and the parts; `current`
/// may be no place in the list.
fn levels_at(list: Vec<Tile>, current: usize, parts: Vec<Tile>) -> String {
    page(&screen(
        At::Levels { task: id(1) },
        Main::Levels {
            path: Vec::new(),
            list,
            current,
            parts,
        },
    ))
}

/// The keys line stands last in `main`: only line breaks and spaces between
/// the last list and it, and between it and `</main>`.
fn assert_ends_with_keys(html: &str) {
    let main = &html[..html.find("</main>").expect("no </main>")];
    let before = main
        .trim_end()
        .strip_suffix(LKEYS)
        .unwrap_or_else(|| panic!("`main` does not end with the keys line:\n{html}"));
    assert!(before.trim_end().ends_with("</ol>"), "{html}");
}

#[test]
fn the_levels_end_with_the_keys_line_after_the_lists_and_before_main_ends() {
    let html = levels_html(
        names(&["A"]),
        vec![tile(1, "a", State::Promised)],
        0,
        vec![tile(2, "b", State::Promised)],
    );
    assert_in_order(
        &html,
        &[
            "<ol class=\"list\">",
            "</ol>",
            "<ol class=\"parts\">",
            "</ol>",
            LKEYS,
            "</main>",
        ],
    );
    assert_ends_with_keys(&html);
    assert_eq!(count(&html, "class=\"keys\""), 1);
}

#[test]
fn the_levels_with_no_parts_end_with_the_keys_line() {
    let html = page(&levels_one(tile(1, "a", State::Promised)));
    assert_ends_with_keys(&html);
    assert_eq!(count(&html, "class=\"keys\""), 1);
}

#[test]
fn the_levels_with_an_empty_path_end_with_the_keys_line() {
    let html = levels_html(
        Vec::new(),
        vec![tile(1, "a", State::Promised)],
        0,
        vec![tile(2, "b", State::Promised)],
    );
    assert_lacks(&html, "class=\"path\"");
    assert_ends_with_keys(&html);
}

#[test]
fn the_keys_line_of_the_levels_stands_after_the_path_line() {
    let html = levels_html(
        names(&["A"]),
        vec![tile(1, "a", State::Promised)],
        0,
        Vec::new(),
    );
    assert_in_order(&html, &["<p class=\"path\">A</p>", LKEYS, "</main>"]);
}

#[test]
fn the_keys_line_of_the_levels_stands_before_the_aside() {
    let html = levels_with_aside(Vec::new(), 0, Vec::new(), 0);
    assert_in_order(&html, &[LKEYS, "</main>", "<aside>"]);
}

#[test]
fn the_keys_line_of_the_levels_is_the_same_with_needs_in_the_list() {
    let html = levels_at(
        vec![needs_tile(1, "a", State::Promised, Need::Answer)],
        0,
        vec![needs_tile(2, "b", State::Promised, Need::Accept)],
    );
    assert_ends_with_keys(&html);
    assert_eq!(count(&html, "class=\"keys\""), 1);
}

#[test]
fn the_pass_and_the_empty_page_have_no_levels_keys_line() {
    assert_lacks(&page(&empty()), "Esc goes back");
    NEEDS.into_iter().for_each(|need| {
        assert_lacks(&page(&pass_one(card(1, "a", need))), "Esc goes back");
    });
}

#[test]
fn the_link_of_the_current_tile_with_a_need_goes_to_the_pass() {
    NEEDS.into_iter().for_each(|need| {
        let html = page(&levels_one(needs_tile(3, "paint", State::Promised, need)));
        assert_has(&html, "<a href=\"/pass/3\" aria-current=\"true\">paint</a>");
        assert_lacks(&html, "/levels/3");
        assert_eq!(count(&html, "aria-current"), 1);
    });
}

#[test]
fn the_current_tile_with_a_need_has_its_exact_element() {
    NEEDS.into_iter().for_each(|need| {
        let html = page(&levels_one(needs_tile(3, "paint", State::Promised, need)));
        let word = need_word(need);
        assert_has(
            &html,
            &format!(
                "<li class=\"tile needs\"><a href=\"/pass/3\" aria-current=\"true\">paint</a><span class=\"state\">{word}</span><span class=\"who\">you</span></li>"
            ),
        );
    });
}

#[test]
fn the_current_tile_that_has_ended_and_has_a_need_links_to_the_pass() {
    let html = page(&levels_one(needs_tile(
        3,
        "a",
        State::Accepted,
        Need::Answer,
    )));
    assert_has(
        &html,
        "<li class=\"tile ended needs\"><a href=\"/pass/3\" aria-current=\"true\">a</a><span class=\"state\">answer</span>",
    );
}

#[test]
fn the_link_of_the_current_tile_without_a_need_stays_at_the_levels() {
    let html = page(&levels_one(tile(3, "a", State::Promised)));
    assert_has(&html, "<a href=\"/levels/3\" aria-current=\"true\">a</a>");
    assert_lacks(&html, "/pass/");
}

#[test]
fn the_other_tiles_of_the_list_keep_the_levels_with_or_without_a_need() {
    NEEDS.into_iter().for_each(|need| {
        let html = levels_at(
            vec![
                needs_tile(1, "a", State::Promised, need),
                tile(2, "b", State::Promised),
                needs_tile(3, "c", State::Promised, need),
            ],
            1,
            Vec::new(),
        );
        assert_has(&html, "<a href=\"/levels/1\">a</a>");
        assert_has(&html, "<a href=\"/levels/2\" aria-current=\"true\">b</a>");
        assert_has(&html, "<a href=\"/levels/3\">c</a>");
        assert_lacks(&html, "/pass/");
    });
}

#[test]
fn only_the_current_tile_with_a_need_changes_its_link_among_others_with_needs() {
    let html = levels_at(
        vec![
            needs_tile(1, "a", State::Promised, Need::Answer),
            needs_tile(2, "b", State::Promised, Need::Accept),
            needs_tile(3, "c", State::Promised, Need::Counter),
        ],
        2,
        Vec::new(),
    );
    assert_has(&html, "<a href=\"/levels/1\">a</a>");
    assert_has(&html, "<a href=\"/levels/2\">b</a>");
    assert_has(&html, "<a href=\"/pass/3\" aria-current=\"true\">c</a>");
    assert_eq!(count(&html, "/pass/"), 1);
}

#[test]
fn the_tiles_of_the_parts_keep_the_levels_with_a_need() {
    NEEDS.into_iter().for_each(|need| {
        let html = levels_at(
            vec![tile(1, "a", State::Promised)],
            0,
            vec![
                needs_tile(7, "p", State::Promised, need),
                needs_tile(8, "q", State::Lapsed, need),
            ],
        );
        assert_has(&html, "<a href=\"/levels/7\">p</a>");
        assert_has(&html, "<a href=\"/levels/8\">q</a>");
        assert_lacks(&html, "/pass/");
    });
}

#[test]
fn a_current_that_is_no_place_in_the_list_leaves_every_link_at_the_levels() {
    let html = levels_at(
        vec![
            needs_tile(1, "a", State::Promised, Need::Answer),
            tile(2, "b", State::Promised),
        ],
        5,
        vec![needs_tile(7, "p", State::Promised, Need::Counter)],
    );
    assert_has(&html, "<a href=\"/levels/1\">a</a>");
    assert_has(&html, "<a href=\"/levels/2\">b</a>");
    assert_has(&html, "<a href=\"/levels/7\">p</a>");
    assert_lacks(&html, "aria-current");
    assert_lacks(&html, "/pass/");
    assert_has(&html, LKEYS);
}

#[test]
fn the_state_of_a_tile_in_the_list_with_a_need_is_the_words_of_the_need() {
    NEEDS.into_iter().for_each(|need| {
        let html = levels_at(
            vec![
                needs_tile(1, "a", State::Promised, need),
                needs_tile(2, "b", State::ReportedDone, need),
            ],
            1,
            Vec::new(),
        );
        let word = need_word(need);
        assert_eq!(
            count(&html, &format!("<span class=\"state\">{word}</span>")),
            2
        );
        assert_lacks(&html, "promised");
        assert_lacks(&html, "reported done");
    });
}

#[test]
fn the_state_of_a_tile_in_the_parts_with_a_need_is_the_words_of_the_need() {
    NEEDS.into_iter().for_each(|need| {
        let html = levels_at(
            vec![tile(1, "a", State::Promised)],
            0,
            vec![needs_tile(7, "p", State::Requested, need)],
        );
        let word = need_word(need);
        assert_has(
            &html,
            &format!("<a href=\"/levels/7\">p</a><span class=\"state\">{word}</span>"),
        );
        assert_lacks(&html, "requested");
    });
}

#[test]
fn the_state_of_an_ended_tile_with_a_need_is_the_word_of_the_need() {
    let html = levels_at(
        vec![tile(1, "a", State::Promised)],
        0,
        vec![needs_tile(7, "p", State::Lapsed, Need::Accept)],
    );
    assert_has(
        &html,
        "<li class=\"tile ended needs\"><a href=\"/levels/7\">p</a><span class=\"state\">accept?</span>",
    );
    assert_lacks(&html, "lapsed");
}

#[test]
fn the_state_word_of_a_tile_with_a_need_is_the_note_word_of_the_aside() {
    NEEDS.into_iter().for_each(|need| {
        let lines = vec![line(1, "a", Note::Need(need))];
        let aside = levels_with_aside(lines, 0, Vec::new(), 0);
        let word = need_word(need);
        assert_has(&aside, &format!("<span>{word}</span>"));
        let html = page(&levels_one(needs_tile(1, "a", State::Promised, need)));
        assert_has(&html, &format!("<span class=\"state\">{word}</span>"));
    });
}

#[test]
fn a_tile_without_a_need_keeps_the_words_of_its_state_beside_tiles_with_one() {
    let html = levels_at(
        vec![
            tile(1, "a", State::ReportedDone),
            needs_tile(2, "b", State::ReportedDone, Need::Accept),
        ],
        0,
        vec![tile(7, "p", State::Countered)],
    );
    assert_has(
        &html,
        "<a href=\"/levels/1\" aria-current=\"true\">a</a><span class=\"state\">reported done</span>",
    );
    assert_has(
        &html,
        "<a href=\"/levels/2\">b</a><span class=\"state\">accept?</span>",
    );
    assert_has(
        &html,
        "<a href=\"/levels/7\">p</a><span class=\"state\">countered</span>",
    );
}

#[test]
fn who_with_no_parts_is_the_doer() {
    let mut t = tile(1, "a", State::Promised);
    t.doer = "opus".to_string();
    assert_has(&page(&levels_one(t)), "<span class=\"who\">opus</span>");
}

#[test]
fn who_with_one_part_adds_one_part() {
    let mut t = tile(1, "a", State::Promised);
    t.doer = "opus".to_string();
    t.parts = 1;
    assert_has(
        &page(&levels_one(t)),
        "<span class=\"who\">opus \u{b7} 1 part</span>",
    );
}

#[test]
fn who_with_more_parts_adds_the_count_and_parts() {
    let mut t = tile(1, "a", State::Promised);
    t.doer = "opus".to_string();
    t.parts = 12;
    assert_has(
        &page(&levels_one(t)),
        "<span class=\"who\">opus \u{b7} 12 parts</span>",
    );
    let mut t = tile(1, "a", State::Promised);
    t.parts = 2;
    assert_has(
        &page(&levels_one(t)),
        "<span class=\"who\">you \u{b7} 2 parts</span>",
    );
}

#[test]
fn the_what_and_doer_of_a_tile_are_escaped() {
    let mut t = tile(1, RAW, State::Promised);
    t.doer = RAW.to_string();
    t.parts = 2;
    let mut p = tile(2, RAW, State::Promised);
    p.doer = RAW.to_string();
    let html = levels_html(Vec::new(), vec![t], 0, vec![p]);
    assert_has(&html, &format!(">{ESC}</a><span class=\"state\">"));
    assert_has(
        &html,
        &format!("<span class=\"who\">{ESC} \u{b7} 2 parts</span>"),
    );
    assert_has(&html, &format!("<span class=\"who\">{ESC}</span>"));
    assert_lacks(&html, "<i>");
}

// ---- the aside ----

fn pass_with_aside(
    then: Vec<Line>,
    then_more: usize,
    working: Vec<Line>,
    working_more: usize,
) -> String {
    let mut s = pass_one(card(1, "a", Need::Answer));
    s.then = then;
    s.then_more = then_more;
    s.working = working;
    s.working_more = working_more;
    page(&s)
}

fn levels_with_aside(
    then: Vec<Line>,
    then_more: usize,
    working: Vec<Line>,
    working_more: usize,
) -> String {
    let mut s = levels_one(tile(1, "a", State::Promised));
    s.then = then;
    s.then_more = then_more;
    s.working = working;
    s.working_more = working_more;
    page(&s)
}

#[test]
fn the_pass_with_a_then_line_has_the_then_section_headed_then() {
    let html = pass_with_aside(
        vec![line(3, "ask", Note::Need(Need::Answer))],
        0,
        Vec::new(),
        0,
    );
    assert_in_order(
        &html,
        &[
            "<aside>",
            "<section class=\"then\">",
            "<h2>Then</h2>",
            "<ol>",
            "<li><a href=\"/pass/3\">ask</a><span>answer</span></li>",
            "</ol>",
            "</section>",
            "</aside>",
        ],
    );
}

#[test]
fn the_pass_with_no_then_line_has_no_then_section() {
    let html = pass_with_aside(Vec::new(), 0, vec![line(4, "w", Note::Waits)], 0);
    assert_lacks(&html, "class=\"then\"");
    assert_lacks(&html, "<h2>Then</h2>");
    assert_lacks(&html, "Nothing needs you");
}

#[test]
fn the_levels_with_a_then_line_have_the_section_headed_needs_you() {
    let html = levels_with_aside(
        vec![line(3, "ask", Note::Need(Need::Answer))],
        0,
        Vec::new(),
        0,
    );
    assert_in_order(
        &html,
        &[
            "<section class=\"then\">",
            "<h2>Needs you</h2>",
            "<li><a href=\"/pass/3\">ask</a><span>answer</span></li>",
            "</section>",
        ],
    );
    assert_lacks(&html, "Nothing needs you");
}

#[test]
fn the_levels_with_no_then_line_say_nothing_needs_you() {
    let html = levels_with_aside(Vec::new(), 0, Vec::new(), 0);
    assert_has(
        &html,
        "<section class=\"then\"><h2>Nothing needs you</h2></section>",
    );
    assert_lacks(&html, "<h2>Needs you</h2>");
}

#[test]
fn a_then_line_links_to_the_pass_in_both_views() {
    let lines = vec![
        line(3, "x", Note::Need(Need::Answer)),
        line(9, "y", Note::Need(Need::Counter)),
    ];
    [
        pass_with_aside(lines.clone(), 0, Vec::new(), 0),
        levels_with_aside(lines.clone(), 0, Vec::new(), 0),
    ]
    .into_iter()
    .for_each(|html| {
        assert_in_order(
            &html,
            &["<a href=\"/pass/3\">x</a>", "<a href=\"/pass/9\">y</a>"],
        );
        assert_eq!(count(&html, "<li><a href=\"/pass/"), 2);
    });
}

#[test]
fn a_working_line_links_to_the_levels_in_both_views() {
    let lines = vec![line(4, "x", Note::Waits), line(6, "y", Note::Waits)];
    [
        pass_with_aside(Vec::new(), 0, lines.clone(), 0),
        levels_with_aside(Vec::new(), 0, lines.clone(), 0),
    ]
    .into_iter()
    .for_each(|html| {
        assert_in_order(
            &html,
            &[
                "<section class=\"working\">",
                "<h2>Working</h2>",
                "<ol>",
                "<li><a href=\"/levels/4\">x</a><span>waits</span></li>",
                "<li><a href=\"/levels/6\">y</a><span>waits</span></li>",
                "</ol>",
                "</section>",
            ],
        );
    });
}

#[test]
fn no_working_line_means_no_working_section() {
    assert_lacks(
        &pass_with_aside(vec![line(3, "x", Note::Waits)], 0, Vec::new(), 0),
        "class=\"working\"",
    );
    assert_lacks(
        &levels_with_aside(Vec::new(), 0, Vec::new(), 0),
        "class=\"working\"",
    );
}

#[test]
fn the_then_section_comes_before_the_working_section() {
    let html = pass_with_aside(
        vec![line(3, "x", Note::Waits)],
        0,
        vec![line(4, "y", Note::Waits)],
        0,
    );
    assert_in_order(
        &html,
        &["<section class=\"then\">", "<section class=\"working\">"],
    );
}

#[test]
fn each_note_has_its_word() {
    let html = pass_with_aside(
        vec![
            line(1, "a", Note::Need(Need::Answer)),
            line(2, "b", Note::Need(Need::Accept)),
            line(3, "c", Note::Need(Need::Counter)),
        ],
        0,
        vec![
            line(4, "d", Note::Doer("opus".to_string())),
            line(5, "e", Note::Waits),
        ],
        0,
    );
    assert_has(&html, "<a href=\"/pass/1\">a</a><span>answer</span>");
    assert_has(&html, "<a href=\"/pass/2\">b</a><span>accept?</span>");
    assert_has(&html, "<a href=\"/pass/3\">c</a><span>counter</span>");
    assert_has(&html, "<a href=\"/levels/4\">d</a><span>opus</span>");
    assert_has(&html, "<a href=\"/levels/5\">e</a><span>waits</span>");
}

#[test]
fn the_lines_of_the_aside_are_escaped() {
    [
        pass_with_aside(
            vec![line(1, RAW, Note::Need(Need::Answer))],
            0,
            vec![line(2, RAW, Note::Doer(RAW.to_string()))],
            0,
        ),
        levels_with_aside(
            vec![line(1, RAW, Note::Need(Need::Answer))],
            0,
            vec![line(2, RAW, Note::Doer(RAW.to_string()))],
            0,
        ),
    ]
    .into_iter()
    .for_each(|html| {
        assert_has(&html, &format!("<a href=\"/pass/1\">{ESC}</a>"));
        assert_has(
            &html,
            &format!("<a href=\"/levels/2\">{ESC}</a><span>{ESC}</span>"),
        );
        assert_lacks(&html, "<i>");
    });
}

#[test]
fn the_more_line_of_then_says_how_many() {
    let html = pass_with_aside(
        vec![line(1, "a", Note::Waits)],
        2,
        vec![line(2, "b", Note::Waits)],
        0,
    );
    assert_in_order(
        &html,
        &[
            "<section class=\"then\">",
            "<p class=\"more\">2 more</p>",
            "<section class=\"working\">",
        ],
    );
    assert_eq!(count(&html, "class=\"more\""), 1);
}

#[test]
fn the_more_line_of_then_says_one_more() {
    let html = pass_with_aside(vec![line(1, "a", Note::Waits)], 1, Vec::new(), 0);
    assert_has(&html, "<p class=\"more\">1 more</p>");
}

#[test]
fn the_more_line_of_working_says_how_many() {
    let html = pass_with_aside(
        vec![line(1, "a", Note::Waits)],
        0,
        vec![line(2, "b", Note::Waits)],
        3,
    );
    assert_in_order(
        &html,
        &[
            "<section class=\"working\">",
            "<li><a href=\"/levels/2\">b</a>",
            "<p class=\"more\">3 more</p>",
            "</section>",
        ],
    );
    assert_eq!(count(&html, "class=\"more\""), 1);
}

#[test]
fn both_more_lines_stand_each_in_its_own_section() {
    let html = levels_with_aside(
        vec![line(1, "a", Note::Need(Need::Answer))],
        4,
        vec![line(2, "b", Note::Waits)],
        5,
    );
    assert_in_order(
        &html,
        &[
            "<section class=\"then\">",
            "<p class=\"more\">4 more</p>",
            "<section class=\"working\">",
            "<p class=\"more\">5 more</p>",
            "</aside>",
        ],
    );
}

#[test]
fn a_count_of_nothing_leaves_no_more_line() {
    [
        pass_with_aside(
            vec![line(1, "a", Note::Waits)],
            0,
            vec![line(2, "b", Note::Waits)],
            0,
        ),
        levels_with_aside(
            vec![line(1, "a", Note::Waits)],
            0,
            vec![line(2, "b", Note::Waits)],
            0,
        ),
    ]
    .into_iter()
    .for_each(|html| {
        assert_lacks(&html, "class=\"more\"");
    });
}

#[test]
fn the_aside_stands_after_the_main_view() {
    let html = pass_with_aside(vec![line(1, "a", Note::Waits)], 0, Vec::new(), 0);
    assert_in_order(&html, &["</main>", "<aside>", "</aside>", "</body>"]);
}

// ---- the nav ----

fn nav_screen(moves: Moves) -> String {
    let mut s = pass_one(card(5, "a", Need::Answer));
    s.moves = moves;
    page(&s)
}

fn write_move(label: &'static str, decision: Decision, then: At) -> Option<Move> {
    mv(
        label,
        Step::Write {
            task: id(5),
            decision,
            then,
        },
    )
}

#[test]
fn no_move_means_no_nav() {
    assert_lacks(&nav_screen(Moves::default()), "<nav");
    assert_lacks(&page(&levels_one(tile(1, "a", State::Promised))), "</nav>");
}

#[test]
fn a_go_move_is_a_link_to_its_place() {
    let html = nav_screen(Moves {
        up: go(
            "Up",
            At::Pass {
                task: id(7),
                pending: None,
            },
        ),
        ..Moves::default()
    });
    assert_has(&html, "<a class=\"up\" href=\"/pass/7\">Up</a>");
}

#[test]
fn a_go_move_names_its_direction() {
    let place = At::Levels { task: id(7) };
    [
        (
            "up",
            Moves {
                up: go("L", place),
                ..Moves::default()
            },
        ),
        (
            "left",
            Moves {
                left: go("L", place),
                ..Moves::default()
            },
        ),
        (
            "down",
            Moves {
                down: go("L", place),
                ..Moves::default()
            },
        ),
        (
            "right",
            Moves {
                right: go("L", place),
                ..Moves::default()
            },
        ),
    ]
    .into_iter()
    .for_each(|(dir, moves)| {
        let html = nav_screen(moves);
        assert_has(
            &html,
            &format!("<a class=\"{dir}\" href=\"/levels/7\">L</a>"),
        );
        assert_eq!(count(&html, "<a class=\""), 1);
    });
}

#[test]
fn a_go_move_to_the_start_links_to_slash() {
    let html = nav_screen(Moves {
        down: go("Home", At::Start),
        ..Moves::default()
    });
    assert_has(&html, "<a class=\"down\" href=\"/\">Home</a>");
}

#[test]
fn a_go_move_to_a_pending_pass_links_to_its_path() {
    let html = nav_screen(Moves {
        down: go(
            "Back",
            At::Pass {
                task: id(7),
                pending: Some(Decision::Yes),
            },
        ),
        right: go(
            "Other",
            At::Pass {
                task: id(8),
                pending: Some(Decision::No),
            },
        ),
        ..Moves::default()
    });
    assert_has(&html, "<a class=\"down\" href=\"/pass/7/yes\">Back</a>");
    assert_has(&html, "<a class=\"right\" href=\"/pass/8/no\">Other</a>");
}

#[test]
fn a_write_move_is_a_form_that_posts_the_yes() {
    let html = nav_screen(Moves {
        left: write_move(
            "Accept",
            Decision::Yes,
            At::Pass {
                task: id(7),
                pending: None,
            },
        ),
        ..Moves::default()
    });
    assert_has(
        &html,
        "<form class=\"left\" method=\"post\" action=\"/pass/5/yes?then=/pass/7\"><button>Accept</button></form>",
    );
}

#[test]
fn a_write_move_with_no_posts_the_no() {
    let html = nav_screen(Moves {
        right: write_move("Refine", Decision::No, At::Levels { task: id(9) }),
        ..Moves::default()
    });
    assert_has(
        &html,
        "<form class=\"right\" method=\"post\" action=\"/pass/5/no?then=/levels/9\"><button>Refine</button></form>",
    );
}

#[test]
fn a_write_move_carries_the_next_place_even_when_it_is_the_start() {
    let html = nav_screen(Moves {
        up: write_move("Done", Decision::Yes, At::Start),
        ..Moves::default()
    });
    assert_has(
        &html,
        "<form class=\"up\" method=\"post\" action=\"/pass/5/yes?then=/\"><button>Done</button></form>",
    );
}

#[test]
fn the_nav_stands_after_the_aside_inside_the_body() {
    let mut s = pass_one(card(5, "a", Need::Answer));
    s.then = vec![line(1, "x", Note::Waits)];
    s.moves.up = go("Up", At::Start);
    assert_in_order(
        &page(&s),
        &["</aside>", "<nav>", "<a class=\"up\"", "</nav>", "</body>"],
    );
}

#[test]
fn the_moves_stand_in_the_order_up_left_down_right_send() {
    let place = At::Levels { task: id(7) };
    let html = nav_screen(Moves {
        send: go("S", place),
        right: go("R", place),
        down: go("D", place),
        left: go("L", place),
        up: go("U", place),
    });
    assert_in_order(
        &html,
        &[
            "<nav>",
            "<a class=\"up\"",
            "<a class=\"left\"",
            "<a class=\"down\"",
            "<a class=\"right\"",
            "<a class=\"send\"",
            "</nav>",
        ],
    );
}

#[test]
fn a_write_move_and_a_go_move_keep_the_order_of_their_directions() {
    let html = nav_screen(Moves {
        up: go("U", At::Start),
        left: write_move("L", Decision::Yes, At::Start),
        down: go("D", At::Start),
        right: write_move("R", Decision::No, At::Start),
        send: write_move("S", Decision::Answer, At::Start),
    });
    assert_in_order(
        &html,
        &[
            "<a class=\"up\" href=\"/\">U</a>",
            "<form class=\"left\"",
            "<a class=\"down\" href=\"/\">D</a>",
            "<form class=\"right\"",
            "<form class=\"send\"",
        ],
    );
}

#[test]
fn a_move_that_is_none_leaves_out_only_its_element() {
    let html = nav_screen(Moves {
        up: go("U", At::Start),
        left: None,
        down: None,
        right: go("R", At::Start),
        send: None,
    });
    assert_eq!(count(&html, "<nav>"), 1);
    assert_has(&html, "<a class=\"up\"");
    assert_has(&html, "<a class=\"right\"");
    assert_lacks(&html, "class=\"left\"");
    assert_lacks(&html, "class=\"down\"");
    assert_lacks(&html, "class=\"send\"");
}

#[test]
fn a_write_move_with_an_answer_is_a_form_that_posts_the_answer() {
    let html = nav_screen(Moves {
        send: write_move("Send", Decision::Answer, At::Start),
        ..Moves::default()
    });
    assert_has(
        &html,
        "<form class=\"send\" method=\"post\" action=\"/pass/5/answer?then=/\"><button>Send</button></form>",
    );
}

#[test]
fn a_send_form_carries_the_next_place_it_is_given() {
    let html = nav_screen(Moves {
        send: write_move("Send", Decision::Answer, At::Levels { task: id(9) }),
        ..Moves::default()
    });
    assert_has(
        &html,
        "<form class=\"send\" method=\"post\" action=\"/pass/5/answer?then=/levels/9\"><button>Send</button></form>",
    );
}

#[test]
fn a_go_move_may_have_the_direction_send() {
    let html = nav_screen(Moves {
        send: go("Out", At::Levels { task: id(7) }),
        ..Moves::default()
    });
    assert_has(&html, "<a class=\"send\" href=\"/levels/7\">Out</a>");
    assert_eq!(count(&html, "<a class=\""), 1);
}

#[test]
fn the_send_move_alone_makes_the_nav() {
    let html = nav_screen(Moves {
        send: write_move("Send", Decision::Answer, At::Start),
        ..Moves::default()
    });
    assert_in_order(&html, &["<nav>", "<form class=\"send\"", "</nav>"]);
    assert_eq!(count(&html, "<form class="), 1);
}

#[test]
fn the_send_form_stands_after_the_other_moves() {
    let html = nav_screen(Moves {
        up: go("U", At::Start),
        down: go("D", At::Start),
        send: write_move("Send", Decision::Answer, At::Start),
        ..Moves::default()
    });
    assert_in_order(
        &html,
        &[
            "<a class=\"up\"",
            "<a class=\"down\"",
            "<form class=\"send\"",
            "</nav>",
        ],
    );
}

// ---- escaping everywhere ----

#[test]
fn text_from_a_task_never_stands_raw_in_a_full_screen() {
    let mut c = card(1, RAW, Need::Accept);
    c.doer = RAW.to_string();
    c.detail = Some(RAW.to_string());
    c.path = vec![RAW.to_string()];
    c.waiters = vec![RAW.to_string()];
    let mut s = pass_of(vec![c], 0, None);
    s.then = vec![line(2, RAW, Note::Doer(RAW.to_string()))];
    s.working = vec![line(3, RAW, Note::Doer(RAW.to_string()))];
    let html = page(&s);
    assert_lacks(&html, "<i>");
    assert_lacks(&html, "&\"");
    assert_lacks(&html, "'z");
    assert_has(&html, ESC);
}

// ---- the notice ----

#[test]
fn the_notice_has_the_lines_of_the_head_with_thread_flow_as_its_title() {
    let html = notice("trouble");
    assert_in_order(
        &html,
        &[
            "<!doctype html>",
            "<html lang=\"en\">",
            "<head>",
            "<meta charset=\"utf-8\">",
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">",
            "<title>thread-flow-cli</title>",
            "<link rel=\"stylesheet\" href=\"/page.css\">",
            "<script src=\"/page.js\" defer></script>",
            "</head>",
        ],
    );
    assert!(html.starts_with("<!doctype html>"), "{html}");
}

#[test]
fn the_notice_body_says_the_text_with_a_next_link() {
    let html = notice("trouble");
    assert_in_order(
        &html,
        &[
            "</head>",
            "<body class=\"notice\">",
            "<main><p class=\"notice\">trouble</p></main>",
            "<nav><a class=\"down\" href=\"/\">Next</a></nav>",
            "</body>",
            "</html>",
        ],
    );
    assert!(html.trim_end().ends_with("</html>"), "{html}");
}

#[test]
fn the_notice_text_is_escaped() {
    let html = notice(RAW);
    assert_has(&html, &format!("<p class=\"notice\">{ESC}</p>"));
    assert_lacks(&html, "<i>");
}

#[test]
fn the_notice_has_no_aside() {
    assert_lacks(&notice("x"), "<aside");
}
