// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The instruction builder (`src/context.rs`, `C-rules-in-instructions`): the
//! system prompt, a run's first message cut from the graph, and the context
//! for one request with old tool results left out.

mod common;

use common::{
    Seeded, added, by, character, finished, part_of, promised, reported, tool_result, user_message,
    waits,
};
use serde_json::{Value, json};
use thread_flow_domain::commitment::{Move, Party};
use thread_flow_domain::entry::{Change, Entry, Writer, replay};
use thread_flow_domain::graph::{Graph, TaskId};
use thread_flow_domain::task::{Doer, Needs};
use thread_flow_service::context::{
    BLOCK_SHARE, BYTES_PER_TOKEN, Block, CONTEXT_BYTES, KEPT_LAST, LEFT_OUT, NEWEST_TURN_FLOOR,
    PASSAGE_CEILING_TOKENS, RULES, Shares, TOOL_RESULT_LINES, before_request,
    before_request_tokens, budget, prompt, shares, system,
};

fn graph(entries: &[Entry]) -> Graph {
    replay(entries).expect("the test's entries apply")
}

fn prompt_of(entries: &[Entry], task: u64) -> String {
    prompt(&graph(entries), TaskId::numbered(task), &[])
}

fn size(messages: &[Value]) -> usize {
    messages.iter().map(|m| m.to_string().len()).sum()
}

fn left_out() -> Value {
    json!([{ "type": "text", "text": LEFT_OUT }])
}

fn is_left_out(message: &Value) -> bool {
    message["content"] == left_out()
}

/// The messages with every tool result that may be cut left out.
fn all_left_out(messages: &[Value]) -> Vec<Value> {
    let cuttable = messages.len().saturating_sub(KEPT_LAST);
    let mut all = messages.to_vec();
    all.iter_mut().take(cuttable).for_each(|message| {
        if message["role"] == "toolResult" {
            message["content"] = left_out();
        }
    });
    all
}

#[test]
fn the_context_bounds_are_the_documented_ones() {
    assert_eq!(CONTEXT_BYTES, 400_000);
    assert_eq!(KEPT_LAST, 4);
    assert_eq!(LEFT_OUT, "[left out to save room]");
}

#[test]
fn c_rules_in_instructions_the_system_prompt_starts_with_the_rules() {
    assert!(system().starts_with(RULES));
}

#[test]
fn c_rules_in_instructions_the_rules_name_the_folder_rule_and_the_refusal_rule() {
    assert!(RULES.contains("Work only on files in the working folder."));
    assert!(RULES.contains("A step the program refuses stays refused."));
}

#[test]
fn c_ai_unlinkable_the_system_prompt_names_no_place_on_the_device() {
    let text = system();
    assert_eq!(
        text.lines().last(),
        Some("Name every file by its path from the working folder.")
    );
    assert!(!text.contains('/'), "no path: {text}");
    assert!(!text.contains('\\'), "no path: {text}");
}

#[test]
fn prompt_is_empty_for_a_task_the_graph_does_not_have() {
    assert_eq!(prompt_of(&[], 0), "");
    assert_eq!(prompt_of(&[added("x", character())], 1), "");
    assert_eq!(prompt_of(&[added("x", character())], u64::MAX), "");
}

#[test]
fn prompt_of_a_lone_task_is_the_task() {
    let entries = [added("book the room", character())];
    assert_eq!(prompt_of(&entries, 0), "The task: book the room");
}

/// `CORE-doer-told`: the doer reads the brief and the needs the person agreed.
#[test]
fn core_doer_told_the_prompt_holds_the_title_the_brief_and_the_needs() {
    let task = TaskId::numbered(0);
    let brief = by(
        Writer::Person,
        Change::Brief {
            task,
            brief: String::from("Sixty people. Done is a booking."),
        },
    );
    let needs = by(
        Writer::Person,
        Change::Needs {
            task,
            needs: Needs::new(vec![String::from("write text")]).expect("the needs"),
        },
    );
    let said = prompt_of(&[added("book the hall", Doer::Person), brief, needs], 0);
    assert_eq!(
        said,
        "The task: book the hall\nBrief: Sixty people. Done is a booking.\nNeeds: write text"
    );
}

