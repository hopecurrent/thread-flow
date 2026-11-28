# 0017. The first release requires a model

- Status: Accepted
- Date: 2026-11-28
- Affects: architecture, README, screens (the setup path), roadmap
- Specs: `specs/06-resources.md`

## Context

`design/architecture.md` §6 said "The first release remains usable with no model, though no
character runs then." The line was true of the first slice: the ledger, the registry, and the
screens could be built and exercised before a provider answered, and a modelless fixture still
keeps their tests independent of a host. But it is a quality claim, and it is no longer the claim
we make.

The owner decided on 2026-11-28: "architecture.md should be changed — first release can and I
think should require a model." This ADR records that decision; it does not make it.

The requirement to leave in place is `BOOT-none`: when no model is named, the first start seeds no
character. What changes is its meaning. That is a setup state, not a supported mode.

## Decision

**The first release requires a model. A workspace without one is in setup, and the app says so
honestly until the person leaves that state.**

1. **Setup is the first mile, not an option.** A first start with no model is the setup path of
   ADR 0010 and 0011: the first page asks what the person wants to do, a card started there is
   written at once, and the Concierge can lead the person through connecting a provider or naming
   `--model`. The door gets no new refusal. "No model" is a state of a workspace, not a malformed
   intent.

2. **Nothing runs until a model answers.** Until a model is set, no character starts a run, no
   card is dispatched, and nothing is explained. The app never presents itself as a usable mode
   without a model.

3. **The screens name the state plainly.** When no model is set, the new-card screen says that
   Thread Flow will not reword the work or suggest a doer; a card's run state says that no model is
   set, so no character can start; Help says the same. The person sees a setup state, not an empty
   board.

4. **`--model` still seeds a character.** A first start that names a built-in provider and model
   still creates the one character `BOOT-seed` describes. Naming a model is one way out of setup,
   not a second mode.

## Consequences

- The setup card is the first mile of the product. It is no longer one supported way to use an
  otherwise usable app.
- The dispatcher and the explainer may assume a model exists when a run starts. The check that
  refuses a modelless run is one guard, not a branch each feature must present as a product claim.
- `README.md` and `design/architecture.md` say the first release requires a model, and `BOOT-none`
  says what a first start without one does.
- Tests may still use a modelless fixture, because the setup state has to be drawn and checked. No
  test asserts a modelless product mode.
- The setup path's words and design stay with ADRs 0010 and 0011. This ADR changes the bar around
  them, not their steps.

## Alternatives rejected

- **Keep the first release usable with no model.** Rejected: it makes every feature's "no model"
  branch a product claim, and it promises a mode the owner no longer wants to ship.
- **Require a model at install.** Rejected: the setup card is better than an installer. It uses the
  product's own card flow, survives a restart, and can change a provider later.
- **Refuse every screen but setup until a model answers (the stricter reading).** Rejected: it adds
  a mode and a refusal at the door, while the ordinary screens already tell the truth about a
  missing model. Reading 1 removes the promise without taking away the rest of the app.
- **A new door refusal for "no model".** Rejected: the door checks intent shape. A missing model is
  a state of a workspace, not a malformed request.

## Open

- Which model the first screen offers. The setup card's suggestion belongs to the guide and its
  update cycle, not to this decision.
