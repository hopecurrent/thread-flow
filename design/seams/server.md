# The server seam

**Question.** How does it run, and what serves the screens?

**Answer.** The server is the composition root: the one place that makes the real parts, fills the
core's ports, opens the data folder, store, and audit file, makes the protocol token, and serves
the screens over HTTP on `127.0.0.1`. It is the `thread-flow-hub` binary; the desktop app links the
core directly and does not run it. It writes one JSON object per line to the log, runs a card's
character in its own process, and endorses the sandbox for a card's local scripts.

The requirements are `PROG-*` and `LOG-*` in [`specs/04-server.md`](../../specs/04-server.md).
ADR 0009 names the part; ADR 0015 makes the end-to-end proof a gated tape.

## Invariants

1. **It is the one composition root.** The real mail, folder, store, clock, and model
   host are made here and nowhere else; `crates/server/src/lib.rs` and `run.rs` are the wiring. No
   check forbids a second wiring; proposal: a lint that refuses a `thread_flow_server::` wiring
   call outside the server, and a `Box<dyn Port>` built outside it.
2. **A command line it cannot read exits 2, a start it cannot make exits 3, and a clean stop exits
   0** (`PROG-exit`). Held by `a_bad_command_line_exits_with_2`, `a_failed_start_exits_with_3`,
   `main_exits_with_success_for_help`, `main_exits_with_2_for_an_unknown_option`, and
   `main_exits_with_3_when_the_data_folder_cannot_be_made` (`crates/server/tests/run.rs`).
3. **One start owns the data folder** (`PROG-one-writer`). It refuses to start when the store cannot
   be opened or the audit file cannot be written. Held by
   `start_fails_when_the_store_cannot_be_opened`,
   `start_fails_when_the_audit_file_cannot_be_written`, and `a_start_that_fails_on_the_data_folder_leaves_nothing_behind`.
4. **The token is 32 random bytes in hex, kept in `DATA/protocol.token` for the person's account
   alone, and compared in a time that does not depend on where tokens differ** (`PROG-token`). Held
   by `a_new_token_is_64_lowercase_hex_characters`, `two_new_tokens_differ`,
   `a_new_token_is_not_one_byte_repeated`, and `the_token_file_is_named_protocol_token`; the
   constant-time compare has no test. Proposal: a test over a compare helper that counts the bytes
   visited, or a test that a shared prefix is not faster than a differing first byte.
5. **A request from an address other than the listening address, or from an origin not allowed, is
   refused; every answer carries the content security policy, `nosniff`, and `no-referrer`**
   (`PROG-guard`). Held by the cases in `crates/server/tests/http.rs`, including
   `a_request_to_another_name_is_answered_403`, `a_request_with_no_host_is_answered_403`,
   `an_intent_to_a_refused_host_does_not_reach_the_core`, and
   `the_content_security_policy_lets_a_page_reach_only_itself`.
6. **The log is one JSON object on a line, at the level asked for, with words only under
   `verbose`, and with a file a day in `DATA/logs`, seven kept** (`LOG-contract`, `LOG-fields`,
   `LOG-words`, `LOG-folder`). Held by the cases in `crates/server/tests/log.rs`, including
   `a_line_stays_one_line_whatever_its_text_holds` and
   `the_words_of_a_person_or_a_model_are_kept_only_by_a_verbose_log`.
7. **A network access is logged only with `--network`, and never with a header, a query string, or
   a body** (`LOG-network`, `LOG-network-clean`). Held by
   `a_network_access_is_written_only_with_the_network_trace_and_a_level_that_shows_info`,
   `a_network_access_is_a_line_with_the_network_target`, and
   `a_request_served_is_a_network_line_and_only_with_the_network_trace`
   (`crates/server/tests/network.rs`).
8. **Nothing is sent anywhere but the model host and the person's own channel**
   (`LOG-no-telemetry`, `LOG-network-clean`). The evidence is the code's one HTTP client and the
   network tests; no check proves no future client. Proposal: a lint that refuses an HTTP client in
   any crate but `server/inference.rs`.
9. **The trace is written only by the composition root, through `wrote!`, with fixed fields and the
   code's file and line** (`LOG-trace`, `LOG-events`). Held by
   `the_program_writes_its_trace_only_through_wrote`, `a_line_names_the_code_that_wrote_it`, and
   `crates/server/tests/conformance.rs`; `tools/mutation.sh` checks that a broken trace is caught.
