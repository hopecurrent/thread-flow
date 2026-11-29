# The protocol seam

**Question.** What do the screens and the server agree on?

**Answer.** Intents come down and whole views go up. Each type is written once in Rust; the TypeScript
the screens read is generated from it, so the two sides cannot drift. An intent is plain data that
the door checks for shape and size; a view is a whole snapshot of one screen, never a patch. The
protocol is version 1.

The requirements are `CORE-intents`, `CORE-views`, `CORE-screen`, `CORE-transport`, and
`CORE-contract` in [`specs/03-service.md`](../../specs/03-service.md), and `PROG-*` for how the
server carries it. The generated types are held by `C-generated-types`, quoted in
`crates/protocol/tests/generated_types.rs`.

## Invariants

1. **A shared type is written once and generated into TypeScript.** `crates/protocol` is the only
   part that generates TypeScript, and `app/generated` is its output. Held by
   `c_generated_types_the_typescript_in_the_repo_matches_the_cores_types`: a stale copy fails.
2. **An intent is checked before a rule sees it.** `parse_intent` refuses bytes that are not JSON,
   a kind it does not know, a missing field, a field of the wrong type, and an intent over
   `LIMITS.intent_bytes`. Held by the `parse_intent_*` cases in
   `crates/service/tests/protocol.rs` and by the bounds in `crates/protocol/src/lib.rs`.
3. **A view is a whole snapshot.** There is no patch, delta, or partial view in the protocol; a
   screen replaces what it draws with the view it got. Held by the view type and the screens'
   `views.test.ts`, which refuses a view missing a field or holding one the types do not know.
4. **The protocol states its version, and a screen of another version asks the person to restart**
   (`the_protocol_is_version_one`). The screens' locked words are the oracle for a refused session
   (`transport.test.ts`).
5. **The limits in force are the documented sizes.** Held by
   `the_limits_in_force_are_the_documented_sizes` and by the server's
   `the_bounds_are_eight_streams_256_views_and_64_bytes_of_name`
   (`crates/server/tests/http.rs`).
6. **A screen's name is 1 to 64 ASCII bytes, and any other name is no name** (`PROG-screen`). The
   bound is in `LIMITS` and in the server's check; held by the server's bounds test and the
   screens' `names.test.ts`.
7. **A doer name is bounded, and a person's chosen name is refused when it does not fit.** Held by
   `a_character_name_of_one_byte_is_taken`, `a_character_name_of_exactly_the_limit_is_taken`,
   `an_empty_character_name_is_refused`, and
   `a_character_name_one_byte_past_the_limit_is_refused`
   (`crates/protocol/tests/pick_doer.rs`).
8. **An error answer is one object with `error` and one plain sentence** (`PROG-error`). Held by
   the server's HTTP tests (`crates/server/tests/serve.rs`, `crates/server/tests/http.rs`).
9. **The token never rides in a URL.** Held on the screens' side by
   `the_token_never_rides_on_the_stream's_address` (`app/screens/test/transport.test.ts`).

## Illegal states and their mechanism

| illegal state | the mechanism that makes it unrepresentable or refused |
|---|---|
| a view the screens' types do not know | the type is generated from Rust; `views.test.ts` refuses an extra or missing field |
| an intent of an unknown kind, with a missing field, or with a field of the wrong type | `parse_intent`, with `serde(deny_unknown_fields)` on the intent types |
| an intent over 16,384 bytes | the door's size check; the server answers 413 (`PROG-body`) |
| a protocol version the screen does not serve | `VERSION` and the screens' session check; the person sees the restart words |
| a hand-edited TypeScript type | `c_generated_types_*` regenerates and compares; the copy is replaced, not trusted |
| a screen name over 64 bytes, empty, or not ASCII | the server's name check; any other name is no name |
| a token in a query string or in a logged field | the transport keeps it in the header or the cookie (`the_token_never_rides_on_the_stream's_address`) |
| a view sent as a delta | no delta type exists |

## Failure classes and their oracle

| failure class | oracle |
|---|---|
| an intent is refused at the door | the `ErrorKind` asserted by `crates/service/tests/protocol.rs` |
| a view does not match the screens' types | `views.test.ts` over every recorded view |
| the checked-in types are stale | `c_generated_types_*`, which can rewrite them with `THREAD_FLOW_WRITE_TYPES=1` |
| a screen asks with the wrong version or no session | the locked words in `transport.test.ts`; the server's 401 |
| an intent is too large | `PROG-body`; the server's 413 |
| a bound grows without its documentation | `the_limits_in_force_are_the_documented_sizes` |

## Non-goals

- No transport. A Rust call, Tauri's commands, and HTTP each carry the door; the protocol does not
  know which (`CORE-transport`).
- No rule about a card. It carries an intent and a view; the service decides what each writes.
- No authorization beyond the shape and size checks at the door. The token and the origin are the
  server's.
- No rendering and no wording a person reads. The screens choose their words from their catalog.
- No persistence and no migration.

## Checks

| check | what it holds |
|---|---|
| `cargo xtask test protocol` | the generated types and the doer-name bounds |
| `cargo xtask test service --test protocol` | the intent's shape, size, and refusal kinds |
| `npm --prefix app test` | the recorded views against the generated types, and the transport's token and session rules |
| `cargo xtask check` | the full run, including coverage and the mutation check |

No check holds the protocol's compatibility rule, the counterpart of `CLI-contract`: a removed
view field or a renamed intent would regenerate the types and every test would pass while an older
screen breaks. Proposal: keep a checked-in list of intent kinds and view kinds and assert additions
only, unless `VERSION` changes.
