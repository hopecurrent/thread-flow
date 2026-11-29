// SPDX-License-Identifier: LicenseRef-Proprietary
//! The page: what the screen shows, written as one HTML page, and the
//! address of each place. The page only
//! draws; `src/screen.rs` decides what is on it.

use crate::screen::{At, Card, Decision, Line, Main, Move, Moves, Note, Screen, Step, Tile};
use thread_flow_domain::commitment::State;
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::needs::Need;

/// The page's style sheet, served beside the page.
pub const STYLE: &str = include_str!("page/page.css");

/// The page's script, served beside the page.
pub const SCRIPT: &str = include_str!("page/page.js");

/// The address of a place, as the path of a URL. `N` is the task's number
/// in decimal, with no sign and no leading zero.
///
/// | the place | the path |
/// |---|---|
/// | [`At::Start`] | `/` |
/// | the pass on task N, nothing pending | `/pass/N` |
/// | the pass on task N, `Yes` pending | `/pass/N/yes` |
/// | the pass on task N, `No` pending | `/pass/N/no` |
/// | the pass on task N, `Answer` pending | `/pass/N/answer` |
/// | the levels on task N | `/levels/N` |
#[must_use]
pub fn path(at: At) -> String {
    match at {
        At::Start => "/".to_string(),
        At::Pass { task, pending } => {
            let n = task.number();
            match pending {
                None => format!("/pass/{n}"),
                Some(Decision::Yes) => format!("/pass/{n}/yes"),
                Some(Decision::No) => format!("/pass/{n}/no"),
                Some(Decision::Answer) => format!("/pass/{n}/answer"),
            }
        }
        At::Levels { task } => format!("/levels/{}", task.number()),
    }
}

/// The place a path names: `Some(place)` exactly when [`path`] of that
/// place is this text, and `None` for any other text. A number too large
/// for a `u64`, a leading zero, a sign, a space, a trailing slash, and a
/// query all make it `None`.
#[must_use]
pub fn at(path: &str) -> Option<At> {
    if path == "/" {
        return Some(At::Start);
    }
    if let Some(digits) = path.strip_prefix("/levels/") {
        return Some(At::Levels {
            task: TaskId::numbered(number(digits)?),
        });
    }
    let rest = path.strip_prefix("/pass/")?;
    let (digits, pending) = match rest.split_once('/') {
        None => (rest, None),
        Some((digits, "yes")) => (digits, Some(Decision::Yes)),
        Some((digits, "no")) => (digits, Some(Decision::No)),
        Some((digits, "answer")) => (digits, Some(Decision::Answer)),
        Some(_) => return None,
    };
    Some(At::Pass {
        task: TaskId::numbered(number(digits)?),
        pending,
    })
}

/// Text made safe to stand inside HTML, as text or inside an attribute in
/// double quotes: `&` becomes `&amp;`, `<` becomes `&lt;`, `>` becomes
/// `&gt;`, `"` becomes `&quot;`, and `'` becomes `&#39;`. Nothing else
/// changes.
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