10. **A run follows the inner loop: context before every request, permission before a tool, each
    kept message an entry, and one ending.** Held by the seven `line_*` tests in
    `crates/server/tests/inner_contract.rs`.
11. **A data folder holds exactly the named files, and the working folder is `DATA/work` unless
    named** (`PROG-data-folder`). Held by `the_store_is_named_thread_flow_sqlite` and
    `a_start_makes_the_working_folder_inside_the_data_folder_when_none_is_named`
    (`crates/server/tests/plan.rs`).
12. **One part asks a model provider anything** (`DOOR-*` in
    [`specs/13-model-door.md`](../../specs/13-model-door.md), Gateway). `model_door.rs` finds the
    provider and its key, keeps the limits, and names each refusal; a run's loop takes a door and
    has no other way out. Held by `crates/server/tests/model_door.rs`.

## Illegal states and their mechanism

| illegal state | the mechanism that makes it unrepresentable or refused |
|---|---|
| two starts writing one data folder | the start takes the folder and refuses when it cannot open the store or audit file |
| a request from another host or origin | the guard reads `Host` and `Origin` and refuses before the store is touched |
| an intent without the token | the protocol answers 401; the token is in the `x-token` header or the session cookie |
| a token logged or put in a URL | the log's fields never include it; the screens keep it out of the stream's address |
| a screen name over 64 bytes or not ASCII | the server reads it and keeps any other name as no name |
| a log field a person or a model wrote, outside `verbose` | the trace's fields are fixed by the composition root; the words go only under `verbose` |
| a network line with a header, query, or body | the network trace records the target alone |
| a small job with a price of its own, or a model that is no character's | `Job::new` takes a character's model, words, a schema and caps, and nothing else; the door holds no model |
| a fault that stops the process | a fault is logged and the process goes on (`PROG-error`, `LOG-fault`) |

## Failure classes and their oracle

| failure class | oracle |
|---|---|
| the command line is unreadable | `crates/server/tests/run.rs` and `args.rs`; exit 2 |
| a start cannot open the data folder, store, or audit file | `crates/server/tests/run.rs`; exit 3, and nothing is left behind |
| a request is refused by the guard or the token | `crates/server/tests/http.rs` |
| an intent is too large | `PROG-body`; the HTTP status and one JSON object |
| the store or a session fails during a run | the fault path, asserted in `crates/service/tests/faults.rs` and the trace |
| a model host is not ready | `a_run_the_host_did_not_take_is_a_warning_with_why_and_no_trace` and `a_host_that_is_ready_is_a_line_with_its_versions` |
| a provider is busy, refuses, or answers in another shape | `crates/server/tests/model_door.rs`; one named refusal |
| a kept session drifts | `crates/server/tests/tapes.rs` and `crates/server/tests/replay.rs` |
| the program draws a page a person sees differently | the kept dumps and `app/screens/test/rendered.test.ts` |

## Non-goals

- No business rule. Every rule is the service's; the server fills ports and carries the door.
- No CLI for a person: the person never types the hub. The command line is the operator's, and the
  session CLI is `cli`.
- No second store, second clock, or second model client. The one client is the model host's
  (`LOG-no-telemetry`).
- No desktop shell. `app/src-tauri` holds the device; this part is the process.
- No policy about which model may run. `--model` names one, and the character's record says how.

## Checks

| check | what it holds |
|---|---|
| `cargo xtask test server` | args, start, guard, token, log, network, trace, sandbox, pages, tapes, and the end-to-end path |
| `cargo xtask test server --test conformance` | each run's event sequence against the process model |
| `cargo xtask test server --test trace` | the fixed fields and `wrote!` |
| `tools/mutation.sh` | that a broken trace fails a test |
| `cargo xtask app --dump` and `cargo xtask keep-dump` | that a page the window draws stays drawn |
| `cargo xtask check` | the full run, including coverage and the mutation check |

No check holds the constant-time token compare, or that no second HTTP client appears. Proposal:
a compare-helper test and the lint in invariant 8. The log's `LOG-no-telemetry` is held by review of
the one client, not by a check.
