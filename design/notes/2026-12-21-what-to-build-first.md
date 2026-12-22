# What to build first

Written 2026-12-21. It proposes what Thread Flow is for, which parts of it come apart, and what the
loop should build first. It follows the owner's reflection that making Thread Flow build Thread Flow
put the hardest possible target first — and put the model choice on the critical path, because the
aim was to stop paying a hosted provider.

It resolves with `2026-12-15-mvp.md` (the path), `2026-12-21-driving-the-app.md` (the proof: the
recording, the story, the spine, the two tiers), `design/decisions/0031-a-card-is-a-task.md` (a card
is a task, and may go through more than one weave), and `2026-12-17-local-model.md` (what the local
models actually do).

## What it is for

Three things, and they come apart cleanly.

1. **The ledger.** A card is a task: who asked, who does it, which moves are allowed from each state,
   what the terms are, what timers run, what evidence stands behind a claim, and whose turn it is.
   Almost nothing else in the world has this, and it is what makes a fleet of doers legible —
   whether the doers are people the owner hires or models.
2. **The weaves.** A weave is a versioned, checkable process: states, each with a kind of rest or a way
   out, a reading that is a pure function of the weave as written, and a `why` on every state. It is
   how work becomes checkable rather than judged. A formal check is among what a weave can implement;
   it is not what a weave is, and "gate" — the owner's plain word for such a check — is deliberately
   not a term here (ADR 0031, "On the word \"gate\"").
3. **The doer.** Swappable by design, and the least interesting of the three. Once the ledger and the
   weaves hold, a doer is a component: a person, a hosted model, a model on the device.

"An AI that builds my software falls out of it" is true in this sense: because the doer is a
component, the interesting asset is the process around it. That is also why the local-or-hosted
question should be survivable rather than load-bearing.

## What the dogfood target got wrong

Thread Flow as the first customer stacked three hard things on one experiment:

- the target was a Rust monorepo with specs, mutation tests, a house style, and three operating
  systems — close to the hardest set of checks that exists;
- the loop's quality became invisible, because its output was entangled with Thread Flow's own
  progress rather than measured against something small;
- and the goal of not paying a provider put the model choice on the critical path, so the first
  experiment had to work on a 16 GB card.

## The split that follows: a brain and a hand

Not "local or hosted" — which role local can hold. Measured on this desk, 2026-12-21:

- `qwen3-coder:30b` is a decent *hand*: it writes code, and it emits tool calls.
- It is a poor *brain*: against the card maker's cases it never routes a code-changing wish through
  the design-loop weave (fails 3 of 3), and on the investigate-and-fix wish it explores until its
  bound and returns no card. Prompt changes were measured and were neutral — it is competence, not
  wording.

So the economics point the other way from the original aim: the planning tokens are few and decisive
and are worth paying a hosted provider for; the code-writing tokens are many and mechanical and are
what is worth moving onto the device. A hosted brain with a local hand costs a fraction of either
extreme, and does not bet the product on a 16 GB card.

## The first target: one web page, with its checks

A web page is the right first target for one reason above the others: **its checks are objective,
cheap, and already within reach.** Fetch it, assert the heading, submit the form, check the answer was
kept, assert the console is clean. Failure costs nothing. And it is the shape of what gets sold —
"services that back apps I sell".

Candidates, compared:

| target | its checks | why not first |
|---|---|---|
| one web page, one form | HTTP status, DOM assertions, a form post, no console errors | — (this one) |
| a small API service | a request and its response | the checks are easy, but the page shows the owner the result |
| a CLI tool | run it, check the output and the exit status | least like what gets sold |
| a check, written by the loop, for itself | it runs against a known good and a known bad | the most Thread Flow-native, and the most circular — a second target |

Narrow it deliberately: **one page, one form, served on the loopback address, one set of checks.**
Not a site, not a deploy, not a database. DNS, a host, TLS and a real domain are a second step with
their own credentials and failure modes, and they add nothing to what the first test proves.

The checks, in words the person can read and a test can assert:

- the page answers; the heading says what the brief said;
- the form posts, and the answer is kept where the brief said;
- the console reports no error;
- and the page has not changed when nothing changed (the same fetch twice, byte for byte after the
  parts that legitimately vary are set aside).

Playwright is already in this repo (`app/screens/e2e`, run by `cargo xtask test screens`), so the
machinery exists; the first set of checks is a smaller copy of it pointed at another folder.

## What the first test proves, and what it does not

**Proves:** a sentence becomes a card; the card goes through its weave; the weave's record rests; the
doer does the work on a branch; the person accepts; and the whole run's spine is green in CI and
inside its envelope on the desk. That is the loop, end to end, on something small enough that a
failure names one thing.

**Does not prove:** that the loop builds anything worth selling; that a local hand is good enough to
ship; that deploy works; that the ledger's coordination is useful with more than one doer. Each of
those is its own experiment, and each is cheaper once this one holds.

## The first three tasks

| # | size | lane | task |
|---|---|---|---|
| `B1` | XS | `first-target` | **The checks, written once and aimed at a folder.** Not a chosen page: the artefact is a set of checks that take a working folder and a brief, so the same ones run against a throwaway page now and against a real site later without being rewritten. Write the brief as the person would say it in one sentence; write the checks as a list a person reads (the four above); then build a throwaway page by hand — small, static, one form that posts to a file — and make the checks pass against it. Nothing in the checks may name that page: the heading text, where the form posts, and what "unchanged" means all come from the brief and the folder. This is the known good. Output is the checks, the brief, and the throwaway folder. No model, no loop. |
| `B2` | XS | `first-target` | **The known bad, and the checks that catch it.** Break the throwaway page in three ways that matter — the heading drifts from the brief, the form posts nowhere, a script throws — and show the checks fail on each, naming which one failed. A check that cannot fail is not a check. |
| `B3` | S | `first-target` | **The first run of the loop at the small target.** With B1 and B2 in place: the brief becomes a card, the card goes through its weave, a doer makes the page on a branch, the person accepts, and `cargo xtask story` tells that story. Choose the brain and the hand deliberately and write down which was which (the split above). Keep the recording. The first run may use B1's throwaway folder; pointing the loop at a real site afterwards is a swap of the folder, not new work. Acceptance: the spine of `2026-12-21-driving-the-app.md` section 4 is green for this run, the story names every step, and the checks that decided the accept are B1's own. |

## Questions still open

- The target is input, not a choice, and it is never a property of the card. A card holds what is
  asked, who does it, what it needs and how it is judged — and no folder (`Task` in
  `crates/domain/src/task.rs`). The folder is the tree the characters may read and change, and the
  place a card's *run* holds while it is in flight; the gate and merge entries are the only place a
  card and a folder meet, and they are about code cards. So `B1` writes checks that take a folder
  and a brief, and `B3` aims the loop at whichever folder it likes. The owner's words, 2026-12-21:
  "test with a page that is mine, and I'll sort the hosting question later."
- Which host, and when: the deploy step is deliberately out of the first target, but it is where the
  "services that back apps I sell" value shows. Later, not first.
- Whether the first run happens in the app or only over the protocol. The app is the person's view;
  the protocol is the test's.
- Who writes the checks: the person, by hand, until checks the card maker writes are trustworthy.
  This note assumes the person writes the first ones.
- Whether the local hand runs under `ollama` through the same door as the hosted brain, so the split
  is one setting rather than two code paths. It should be; nothing in this note depends on it.

## What this note does not settle

- It names no spec change, and it proposes no new port.
- It does not choose the hosted brain or the local hand by name.
- It does not decide what is sold, or to whom — only what gets built first.