/// The page for a screen, as one HTML document.
///
/// Every piece of text that comes from a task goes through [`escape`]: a
/// what, a doer, a detail, and each name in a path or among the waiters.
/// A move's label goes in as it stands.
///
/// The page trusts the screen, and never panics on one that
/// [`crate::screen::screen`] would not give. A `current` that is no place
/// in its list marks no card and no tile, and the title is then
/// `thread-flow`. A pending `Yes` or `No` changes `OWES` and adds
/// `data-pending` whatever the card's need; a pending `Answer` changes
/// neither. A `more` line stands only in a section that
/// has lines.
/// The page has the lines below, in this order. Each element stands exactly
/// as written, with no space added inside a tag or inside its text; between
/// elements, line breaks and spaces are free.
///
/// ```text
/// <!doctype html>
/// <html lang="en">
/// <head>
/// <meta charset="utf-8">
/// <meta name="viewport" content="width=device-width, initial-scale=1">
/// <title>TITLE</title>
/// <link rel="stylesheet" href="/page.css">
/// <script src="/page.js" defer></script>
/// </head>
/// <body class="VIEW">
/// MAIN
/// ASIDE
/// NAV
/// </body>
/// </html>
/// ```
///
/// `VIEW` is `pass`, `levels`, or `empty`, by the kind of
/// [`Screen::main`]. `TITLE` is the what of the task the person is on, and
/// `thread-flow` in the empty view.
///
/// # MAIN in the empty view
///
/// ```text
/// <main><p class="empty">No tasks yet</p></main>
/// ```
///
/// # MAIN in the pass
///
/// `<main>`, one `article` for each card in order, `</main>`. A card:
///
/// ```text
/// <article class="card" data-need="NEED">
/// <p class="path">A › B</p>
/// <h1><a href="/pass/5">WHAT</a></h1>
/// <p class="owes">OWES</p>
/// <p class="detail">DETAIL</p>
/// <p class="waiters">WAITERS</p>
/// </article>
/// ```
///
/// - `NEED` is `answer`, `accept`, or `counter`.
/// - The current card has `class="card current"`, and its link carries
///   `aria-current="true"` after the `href`:
///   `<a href="/levels/5" aria-current="true">`. When `Yes` or `No` is pending,
///   the current card's `article` also carries `data-pending="yes"` or
///   `data-pending="no"` after `data-need`.
/// - The `path` line holds the card's path, its names joined by ` › `
///   (a space, U+203A, a space). A card with an empty path has no such
///   line.
/// - The link of a card that is not current goes to the pass on the
///   card's task with nothing pending. The current card's link goes to the
///   levels on its task, whatever is pending: Enter on it opens the task
///   among its parts.
/// - `OWES` is `A question for you.` for an answer;
///   `Reported done by DOER. Accept?` for an accept; and
///   `DOER offers other terms. Accept?` for a counter. On the current card
///   with `Yes` pending it is `Accepted.`, and with `No` pending
///   `To refine.` With `Answer` pending it is as with nothing pending.
/// - The `detail` line is there only when the card has a detail.
/// - The `waiters` line is there only when the card has waiters:
///   `1 task waits on this: A.` for one, and
///   `3 tasks wait on this: A, B, C.` for more, the names joined by a
///   comma and a space.
/// - With `No` pending, the current card also holds the box for the
///   person's words, and after it a line that names its two keys. The two
///   stand after the `detail` line, or after the `owes` line when the card
///   has no detail, and before the `waiters` line. No other card has them, and
///   the current card has them with no other pending answer.
///
/// The box and its line, each exactly as written:
///
/// ```text
/// <textarea name="words" maxlength="1000" rows="3" placeholder="What is not right, or what is missing?" aria-label="What is not right, or what is missing?"></textarea>
/// <p class="keys">Enter sends. Esc takes back.</p>
/// ```
///
/// The current card of a question, which is a card whose need is the
/// answer, holds a box for the answer at the same place. It holds it with
/// nothing pending and with `Answer` pending. With `No` pending the box is the
/// one for a refinement, whatever the need, and with `Yes` pending the card has no
/// box. The box for the answer and its line, each exactly as written:
///
/// ```text
/// <textarea name="words" maxlength="1000" rows="3" placeholder="Your answer" aria-label="Your answer"></textarea>
/// <p class="keys">Enter sends. Esc clears.</p>
/// ```
///
/// # MAIN in the levels
///
/// ```text
/// <main>
/// <p class="path">A › B</p>
/// <ol class="list">
/// <li class="tile"><a href="/levels/3">WHAT</a><span class="state">STATE</span><span class="who">WHO</span></li>
/// </ol>
/// <ol class="parts">
/// <li class="tile"><a href="/levels/7">WHAT</a><span class="state">STATE</span><span class="who">WHO</span></li>
/// </ol>
/// <p class="keys">Esc goes back.</p>
/// </main>
/// ```
///
/// - The `keys` line stands last in `main`, always, exactly as written.
/// - The `path` line is as in a card, and absent when the path is empty.
/// - `list` has one `li` for each tile of the list, and `parts` one for
///   each of the parts. With no parts there is no `<ol class="parts">`.
/// - A tile's class is `tile`, then ` ended` when its state has ended
///   ([`thread_flow_domain::commitment::State::is_ended`]), then ` needs` when the tile
///   has a need: `tile`, `tile ended`, `tile needs`, or `tile ended needs`.
/// - A tile's link goes to the levels on its task. The link of the tile
///   the person is on, in `list`, carries `aria-current="true"` after the
///   `href`. When that tile, the one the person is on, has a need, its
///   link goes to the pass on its task with nothing pending instead, so
///   that Enter on it takes the person to the task's card. No other tile's
///   link changes.
/// - `STATE` is `requested`, `countered`, `promised`, `reported done`,
///   `accepted`, `declined`, `withdrawn`, `released`, or `lapsed`: the
///   words of the state's `Debug` form, in lower case, with a space before
///   each word after the first. The page works them out from that form
///   and keeps no list of its own. For a tile that has a need, in `list`
///   or in `parts`, `STATE` is the need's word instead, as `NOTE` has it
///   in the list at the side: `answer`, `accept?`, or `counter`.
/// - `WHO` is the doer; a tile with parts adds ` · 1 part` or
///   ` · N parts` (a space, U+00B7, a space).
///
/// # ASIDE
///
/// The empty view has no `aside`. In the other views:
///
/// ```text
/// <aside>
/// <section class="then">
/// <h2>HEAD</h2>
/// <ol>
/// <li><a href="/pass/3">WHAT</a><span>NOTE</span></li>
/// </ol>
/// <p class="more">2 more</p>
/// </section>
/// <section class="working">
/// <h2>Working</h2>
/// <ol>
/// <li><a href="/levels/4">WHAT</a><span>NOTE</span></li>
/// </ol>
/// <p class="more">3 more</p>
/// </section>
/// </aside>
/// ```
///
/// - The `then` section has one `li` for each line of [`Screen::then`],
///   linked to the pass on its task with nothing pending. `HEAD` is `Then`
///   in the pass and `Needs you` in the levels. When `then` is empty, the
///   pass has no `then` section, and the levels have
///   `<section class="then"><h2>Nothing needs you</h2></section>`.
/// - The `working` section has one `li` for each line of
///   [`Screen::working`], linked to the levels on its task. With no such
///   line there is no `working` section.
/// - `NOTE` is `answer`, `accept?`, or `counter` for a need; the doer's
///   name for a doer; and `waits`.
/// - A `more` line is there only when its count is over 0: `1 more`,
///   `2 more`.
///
/// # NAV
///
/// One element for each move that [`Screen::moves`] has, in the order up,
/// left, down, right, send, inside `<nav>` and `</nav>`. With no move at
/// all there is no `nav`. `DIR` is `up`, `left`, `down`, `right`, or
/// `send`.
///
/// - A [`crate::screen::Step::Go`] is a link to its place:
///   `<a class="DIR" href="/pass/7">LABEL</a>`.
/// - A [`crate::screen::Step::Write`] is a form that posts to the pass on
///   its task with its answer pending, with the place to go to next as the
///   query:
///   `<form class="DIR" method="post" action="/pass/5/yes?then=/pass/7"><button>LABEL</button></form>`.
#[must_use]
pub fn page(screen: &Screen) -> String {
    let (view, main, aside_html) = match &screen.main {
        Main::Empty => (
            "empty",
            "<main><p class=\"empty\">No tasks yet</p></main>".to_string(),
            String::new(),
        ),
        Main::Pass {
            cards,
            current,
            pending,
        } => ("pass", pass_main(cards, *current, *pending), aside(screen)),
        Main::Levels {
            path: crumbs,
            list,
            current,
            parts,
        } => (
            "levels",
            levels_main(crumbs, list, *current, parts),
            aside(screen),
        ),
    };
    let body = format!(
        "<body class=\"{view}\">\n{main}\n{aside_html}\n{}\n",
        nav(&screen.moves)
    );
    document(&title(&screen.main), &body)
}

