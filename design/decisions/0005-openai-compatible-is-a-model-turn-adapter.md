# 0005. OpenAI-compatible HTTP is a model-turn adapter

- Status: Accepted
- Date: 2026-11-26
- Affects: inference providers, core, program, store, screens
- Specs: `specs/05-inference-providers.md`; a new provider-profile specification

## Context

Thread Flow needs to reach many models without building a different adapter for every host.
OpenAI-compatible chat completions is the widest common wire: OpenRouter, OpenAI, Ollama,
llama.cpp, vLLM, LM Studio, and most local gateways speak it.

There is a second meaning of "OpenAI-compatible" that must not be confused with the first: an
external agent that runs its own loop and exposes a chat-completions endpoint. That is not a model
adapter, even when the wire looks the same.

## Decision

Thread Flow supports one model-turn adapter: OpenAI-compatible HTTP.

A provider profile is user data and holds:

- name
- base URL
- key reference, never the key itself
- model list, or any model name
- hosted or local
- serving preferences, including zero-data retention
- quirks: streaming, tools, JSON schema, usage shape, error shape
- connection-test status

The adapter sends one model request and reads one turn: text, tool calls, usage, and reason for
failure. The existing inference crate and loop stay the client and runtime. `axum`, `reqwest`,
`serde`, `tokio`, and `tokio-stream` already cover the transport; no new OpenAI client library is
needed.

Thread Flow owns the loop, tools, permissions, sessions, and cost record. The provider sees model
turns, not assignments.

An external agent that runs its own loop gets a separate assignment contract later: create,
stream events, return artifacts, cancel, and ask for approval. That contract is not
`/v1/chat/completions` and must not be forced into it.

Do not expose Thread Flow as an OpenAI-compatible server in 0.0.0. If it is added later, it is a
compatibility facade over our runtime, not the dispatcher's real API.

## Consequences

- Provider profiles move from compiled-in JSON to store records with a key reference.
- The provider path is testable with recordings, as the existing inference layer already is.
- Compatibility quirks live in the profile, not in dispatcher branches.
- A BYO provider can be remote or local; the per-channel privacy policy decides whether it may see
  email content.
- External agents later need their own spec, permissions, and audit; they do not inherit the model
  adapter's trust.
- No new client dependency is required. Optional OpenAPI documentation can come later if a server
  facade is built.

## Alternatives considered

- One adapter per provider. Rejected: more code, more drift, and most hosts already share the wire.
- Build an external-agent protocol first. Rejected: it delays the common case and mixes two
  contracts.
- Use a third-party OpenAI client crate. Rejected for now: the inference crate already covers the
  client side, and a second client would duplicate usage, tools, and quirks handling.
- Treat chat completions as an agent protocol. Rejected: it hides who owns the loop, tools,
  permissions, and audit.
