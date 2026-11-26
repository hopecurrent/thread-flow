# 0006. Configuration is a resource registry

- Status: Accepted
- Date: 2026-11-26
- Affects: task store, core, program, screens
- Specs: `specs/06-resources.md`; `specs/03-the-core.md`; `specs/04-the-program.md`

## Context

Thread Flow keeps the model table and the price catalog in the store's settings table. Provider
profiles are compiled into `inference-providers`. A character is built from the one model named
on the command line. There is no record that says which providers a person has allowed, which
characters they own, or which character fills a role.

The roadmap needs provider profiles and character clones to be data before email, dispatch, or a
roster can mean anything. It also needs to list them, keep them unique by kind, and keep a source
that says whether a record is built in or the person's own.

## Decision

Add a resource registry to the task store, at shape 5.

A resource is one row:

- `kind`: `provider` or `character` now
- `id`: a stable slug
- `name`: the name a person reads
- `source`: `builtin` or `user`
- `body`: JSON for the kind
- `created_at` and `updated_at`, in seconds since 1970

`kind` and `id` together are the key. `kind` and `name` together are unique. The store lists
resources by kind, in name order. The body is opaque to the store and at most 16,384 bytes; the
core validates the JSON for its kind.

Built-in provider profiles and character templates remain data that ships with the program. They
are not resource rows. A user clone is a resource row. The settings screen lists both built-in
templates and user rows, and marks the source.

The settings table stays for settings: the model table and the price catalog. Resources are
records with identity, source, and timestamps, not settings.

The program and the core share one in-memory registry loaded from the store. A change is written
to the store first, then applied to the shared registry. Provider adapters resolve a profile from
the shared registry for each call, so a profile added or edited takes effect without a restart.

A provider profile holds:

- id, label, base URL
- key environment variables, never the key
- up to 32 model ids, or none for any model
- hosted or local
- enabled
- serving preferences: only, first, and ZDR
- quirks: streams, temperature, JSON schema, and serving preferences
- source and last test result

A provider test asks `GET {base_url}/models` with the profile's key, with a ten-second timeout. A
2xx answer means the profile answered. The test sends no completion and logs no header, body, or
key.

A provider cannot be removed while a character uses it. A character can be removed; a role that
named it falls back to the default character or to no character.

## Consequences

- The store gains shape 5 and a migration. Older stores come forward after a copy.
- The memory store and SQLite store share one contract for resources.
- The core gains a registry, provider and character validation, and settings intents.
- The program gains a shared provider catalog and a provider-test adapter.
- The screens gain a Settings screen.
- The model table no longer chooses a run's model. Characters do.
- A provider test is cheap and does not prove that a model generates.
- A key still lives in an environment variable; the OS key store comes later.

## Alternatives considered

- Keep configuration in the settings table under `provider/<id>` and `character/<id>`. Rejected:
  it needs a prefix scan and leaves records with no identity or source.
- Keep built-in profiles and characters in code and do not store user rows. Rejected: the person
  cannot add a provider or keep a clone.
- Store resources as task entries. Rejected: configuration is mutable, not an event log, and a
  resource change is not a task move.
- Require a restart after a provider change. Rejected: adding a provider, testing it, and using it
  is the first acceptance path.