/// The title of the page: the what of the card or tile the person is on.
fn title(main: &Main) -> String {
    let what = match main {
        Main::Empty => None,
        Main::Pass { cards, current, .. } => cards.get(*current).map(|c| c.what.as_str()),
        Main::Levels { list, current, .. } => list.get(*current).map(|t| t.what.as_str()),
    };
    what.map_or_else(|| "thread-flow-cli".to_string(), escape)
}

/// The main element of the pass, with a card for each of its cards.
fn pass_main(cards: &[Card], current: usize, pending: Option<Decision>) -> String {
    let items: String = cards
        .iter()
        .enumerate()
        .map(|(i, c)| card_html(c, i == current, pending))
        .collect();
    format!("<main>{items}</main>")
}

/// One card of the pass. Only the current card takes the pending answer.
fn card_html(card: &Card, current: bool, pending: Option<Decision>) -> String {
    let pending = if current { pending } else { None };
    let class = if current { "card current" } else { "card" };
    let mark = match pending {
        Some(Decision::Yes) => " data-pending=\"yes\"",
        Some(Decision::No) => " data-pending=\"no\"",
        Some(Decision::Answer) | None => "",
    };
    let words = if current {
        words_box(card.need, pending)
    } else {
        String::new()
    };
    let open = format!(
        "<article class=\"{class}\" data-need=\"{}\"{mark}>",
        need_attr(card.need)
    );
    let to = if current {
        path(At::Levels { task: card.task })
    } else {
        path(At::Pass {
            task: card.task,
            pending: None,
        })
    };
    let anchor = link(&to, current, &escape(&card.what));
    format!(
        "{open}{}{}{}{}{}{}</article>",
        path_line(&card.path),
        tag("h1", "", &anchor),
        tag("p", " class=\"owes\"", &owes(card, pending)),
        detail_line(card.detail.as_deref()),
        words,
        waiters_line(&card.waiters),
    )
}

