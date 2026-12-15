# The inference seam

**Question.** How does one call become one turn?

**Answer.** A caller hands in a `Call`: a profile, a model, the messages, the tools, the answer's
shape, the sampling, the serving preferences, and a `Stop`. The crate takes the transport the
caller gives it and answers one `Turn`, or a `Failed` that names one of five reasons. A profile is
data; the crate holds what every host has and decides no policy.

The sampling may state how much the model reasons, and the shape may ask for one JSON object of
any shape. The chat wire writes them as OpenRouter's `reasoning` object and as `response_format`
of type `json_object`, only when the call states them. No quirk says which hosts take them yet,
so a caller states them only for a host that does; the baseline
`tests/calls/reasoning-off-json-object.json` keeps what each host is sent.

The requirements are `INF-*` in [`specs/05-inference.md`](../../specs/05-inference.md). ADR 0005
decides that OpenAI-compatible HTTP is a model-turn adapter, not an agent protocol.

## Invariants

1. **One call in, one turn out, or one reason out** (`INF-call`). Held by
   `the_chat_adapter_keeps_the_contract_every_adapter_keeps` and
   `the_decisions_adapter_keeps_the_contract_every_adapter_keeps`, and by
   `the_fake_keeps_the_contract_every_adapter_keeps` (`crates/inference/tests/fake.rs`).
2. **A call that ends without a turn names exactly one of five reasons** (`INF-reason`). Held by the
   status cases in `crates/inference/tests/chat.rs`
   (`a_status_and_its_words_become_the_reason_a_caller_can_act_on`,
   `a_host_that_names_how_long_to_wait_says_so_in_the_reason`,
   `a_body_that_names_the_context_is_a_context_too_large`) and by
   `a_call_the_fake_cannot_answer_ends_failed_with_words`.
3. **A typed answer comes back with its probability, and a host of another wire refuses the call**
   (`INF-typed`). Held by `the_answers_come_back_typed_with_their_probabilities`,
   `a_typed_call_asked_of_a_chat_host_is_refused_with_words`, and
   `a_words_call_asked_of_a_decisions_host_is_refused_with_words`
   (`crates/inference/tests/decisions.rs`).
4. **A turn carries the usage the host stated and never a guess** (`INF-usage`). Held by
   `the_turn_carries_what_the_recorded_answer_said` and
   `a_host_names_its_cached_input_its_own_way`.
5. **A profile is data, and a profile that breaks its shape is refused with words** (`INF-profile`).
   Held by `every_host_thread_flow_ships_is_a_profile_it_accepts`,
   `a_host_states_its_wire_and_what_it_allows`, `a_profile_comes_back_from_its_json_the_same`,
   `a_profile_with_no_name_is_refused`, and `a_profile_with_no_place_is_refused`
   (`crates/inference/tests/profiles.rs`).
6. **The crate decides no policy.** ZDR and the class of the data arrive as fields of the call
   (`INF-nopolicy`). Held by `zdr_on_a_typed_call_goes_out_in_the_body_as_the_provider_preferences`
   and `a_typed_call_that_asks_for_no_preferences_sends_no_provider`.
7. **A stop thrown before the call ends it before the host's answer** (`INF-stop`). `Stop` is a
   parameter of `call`, and the chat adapter answers `Ending::Stop`; no case yet throws one before
   the host answers. Proposal: a case with an already-set stop and a transport that fails if called.
8. **A test reaches no network** (`INF-nowire`). Every adapter test hands in `Recorded` or a
   transport closure; the crate's manifest has no HTTP client. Held by the tests themselves and by
   the manifest; no check proves a future test does not add one. Proposal: the crate's only
   transport type is the caller's closure, and a test asserts no `std::net` name in `tests/`.
9. **The crate opens no socket of its own** (`INF-nosocket`). The caller implements the transport
   over the one client it logs; the manifest has no `reqwest`, `tokio`, or `native-tls`.
10. **The crate imports no thread-flow crate and knows no store** (`INF-apart`). The manifest has no
    `thread-flow-*` dependency. No test asserts it; proposal: a lint on the manifest.
11. **Each call is kept as a baseline, so a change to the request is a diff** (`INF-nowire`,
    `TESTING.md`). Held by `each_call_goes_to_each_host_as_kept`
    (`crates/inference/tests/wire_baselines.rs`).

## Illegal states and their mechanism

| illegal state | the mechanism that makes it unrepresentable or refused |
|---|---|
| a failed call with no reason, or with two | `Failed` holds one reason of the five; the adapter constructs it at every edge |
| a turn with an invented usage | `Usage` is filled from the host's body; a body that states none leaves it empty and flags the estimate |
| a typed call sent to a words-only host | the profile's `Wire` is checked before a request; the answer is words |
| a profile with no name or no place | `Profile`'s loader refuses it |
| a host's quirk that the crate does not name | `Quirks` is a closed set; a host states its own differences, and an unknown one is a bad profile |
| a policy decided by the crate | the call carries ZDR, the data class, and the approval; no policy type exists here |
| a store, card, character, or money in this crate | the crate has no such type and no thread-flow dependency |
| a test opening a socket | no HTTP client in the manifest; the transport is a parameter |

## Failure classes and their oracle

| failure class | oracle |
|---|---|
| the host answers a status that is retryable, a quota, a context too large, a refusal, or fatal | the status table in `crates/inference/tests/chat.rs`, and the fake's named failure |
| the body is not JSON | `a_body_that_is_no_json_is_refused_with_words` |
| the answer is not the JSON the call asked for | a turn with no JSON, and its usage: `an_answer_that_is_not_the_json_asked_for_still_says_what_it_used` |
| the host names a fault in a reply of 200 | `a_fault_named_in_a_reply_of_200_is_the_fault_it_names` |
| the host answers a typed question it was not asked | `an_answer_of_a_kind_this_crate_does_not_know_is_refused` and `a_reply_with_no_answers_is_refused` |
| a recorded call changes shape | `each_call_goes_to_each_host_as_kept` |
| a host's words are too long for a record | `a_reason_keeps_the_hosts_words_short` |
| the caller stops the call | `Ending::Stop`; see the gap in invariant 7 |

## Non-goals

- No policy: zero data retention, the data's class, and approval for code are the caller's fields
  (`INF-nopolicy`).
- No agent loop, no tool execution, no session, no cost record. Those are the service's.
- No retry, backoff, or failover. A `Failed` names a reason, and the wait the host asks for, so the
  model door can choose (`specs/13-model-door.md`).
- No model catalogue of its own beyond the hosts the crate ships; pricing is `catalog.rs`.
- No socket. The transport belongs to the composition root, which logs it (`INF-nosocket`).

## Checks

| check | what it holds |
|---|---|
| `cargo xtask test inference` | the adapter contract suites, the decisions path, the profiles, and the kept calls |
| `each_call_goes_to_each_host_as_kept` | every recorded request still matches the adapter |
| `cargo xtask check` | the full run, including coverage and the mutation check |

No check holds `INF-apart` or `INF-nosocket` mechanically: both are manifest facts, read today by
the audit's edges pass outside the worktree. Proposal: a lint step that refuses any `thread-flow-*`
or network crate in `crates/inference/Cargo.toml`, and a test that a `Stop` set before a call makes
no request.