#[test]
fn prompt_carries_an_earlier_result_that_was_sent_back() {
    let entries = [
        added("book the room", character()),
        promised(0),
        reported(0, "room 2 at nine"),
        common::moved(0, Party::Requester, Move::Reject),
    ];
    assert_eq!(
        prompt_of(&entries, 0),
        "The task: book the room\nYour earlier result, which was sent back: room 2 at nine"
    );
}

#[test]
fn prompt_names_the_larger_tasks_nearest_first() {
    let entries = [
        added("the year", Doer::Person),
        added("the meeting", Doer::Person),
        added("book the room", character()),
        part_of(1, 0),
        part_of(2, 1),
    ];
    assert_eq!(
        prompt_of(&entries, 2),
        "The task: book the room\nIt is part of: the meeting < the year"
    );
}

#[test]
fn prompt_carries_the_result_of_each_task_it_waited_on_in_the_order_linked() {
    let mut entries = vec![
        added("find a date", character()),
        added("find a room", character()),
        added("send the invitation", character()),
        waits(2, 1),
        waits(2, 0),
    ];
    entries.extend(finished(0, "the 3rd"));
    entries.extend(finished(1, "room 2"));
    assert_eq!(
        prompt_of(&entries, 2),
        "The task: send the invitation\nResult of \"find a room\": room 2\nResult of \"find a date\": the 3rd"
    );
}

#[test]
fn prompt_says_no_result_for_a_needed_task_that_has_none() {
    let entries = [
        added("find a date", Doer::Person),
        added("send the invitation", character()),
        waits(1, 0),
    ];
    assert_eq!(
        prompt_of(&entries, 1),
        "The task: send the invitation\nResult of \"find a date\": (no result)"
    );
}

#[test]
fn prompt_puts_the_earlier_result_then_the_larger_tasks_then_the_needed_results() {
    let mut entries = vec![
        added("the meeting", Doer::Person),
        added("find a date", character()),
        added("send the invitation", character()),
        part_of(2, 0),
        waits(2, 1),
    ];
    entries.extend(finished(1, "the 3rd"));
    entries.extend([
        promised(2),
        reported(2, "sent to two"),
        common::moved(2, Party::Requester, Move::Reject),
    ]);
    assert_eq!(
        prompt_of(&entries, 2),
        "The task: send the invitation\n\
         Your earlier result, which was sent back: sent to two\n\
         It is part of: the meeting\n\
         Result of \"find a date\": the 3rd"
    );
}

#[test]
fn prompt_carries_what_the_doer_and_the_person_said_before() {
    let entries = [added("book the room", character())];
    let said = [
        (String::from("which day?"), String::from("friday")),
        (String::from("which time?"), String::from("noon")),
    ];
    assert_eq!(
        prompt(&graph(&entries), TaskId::numbered(0), &said),
        "The task: book the room\n\
         You asked the person: which day?\nThe person answered: friday\n\
         You asked the person: which time?\nThe person answered: noon"
    );
}

#[test]
fn c_ai_unlinkable_the_prompt_does_not_carry_the_characters_name() {
    let entries = [added("book the room", character())];
    assert!(!prompt_of(&entries, 0).contains(common::CHARACTER));
    assert!(!system().contains(common::CHARACTER));
}

#[test]
fn before_request_leaves_a_context_that_fits_as_it_is() {
    let messages = vec![
        user_message("go"),
        tool_result("a long result"),
        tool_result("another"),
        user_message("1"),
        user_message("2"),
        user_message("3"),
        user_message("4"),
    ];
    let exact = size(&messages);
    assert_eq!(before_request(messages.clone(), exact), messages);
    assert_eq!(before_request(messages.clone(), CONTEXT_BYTES), messages);
}

#[test]
fn before_request_leaves_out_the_oldest_tool_result_first_and_stops_when_it_fits() {
    let big = "x".repeat(1000);
    let messages = vec![
        tool_result(&big),
        tool_result(&big),
        user_message("1"),
        user_message("2"),
        user_message("3"),
        user_message("4"),
    ];
    let budget = size(&messages) - 1;
    let cut = before_request(messages.clone(), budget);
    assert!(is_left_out(&cut[0]));
    assert_eq!(cut[1..], messages[1..], "the second result still fits");
    assert!(size(&cut) <= budget);
}

