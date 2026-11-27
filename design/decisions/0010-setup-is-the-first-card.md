# 0010. Setup is the first card

- Status: Accepted
- Date: 2026-11-27
- Affects: core, program, screens, guide, resources, mailboxes
- Specs: `specs/03-the-core.md`, `specs/06-resources.md`, `specs/07-channels.md`

## Context

A fresh install opens on forms. A person who does not know what an IMAP host or an environment
variable is cannot get to the first card. The app needs a guide, and the guide needs to be a
character in the app, not a separate wizard.

The first mile has a circular dependency: the model cannot set up the model. The guide therefore
cannot be model-driven from the first turn.

A card already holds a conversation, a doer, a state, a history, a result, and the person's yes.
That is the shape of setup.

## Decision

1. **The first-run experience is one card.** On first run, with no provider, no mailbox and no
   character, the app seeds one card, "Set up Thread Flow". It is the first thing on Home and the
   person lands on it. The seed happens once; a marker in settings means it never returns.

2. **The Concierge is its doer.** The Concierge is a built-in character template shipped with the
   guide. It is the same persona throughout: a calm person who asks one thing at a time and checks
   before moving on.

3. **The steps are a checklist in the card's notes.** The steps are `email`, `model`, `character`,
   `test-card`. Each holds a status (`asking`, `staged`, `applied`, `tested`, `failed`) and the
   facts the Concierge learned. The card's view shows the checklist, the conversation, and the
   staged change. The steps are not separate cards.

4. **The first mile is scripted.** The email and model steps run without a model: templates,
   retrieval, and the connection tests. When a provider answers, the Concierge's model takes over
   for the character choice, the test card, and free text. The scripted and model-driven turns are
   the same card and the same conversation.

5. **Only a test advances a step.** A mailbox step passes when the mailbox reads; a model step
   passes when the provider answers `/models`; the character step passes when the character is
   enabled and assigned; the setup ends when the test card is accepted. The model's words are never
   the authority.

6. **The card is the tutorial.** The setup card exercises the core workflow in public: draft, doer,
   ask and answer, a proposed change and the person's yes, a test, a reported result, and the
   person's acceptance. A person who finishes setup has seen how Thread Flow works.

7. **The core grows by one generic tool and one bridge.** The Concierge needs to inspect, stage,
   apply and test settings. That is one `settings` tool, permission-gated by a `configure` kind,
   proposed by default. Knowledge is an MCP server in the guide; the core gets a generic
   external-tool bridge, not provider facts, steps, or secrets. No UI logic enters the core.

## Consequences

- No setup form. The person answers questions and approves a diff.
- Progress is durable: the card and its session resume after a restart.
- The write path is audited by the ordinary permission checks; setup cannot silently change settings.
- The guide owns the Concierge template, its words, its knowledge, and its update cycle.
- The setup card must be excluded from the ordinary attention and list once it is done, and must not
  be counted as the person's real work.

## Alternatives rejected

- **A wizard screen with its own state.** It would duplicate the task model and lose the
  conversation, history, and restart behaviour the app already has.
- **One part per step.** It fragments one conversation into four runs and adds four cards for four
  configuration actions.
- **The guide outside the app.** It would keep the Concierge out of the product and make setup a
  second application.
- **Model-driven from the first turn.** The model is what is being set up.
- **An exact provider lookup.** It fails on the provider nobody wrote a row for; retrieval and
  discovery are the path.

## Open

- The setup card's doer before a model exists: nobody, the person, or the Concierge in scripted
  mode. The choice is made when the seed is built.
- Where the seed runs: the program at first start, or the core when it meets an empty registry.
- How the card is marked as the setup card so the list, the attention rail, and the status screen
  treat it as the guide and not as work.
