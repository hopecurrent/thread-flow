# 0007. Characters own their runs

- Status Accepted
- Date 2026-11-26
- Affects core, program, screens, sessions
- Specs `specs/06-resources.md`; `specs/03-the-core.md`; `specs/01-tasks.md` where the spec names a doer

## Context

The core starts every run from `Settings.model`, `Settings.tools`, and `Settings.permissions`. The
program makes one character from the one model on the command line. The character, cast, role,
and session code exists, but a run does not use it. The model table's `run` row holds the one
model, so the table and the character both claim the same decision.

A character is supposed to be a resource with its own model, prompt, capabilities, tool kit,
permissions, and session. A card names its doer. A role names the part a character fills. Without
wiring those together, adding a second character changes nothing.

## Decision

A character is a resource with a character spec:

- id and name
- source, template id, and template version
- provider profile id and model
- system prompt
- capabilities
- tool kit
- permissions
- enabled

Built-in characters are templates under `templates/characters/`, versioned. The first two are
`assistant` and `coder`. A template has no provider or model; those belong to the clone.

A clone is a user resource. It pins the template's id and version, starts with an empty session,
and may edit its prompt, capabilities, tools, permissions, provider, and model. A template update
never rewrites a clone.

The cast is the set of enabled characters. Three roles are wired:

- card maker
- doer
- explainer

A role assignment names one character. At first, the default character fills all three roles. A
task's doer name selects the character for its run. The card maker and explainer runs use the
character assigned to their role.

A run takes its model, system prompt, tools, and permissions from its character. `Settings` stops
holding one global model, tool list, and permission set for runs. The tool loop still asks the
core before every step, and the permissions in force are the character's.

The model table keeps the non-run calls: title, explain, ready, doer-pick, moderate, trim, sort,
tune, and dispatch. `Call::Run` leaves the table; a run's model comes from its character.

## Bootstrap

When the registry holds no character and `--model` names a provider profile that ships with the
program, the first start creates one user character:

- template `assistant`
- name from `--character`, default `character`
- provider and model from `--model`

The seed runs once. A later start with no characters does not seed again. When no model is named,
no character is seeded; the Settings screen is the way to add one.

The existing `--model` and `--character` options remain for this bootstrap and for tests. After
the first seed, the Settings screen owns profiles, characters, and roles.

## Consequences

- `Settings` carries the cast, templates, roles, and shared registry, not one run model.
- The card maker and explainer choose a role character instead of a global model.
- A run carries the character's permissions and tool kit; the core's permission check reads them.
- Tapes keep the settings they started with; a tape's character must still resolve.
- The Settings screen gains provider, character, and role sections.
- A missing or disabled character makes a card fail visibly instead of silently using another.
- The model table loses one row and one call; tests and baselines change.
- Sessions belong to characters, so two characters do not share a session by default.

## Alternatives considered

- Keep one global run model and let characters vary only their prompt. Rejected: the model is the
  main reason to have more than one character.
- Keep the model table's `run` row as a fallback. Rejected: two sources for the same decision make
  dispatch and cost reporting ambiguous.
- Seed every built-in character on first start. Rejected: the person's cast should begin small and
  deliberate.
- Put tools and permissions on the run instead of the character. Rejected: a run is bounded work;
  the character is the resource that carries capability and trust.
