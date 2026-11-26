# 0004. Characters are templates on our runtime

- Status: Accepted
- Date: 2026-11-26
- Affects: core, store, screens, program, inference providers
- Specs: new character and resource specification; `specs/03-the-core.md` for doer sources and runs

## Context

The existing code has a character record, a cast, roles, capabilities, sessions, and doer
suggestion. The running program creates only one character from the configured model. That is
enough for a single character, but not for "my agents, at least in part, and people can bring their
own too."

A person should not have to run a separate agent process to use their own character. Most of what
they want is a different model, prompt, tool kit, budget, and permission set on the same runtime.

## Decision

Built-in characters ship as data, not as special code paths.

A character definition holds:

- name and owner
- model provider profile and model name
- system prompt or prompt pack
- capabilities
- tool kit
- default permissions
- default budget and time limits
- memory and session policy
- availability
- channel bindings
- source: builtin, user, or external

A person can clone a built-in character. The clone belongs to the person, starts with an empty
session, and can be edited without changing the built-in. Template updates do not silently rewrite
a clone.

Bring-your-own means the person's character runs on our runtime. They supply the provider profile,
model, prompt, tools, permissions, and budget. They do not need to bring an agent process.

An external agent that runs its own loop is a later resource kind, behind a separate assignment
contract. It is not required for bring-your-own.

## Consequences

- Templates need ids and versions; a clone pins the version it came from.
- The settings and roster screens need create, clone, edit, disable, and test actions.
- Provider profiles become user data, not compiled-in constants.
- A cloned character's session must not inherit the template's history.
- Built-in updates reach an untouched clone only when the person chooses to reapply them.
- External agents can be added later without changing what a character means.

## Alternatives considered

- Define built-in characters in code. Rejected: changes require a release, and users cannot clone
  them cleanly.
- Only support external agents. Rejected: too much setup for the common case and it loses Thread
  Flow's runtime.
- Let users edit a shared built-in. Rejected: one person's edit would affect every clone and every
  future default.
- Treat a clone as a pointer to the template. Rejected: template updates would silently change
  behaviour the person relied on.