/// The box for the person's words and its keys line: the refinement's with
/// `No` pending, the answer's on a question with nothing or `Answer` pending,
/// else nothing.
fn words_box(need: Need, pending: Option<Decision>) -> String {
    match (pending, need) {
        (Some(Decision::No), _) => words_box_html(
            "What is not right, or what is missing?",
            "Enter sends. Esc takes back.",
        ),
        (Some(Decision::Yes), _) => String::new(),
        (_, Need::Answer) => words_box_html("Your answer", "Enter sends. Esc clears."),
        _ => String::new(),
    }
}

/// A box for words, with its prompt as placeholder and label, and its keys line.
fn words_box_html(prompt: &str, keys: &str) -> String {
    format!(
        "<textarea name=\"words\" maxlength=\"1000\" rows=\"3\" placeholder=\"{prompt}\" aria-label=\"{prompt}\"></textarea><p class=\"keys\">{keys}</p>"
    )
}

/// The text a card owes, or the word of a pending answer on the current card.
fn owes(card: &Card, pending: Option<Decision>) -> String {
    let doer = escape(&card.doer);
    match (pending, card.need) {
        (Some(Decision::Yes), _) => "Accepted.".to_string(),
        (Some(Decision::No), _) => "To refine.".to_string(),
        (_, Need::Answer) => "A question for you.".to_string(),
        (_, Need::Accept) => format!("Reported done by {doer}. Accept?"),
        (_, Need::Counter) => format!("{doer} offers other terms. Accept?"),
        (_, Need::Wait) => "Waiting on someone or something.".to_string(),
    }
}

/// The path line of a card or of the levels, or nothing for an empty path.
fn path_line(crumbs: &[String]) -> String {
    if crumbs.is_empty() {
        String::new()
    } else {
        tag("p", " class=\"path\"", &joined(crumbs, " \u{203a} "))
    }
}

/// The detail line of a card, when it has a detail.
fn detail_line(detail: Option<&str>) -> String {
    detail.map_or_else(String::new, |d| tag("p", " class=\"detail\"", &escape(d)))
}

/// The waiters line of a card, counted and joined.
fn waiters_line(names: &[String]) -> String {
    if names.is_empty() {
        return String::new();
    }
    let text = if names.len() == 1 {
        format!("1 task waits on this: {}.", joined(names, ", "))
    } else {
        format!(
            "{} tasks wait on this: {}.",
            names.len(),
            joined(names, ", ")
        )
    };
    tag("p", " class=\"waiters\"", &text)
}

