# The inference

## Summary

The `inference` crate calls a model host. One call goes out, one turn comes back, and a
call that fails comes back as a reason rather than a fault. A profile states what one host
leaves open, and the crate holds no policy.

The reader. A session that builds the crate or changes an adapter.

## The words

- **call.** One request to a host: a model, messages, tools, the answer's shape, sampling, and the
  serving preferences. The shape is words, one JSON object of any shape, JSON that fits a schema,
  or typed questions. The sampling may say how much the model reasons before it answers; the
  wire writes that only when the call says it.
- **typed answer.** An answer to one typed question, with its probability, as a decision model gives
  the answer: whether something holds, which one of a named set holds, or where on a scale it
  sits.
- **turn.** What a host answers: text, thought, tool calls, the answer as JSON, the typed answers,
  the usage, and how it ended.
- **reason.** Why a call ended without a turn: retryable, quota, an empty answer, too large a
  context, refused, or fatal.
- **profile.** What one host states about itself: its name, its base URL, its wire, its models, its
  quirks, and, for a host on the device, how long it keeps a model loaded after a call and where
  it says how many tokens the model reads as it runs.
- **quirk.** One difference a host states, named on its own.

## The requirements

**`INF-call`.** The crate MUST take one call and give back one turn.

**`INF-typed`.** The crate MUST carry typed questions to a host that answers them, and MUST give
back each answer with its probability. A host that answers one wire MUST refuse a call of another
with words.

**`INF-nosocket`.** The crate MUST open no socket of its own. A caller MUST hand it the transport
its requests go through, which the server implements over the one client it logs.

**`INF-reason`.** A call that ends without a turn MUST name one reason of the six.

**`INF-empty`.** A chat reply with no answer text and no tool call MUST end as an empty answer,
with words that say so, never as a turn. When the reply ended at its token limit, the words MUST
say that a larger limit or less reasoning may answer, as OpenRouter's errors page says of a
reasoning model that spends its whole `max_tokens` on reasoning.

**`INF-stream`.** A caller MAY ask to hear the answer's words as the host writes them. For a host
whose profile says it streams, the crate MUST then ask for a streamed answer, MUST tell each piece
of the words as it arrives, and MUST give back the same whole turn: the words, each tool call put
together from its pieces, how it ended, and the usage the last piece states. For a caller that
does not ask, the crate MUST answer whole, with no stream asked for.

**`INF-thought`.** The crate MUST read a chat reply's reasoning into the turn's thought. It reads
`reasoning_content` first and `reasoning` second, as the Vercel AI SDK's `openai-compatible` chat
model does. A whole reply and a streamed one MUST give the same thought. The crate MUST NOT give
reasoning back as the turn's text, nor tell it as a piece of the words.

**`INF-finish`.** The crate MUST read how a chat reply ended from its `finish_reason`, as the
OpenAI OpenAPI document names the values:

- `stop`, or none: the turn ends as stopped.
- `length`: the turn MUST keep its text and say it reached the token limit, so a caller knows
  the text stops short.
- `tool_calls`, or the deprecated `function_call`: the turn ends with tool calls.
- `content_filter`: the call MUST end refused.
- `error`, which OpenRouter's errors page names for a fault met while the model answered: the
  call MUST end retryable.
- For any other value, the turn MUST end as an ending of its own, and MUST NOT fail.

A reply whose `refusal` holds words MUST end refused, with those words, whatever its
`finish_reason`, as the Vercel AI SDK's `openai-compatible` provider reads it.

**`INF-effort`.** A profile MAY state a reasoning effort, and the field its host takes one in:
`reasoning`, OpenRouter's object, or `reasoning_effort`, the field of the OpenAI OpenAPI document.
The crate MUST send a call's own effort when the call states one, and the profile's otherwise, in
that field. A profile that states no field MUST use `reasoning`. With no effort from either, the
request MUST carry no effort. The Ollama profile states `low` in `reasoning_effort`.

**`INF-usage`.** A turn MUST carry the usage the host stated, and MUST NOT guess one.

**`INF-profile`.** A host MUST be data. The crate MUST hold in its base only what every host has.

**`INF-nopolicy`.** The crate MUST decide no policy. ZDR, the class of the data, and the approval
for code MUST arrive as fields of the call.

**`INF-apart`.** The crate MUST import no thread-flow crate, and MUST NOT know persistence.

**`INF-stop`.** A stop thrown before a call MUST end it before the host's answer.

**`INF-nowire`.** A test MUST reach no network. A test that needs a host MUST read a recording.

**`INF-contract`.** Every adapter MUST pass the crate's one contract suite.

## What is not protected

- **The wire.** A host changes its shape, and the crate changes with it.
- **A recording's fidelity.** A recording says what one host said once.
- **The host's behaviour.** A host may answer worse than its profile claims.

## The tests

Each test's name or its doc comment holds the id it covers.

`INF-call`, `INF-typed`, `INF-reason`, `INF-empty`, `INF-finish`, `INF-thought`, `INF-effort`,
`INF-stop`, `INF-usage`, and `INF-contract` have a test in `crates/inference/tests/`. A reader checks `INF-nopolicy` and `INF-apart` against the
crate's dependencies and its imports, and `INF-nosocket` and `INF-nowire` against the tests, which
pass no client of their own and read no network. `INF-usage` reads a recorded answer from each of
three ways a host states its cached input.