#[test]
fn before_request_keeps_every_other_field_of_a_result_it_leaves_out() {
    let messages = vec![
        tool_result(&"x".repeat(500)),
        user_message("1"),
        user_message("2"),
        user_message("3"),
        user_message("4"),
    ];
    let cut = before_request(messages, 10);
    assert_eq!(cut[0]["role"], "toolResult");
    assert_eq!(cut[0]["toolCallId"], "call-1");
    assert_eq!(cut[0]["toolName"], "read");
    assert_eq!(cut[0]["content"], left_out());
}

#[test]
fn before_request_cuts_only_tool_results() {
    let big = "x".repeat(1000);
    let messages = vec![
        user_message(&big),
        json!({ "role": "assistant", "content": [{ "type": "text", "text": big }] }),
        json!({ "content": big }),
        json!("a bare string"),
        user_message("1"),
        user_message("2"),
        user_message("3"),
        user_message("4"),
    ];
    assert_eq!(before_request(messages.clone(), 0), messages);
}

#[test]
fn before_request_never_touches_the_last_kept_messages_however_large() {
    let big = "x".repeat(1000);
    let messages: Vec<Value> = (0..KEPT_LAST).map(|_| tool_result(&big)).collect();
    assert_eq!(before_request(messages.clone(), 0), messages);
    let mut one_more = vec![tool_result(&big)];
    one_more.extend(messages.clone());
    let cut = before_request(one_more, 0);
    assert!(is_left_out(&cut[0]));
    assert_eq!(cut[1..], messages[..]);
}

#[test]
fn before_request_of_no_message_is_no_message() {
    assert!(before_request(Vec::new(), 0).is_empty());
}

#[test]
fn before_request_never_removes_a_message_never_touches_the_last_and_fits_when_it_can() {
    let mut seeded = Seeded::new(42);
    (0..400).for_each(|case| {
        let count = seeded.below(14);
        let messages: Vec<Value> = (0..count)
            .map(|_| {
                let text = "y".repeat(seeded.below(300));
                match seeded.below(3) {
                    0 => tool_result(&text),
                    1 => user_message(&text),
                    _ => json!({ "role": "assistant", "content": [{ "type": "text", "text": text }] }),
                }
            })
            .collect();
        let budget = seeded.below(size(&messages) + 200);
        let cut = before_request(messages.clone(), budget);

        assert_eq!(cut.len(), messages.len(), "case {case}: no message removed");
        let kept_from = messages.len().saturating_sub(KEPT_LAST);
        assert_eq!(cut[kept_from..], messages[kept_from..], "case {case}");
        if size(&messages) <= budget {
            assert_eq!(cut, messages, "case {case}: a context that fits is left");
        }
        let mut still_whole = false;
        messages
            .iter()
            .zip(&cut)
            .take(kept_from)
            .for_each(|(before, after)| {
                if before == after {
                    still_whole |= before["role"] == "toolResult" && !is_left_out(before);
                } else {
                    assert_eq!(before["role"], "toolResult", "case {case}: only results");
                    assert!(is_left_out(after), "case {case}");
                    assert_eq!(before["toolCallId"], after["toolCallId"], "case {case}");
                    assert!(!still_whole, "case {case}: an older result was left whole");
                }
            });
        if size(&all_left_out(&messages)) <= budget {
            assert!(size(&cut) <= budget, "case {case}: it could fit");
        }
    });
}

/// DOUBTFUL (see the report): a tool result smaller than the words that
/// stand in for it grows when it is left out, so cutting can add bytes.
#[test]
fn before_request_makes_a_tiny_tool_result_larger_when_it_leaves_it_out() {
    let messages = vec![
        tool_result(""),
        user_message(&"x".repeat(500)),
        user_message("1"),
        user_message("2"),
        user_message("3"),
        user_message("4"),
    ];
    let cut = before_request(messages.clone(), 100);
    assert!(is_left_out(&cut[0]));
    assert!(size(&cut) > size(&messages));
}

#[test]
fn before_request_tokens_budgets_a_token_count_at_four_bytes() {
    let big = "x".repeat(1000);
    let messages = vec![
        tool_result(&big),
        user_message("1"),
        user_message("2"),
        user_message("3"),
        user_message("4"),
    ];
    let bytes = size(&messages);
    let tokens = bytes.div_ceil(BYTES_PER_TOKEN);
    assert_eq!(
        before_request_tokens(messages.clone(), tokens),
        before_request(messages.clone(), bytes)
    );
    assert!(is_left_out(&before_request_tokens(messages, 1)[0]));
}