/// The main element of the levels: the path, the list, and the parts.
fn levels_main(crumbs: &[String], list: &[Tile], current: usize, parts: &[Tile]) -> String {
    let mut out = format!("<main>{}", path_line(crumbs));
    out.push_str(&tile_list("list", list, Some(current)));
    if !parts.is_empty() {
        out.push_str(&tile_list("parts", parts, None));
    }
    out.push_str("<p class=\"keys\">Esc goes back.</p></main>");
    out
}

/// An ordered list of tiles, with the one at `marked` as the current one.
fn tile_list(class: &str, tiles: &[Tile], marked: Option<usize>) -> String {
    let items: String = tiles
        .iter()
        .enumerate()
        .map(|(i, t)| tile_html(t, marked == Some(i)))
        .collect();
    format!("<ol class=\"{class}\">{items}</ol>")
}

/// One tile of the levels.
fn tile_html(tile: &Tile, current: bool) -> String {
    let mut class = String::from("tile");
    if tile.state.is_ended() {
        class.push_str(" ended");
    }
    if tile.need.is_some() {
        class.push_str(" needs");
    }
    let doer = escape(&tile.doer);
    let who = match tile.parts {
        0 => doer,
        1 => format!("{doer} \u{b7} 1 part"),
        n => format!("{doer} \u{b7} {n} parts"),
    };
    // The current tile with a need goes to its pass; any other tile to its levels.
    let to = if current && tile.need.is_some() {
        path(At::Pass {
            task: tile.task,
            pending: None,
        })
    } else {
        path(At::Levels { task: tile.task })
    };
    let anchor = link(&to, current, &escape(&tile.what));
    format!(
        "<li class=\"{class}\">{anchor}<span class=\"state\">{}</span><span class=\"who\">{who}</span></li>",
        tile_state(tile)
    )
}

/// The word shown for a tile: the need's word when it has a need, else its state.
fn tile_state(tile: &Tile) -> String {
    match tile.need {
        Some(need) => need_note(need).to_string(),
        None => state_word(tile.state),
    }
}

/// The aside: the list of tasks that need the person, then the working ones.
fn aside(screen: &Screen) -> String {
    let pass = matches!(screen.main, Main::Pass { .. });
    let then = if !screen.then.is_empty() {
        let heading = if pass { "Then" } else { "Needs you" };
        section(
            "then",
            heading,
            &lines_html(&screen.then, true),
            screen.then_more,
        )
    } else if pass {
        String::new()
    } else {
        "<section class=\"then\"><h2>Nothing needs you</h2></section>".to_string()
    };
    let working = if screen.working.is_empty() {
        String::new()
    } else {
        section(
            "working",
            "Working",
            &lines_html(&screen.working, false),
            screen.working_more,
        )
    };
    format!("<aside>{then}{working}</aside>")
}

/// A section of the aside: a heading, its items, and a count of the rest.
fn section(class: &str, heading: &str, items: &str, more: usize) -> String {
    let more = if more == 0 {
        String::new()
    } else {
        tag("p", " class=\"more\"", &format!("{more} more"))
    };
    format!("<section class=\"{class}\"><h2>{heading}</h2><ol>{items}</ol>{more}</section>")
}

/// The items of a list at the side. Each links to its pass when `to_pass`,
/// else to its levels.
fn lines_html(lines: &[Line], to_pass: bool) -> String {
    lines
        .iter()
        .map(|l| {
            let place = if to_pass {
                At::Pass {
                    task: l.task,
                    pending: None,
                }
            } else {
                At::Levels { task: l.task }
            };
            let anchor = link(&path(place), false, &escape(&l.what));
            format!("<li>{anchor}<span>{}</span></li>", note_text(&l.note))
        })
        .collect()
}

/// The word beside a line of the list at the side.
fn note_text(note: &Note) -> String {
    match note {
        Note::Need(need) => need_note(*need).to_string(),
        Note::Doer(doer) => escape(doer),
        Note::Waits => "waits".to_string(),
    }
}

