# 0024. One home for each fact, one door to a model

- Status: Accepted
- Date: 2026-12-15
- Supersedes: 0021 in part (asking a weave on a timer; weaves at an address; a weave's own screen)
- Affects: server, service, persistence, inference, `crates/walk`, screens; and the repositories
  `stol` and `weave-design-loop`
- Design: `design/data.md`

## Context

The parts were built one at a time, with no design of the data between them. What that left:

- Two programs speak to the model provider, each with its own key handling, limits, retries and
  cost records: the inference crate, and design-loop's shell commands. The walk-through is a
  third caller with its own settings.
- design-loop keeps replies, locks, costs, rate limits and CI results in files, because a command
  had nowhere else to put a fact. A CI result kept by issue number was read again by a later
  record for the same issue.
- Thread Flow asks each weave on a timer whether a record moved. `stol` can already tell an
  address. Decision 0021 refused that because Thread Flow took no request from a weave.

## Decision

1. **`design/data.md` names the one home and the one writer of each fact.** A change that keeps a
   new fact adds its row there first.
2. **Thread Flow has the one door to a model.** A weave's command asks the door over loopback and
   holds no key.
3. **The key is entered in the app's own field and kept in the device's keychain.** It is never
   asked for by a character (`policies/models.md`, Asking 7). Until that field and the door for
   weaves exist, the key is in the file `env` in the data folder, and a weave's commands do
   receive it.
4. **`stol` tells Thread Flow.** The timed asking goes.
5. **Thread Flow runs every weave it knows.** Adding a weave by address goes.
6. **The screen of one weave goes.** A person looks at work, and work is a card, which already
   shows its record. Which weaves there are, and whether one is in trouble, is a row in Settings.

## Refused

- **The key in each command's environment.** Simple, but every command of every weave would hold
  it, and limits and costs would still be counted in two places.
- **A shared library for calling a model.** Weaves may be written in any language, and the key
  would still leave the app.
- **A model call as a feature of `stol`.** `stol` runs commands and knows no provider.
- **Keeping the timed asking beside the events, as a safety net.** Two ways to learn one fact. One
  read at each start covers what was missed.

## Consequences

- A weave that calls a model works only when Thread Flow runs it. design-loop's scripts for
  running and comparing models on its own go.
- Thread Flow's loopback HTTP takes two new kinds of request, from a weave it started. Each needs
  that weave's token; a token is made at each start, held in memory, and handed to `stol` in its
  environment.
- **Risk:** an event lost while both programs run leaves a card waiting until the next start.
  `stol` logs a failed delivery. If that is seen to happen, the answer is for `stol` to deliver
  again, not for Thread Flow to ask.
- **Risk:** any process of the same user can read a child's environment, so the token keeps out
  mistakes and other users, not a hostile program running as the person. That program could not
  read the key from it, and the daily limit bounds what it could spend.

## How it will be known to hold

| goal | check |
|---|---|
| The key is in one place | a test starts a weave with a key set and finds the key in no child's environment, no record and no log |
| One caller of a provider | a structural test: only the inference crate names a provider's address; only the door constructs it |
| No timer asks a weave | the loop and its schedule are deleted; a test counts the reads: one per event, one per start |
| The daily limit holds for all callers | a test spends from a character and a weave and sees one total |
| No old result is read as new | design-loop: one issue sent twice, the first with a failed CI |