#[test]
fn a_tool_result_keeps_its_first_lines_and_says_how_many_it_left_out() {
    let all: String = (1..=1_000).map(|n| format!("line {n}\n")).collect();
    let messages = vec![tool_result(&all)];
    let capped = before_request(messages, CONTEXT_BYTES);
    let text = capped[0]["content"][0]["text"].as_str().expect("text");
    assert!(text.lines().count() == TOOL_RESULT_LINES + 1, "{text}");
    assert!(text.starts_with("line 1\n"));
    assert!(text.ends_with("[left out: 600 more lines; ask read for a range]"));
    assert_eq!(capped[0]["toolName"], "read");
}

#[test]
fn a_tool_result_within_the_line_bound_stays_whole() {
    let all: String = (1..=TOOL_RESULT_LINES)
        .map(|n| format!("line {n}\n"))
        .collect();
    let messages = vec![tool_result(&all)];
    assert_eq!(before_request(messages.clone(), CONTEXT_BYTES), messages);
}

const ALL: [Block; 4] = [
    Block::Knowledge,
    Block::Character,
    Block::Card,
    Block::Summary,
];

/// On the desk's room, every block takes 1/8 and the newest turn the half
/// left (`RUN-context`, design/notes/2026-12-18-working-memory.md part 6).
#[test]
fn each_block_takes_an_eighth_of_the_room_and_the_newest_turn_the_rest() {
    let r = budget(Some(16_000));
    assert_eq!(
        shares(r, &ALL),
        Shares {
            knowledge: 1_500,
            character: 1_500,
            card: 1_500,
            summary: 1_500,
            newest: 6_000,
        }
    );
    assert_eq!(BLOCK_SHARE, 8);
    assert_eq!(NEWEST_TURN_FLOOR, 2);
}

/// A block that does not exist takes nothing, and its share goes to the
/// newest turn (`RUN-context`).
#[test]
fn an_absent_blocks_share_goes_to_the_newest_turn() {
    let only_knowledge = shares(12_000, &[Block::Knowledge]);
    assert_eq!(
        only_knowledge,
        Shares {
            knowledge: 1_500,
            newest: 10_500,
            ..Shares::default()
        }
    );
    assert_eq!(
        shares(12_000, &[Block::Knowledge, Block::Knowledge]),
        only_knowledge,
        "a block named twice takes its share once"
    );
    assert_eq!(
        shares(12_000, &[]),
        Shares {
            newest: 12_000,
            ..Shares::default()
        }
    );
}

/// On a host that states no room, each block of passages stops at its
/// ceiling, and the summary, which is not passages, keeps its eighth
/// (`RUN-context`).
#[test]
fn a_block_of_passages_keeps_its_ceiling_in_a_large_room() {
    let r = budget(None);
    let large = shares(r, &ALL);
    assert_eq!(large.knowledge, PASSAGE_CEILING_TOKENS);
    assert_eq!(large.character, PASSAGE_CEILING_TOKENS);
    assert_eq!(large.card, PASSAGE_CEILING_TOKENS);
    assert_eq!(large.summary, r / BLOCK_SHARE);
    assert_eq!(
        large.newest,
        r - 3 * PASSAGE_CEILING_TOKENS - r / BLOCK_SHARE
    );
}

/// Whatever the room and the blocks, the shares add up to the room, no block
/// passes its eighth, and the newest turn keeps at least half
/// (`RUN-context`).
#[test]
fn the_shares_fill_the_room_and_the_newest_turn_keeps_its_floor() {
    let sets: [&[Block]; 4] = [
        &[],
        &[Block::Summary],
        &[Block::Card, Block::Knowledge],
        &ALL,
    ];
    for r in [0, 1, 7, 8, 9, 100, 12_000, 100_000] {
        for blocks in sets {
            let s = shares(r, blocks);
            assert_eq!(s.knowledge + s.character + s.card + s.summary + s.newest, r);
            for part in [s.knowledge, s.character, s.card, s.summary] {
                assert!(part <= r / BLOCK_SHARE);
            }
            assert!(s.newest >= r / NEWEST_TURN_FLOOR);
        }
    }
    assert_eq!(shares(7, &ALL).newest, 7);
}