/// The nav element with the moves that exist, in the order up, left, down,
/// right, send; nothing when there is no move.
fn nav(moves: &Moves) -> String {
    let items: String = [
        ("up", moves.up),
        ("left", moves.left),
        ("down", moves.down),
        ("right", moves.right),
        ("send", moves.send),
    ]
    .into_iter()
    .filter_map(|(dir, m)| m.map(|m| move_html(dir, m)))
    .collect();
    if items.is_empty() {
        String::new()
    } else {
        format!("<nav>{items}</nav>")
    }
}

/// One move: a link for a go, a form that posts the answer for a write.
fn move_html(dir: &str, m: Move) -> String {
    match m.step {
        Step::Go(place) => format!(
            "<a class=\"{dir}\" href=\"{}\">{}</a>",
            path(place),
            m.label
        ),
        Step::Write {
            task,
            decision,
            then,
        } => format!(
            "<form class=\"{dir}\" method=\"post\" action=\"{}?then={}\"><button>{}</button></form>",
            path(At::Pass {
                task,
                pending: Some(decision),
            }),
            path(then),
            m.label
        ),
    }
}

/// The attribute word of a need, as `data-need` has it.
fn need_attr(need: Need) -> &'static str {
    match need {
        Need::Answer => "answer",
        Need::Accept => "accept",
        Need::Counter => "counter",
        Need::Wait => "wait",
    }
}

/// The word of a need beside a line of the list at the side.
fn need_note(need: Need) -> &'static str {
    match need {
        Need::Answer => "answer",
        Need::Accept => "accept?",
        Need::Counter => "counter",
        Need::Wait => "waiting",
    }
}

/// The word shown for a state: its `Debug` form in lower case, with a space
/// before each capital after the first.
fn state_word(state: State) -> String {
    let mut out = String::new();
    for (i, c) in format!("{state:?}").chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push(' ');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// An address part of a link: `<a href>` with `aria-current` when current.
fn link(href: &str, current: bool, text: &str) -> String {
    let aria = if current {
        " aria-current=\"true\""
    } else {
        ""
    };
    format!("<a href=\"{href}\"{aria}>{text}</a>")
}

/// An element with its attributes (each with a leading space) and content.
fn tag(name: &str, attrs: &str, inner: &str) -> String {
    format!("<{name}{attrs}>{inner}</{name}>")
}

/// The escaped names, joined by `sep`.
fn joined(names: &[String], sep: &str) -> String {
    names
        .iter()
        .map(|n| escape(n))
        .collect::<Vec<_>>()
        .join(sep)
}

/// The head of the page, from the doctype to `</head>`, with its title.
fn head(title: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n\
         <meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title}</title>\n\
         <link rel=\"stylesheet\" href=\"/page.css\">\n\
         <script src=\"/page.js\" defer></script>\n\
         </head>\n"
    )
}

/// A whole document: the head, the body given, and the closing lines.
fn document(title: &str, body: &str) -> String {
    format!("{}{body}</body>\n</html>\n", head(title))
}

/// The number a part of a path names: `None` for a text that is not a number
/// in ASCII decimal with no sign and no leading zero, or too large for a
/// `u64`.
fn number(text: &str) -> Option<u64> {
    let digits = text.bytes().all(|b| b.is_ascii_digit());
    if text.is_empty() || !digits || (text.len() > 1 && text.starts_with('0')) {
        return None;
    }
    text.parse().ok()
}

/// A page that says one thing, for when the screen cannot show the tasks.
/// It has the same lines as [`page`] down to `</head>`, with `thread-flow`
/// as its title, and then this body, with `TEXT` through [`escape`]:
///
/// ```text
/// <body class="notice">
/// <main><p class="notice">TEXT</p></main>
/// <nav><a class="down" href="/">Next</a></nav>
/// </body>
/// </html>
/// ```
#[must_use]
pub fn notice(text: &str) -> String {
    let body = format!(
        "<body class=\"notice\">\n<main><p class=\"notice\">{}</p></main>\n<nav><a class=\"down\" href=\"/\">Next</a></nav>\n",
        escape(text)
    );
    document("thread-flow-cli", &body)
}
