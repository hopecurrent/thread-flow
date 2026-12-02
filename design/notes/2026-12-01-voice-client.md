# Report, Dec 1, 2026: the voice client, the window, and the primitives

**Status.** Proposal. This records a design conversation with the owner and the work it implies.
It changes no rule. `specs/08-voice.md`, `design/seams/voice.md`, and 0021 are the drafts it
proposes.

**Reader.** The owner, deciding whether to accept.

## What the owner asked

- The owner works 1–2 hours a day, cannot stay at a screen, and wants to drive the build by voice.
  Not a couple of hours off-screen: most of it.
- The work is design phase, and it is mostly communication. Many cards in flight; the owner creates
  every issue, with a model writing the words from the owner's intent.
- The owner is the oracle, not a generator. The system should spend the fewest possible of the
  owner's words.
- The owner says yes by accident, sometimes.

## What the owner rejected

- A choice among four options. Option generation is a weak model behaviour, and a selection hides
  the axis the model got wrong. A correction is three words and names the axis.
- Asking for a theory of consciousness to find good questions. The owner said plainly this is not
  available.

## What the conversation settled

**The stab.** A dependency graph over the decisions in a card. The question worth asking is the one
at a node with many unsettled descendants: `Does anything retry?` is one word and settles six
things; `What should the retry policy be?` is thirty words and settles one. Ranking by unsettled
descendants is arithmetic on a graph, not a model of a mind, and it is what replaces one.

**The window.** Ninety seconds, four beats: enter, focus, ask, close. A machine that cannot fit in
25 words has not done the work.

**The primitives.** Eight, closed by one-artifact-each. Two primitives that write the same thing are
one primitive. `retract` was added when the owner said they say yes by accident; it is the only
asymmetric verb in the set.

**Confidence.** Not a dashboard, a clause at the decision point. It decides whether to ask at all,
never what to ask.

**Nothing needs you** is a first-class answer, not an empty state.

## Where the drafts diverge from what exists

**0020 is accepted and says the opposite of one thing here.** It says a notice carries no card body
and no model text. That was right for a wrapper with a screen: the shell has the card, so a notice
only says *that* something arrived. A wrapper with no screen has nothing to fall back on. 0021 is
proposed to supersede those two clauses and keep the third — no key — which is the one that matters
for a lock screen. The attention set stays a pure function and the identity stays
`(card, rule, at)`.

**`no reason given` is the defect.** `sessions.rs` already writes a fault with a reason and defaults
to `no reason given`. The slot exists and is empty. The work is to fill it, not to add one.

**`exchanges()` is the ore.** Every card already carries its question and answer pairs in one
append-only log, with `Decided` and `Audit` beside them. Brain mining is: replay the exchanges, find
what is still unsettled, ask the next thing. The substrate exists.

## What nobody has verified

- That a person can hold one thread per window for an hour. The whole design rests on it and no
  fixture can test it.
- That `say` at 25 words is enough to be understood with no screen. It may be too tight; the count
  is a guess.
- That a belief graph is derivable from a dump without a model. Extraction may need one, which is
  the one place a model would touch the graph and not only a draft.
- Whether any of this improves the owner's day. There is no baseline.

## What waits for the owner

1. **0021 — accepted 2026-12-01, and `specs/03-service.md` amended in place.** The phone wrapper and
   the `verdict` window are no longer blocked on a decision. What is left is content: a cause has
   nothing to carry until the fault reason exists, which is the first issue.
2. **The numbering.** `specs/08-voice.md` uses 08, which is the gap in the specs table. Confirm it
   is the intended number and not a reserved one.
3. **`retract`'s window.** How long a retraction is allowed. Unspecified on purpose; a number in the
   spec would be a policy the owner has not set.
4. **The word budget.** 25 for the machine, 3 for the person. Numbers to reject, not to obey.

## The issues

Drafted in the issue gate's fields. None is in the ready pool; none has been checked by the
deterministic reader or the issue bot.

---

### A fault says where it failed, and a person can be told

- **not ready.** It names the wrong subject. `check`, `exit`, and `attempts` came from loom's
  `.loom/checks` and its two-attempt rule. thread-flow has none of the three: a fault is
  `{ at, part, card, text }`, `part` is one of `Store Session Audit Source Host Run`, and `text` is
  what the host said, cut to 1000 bytes. Six questions below must be answered before this is a brief.
- **target:** thread-flow
- **base:** main
- **surface:** `crates/service/src/sessions.rs`, `crates/protocol`, whoever builds a `Fault`
- **dependencies:** none; a decision, not a dependency

## What is unclear about the first issue

1. **Is a fault for the person or for the log?** `text` is cut at 1000 bytes, which is a log-sized
   artefact and an unspeakable one. Is the spoken rendering a second field, or a classification?
2. **Does a fault gain a `kind`?** `part` says where. A person asking what happened needs to know
   which of a small set it was — the host was unreachable, the model errored, the run overran, the
   session could not be written. A closed set is what makes a sentence deterministic.
3. **What is absence?** Today absence is the string `no reason given`, written into `text`. It is
   indistinguishable from a host that said those words. Does absence become `None`?
4. **Which failure is the cause?** `last_failure` reads a fault entry or, failing that, the last
   model request's `errorMessage`. Both may be present. The precedence is unstated.
5. **Does truncation survive into the notice?** A 1000-byte cut lands mid-sentence. If `text` rides
   the notice, a wrapper may speak half a sentence and stop.
6. **Where does a fault live?** `Fault` is protocol, not domain, and `card` is optional, so cardless
   faults exist and can never raise a notice. Is that intended, or does every fault belong to a card?

Question 2 is the one that decides the issue. Everything else follows from whether a fault is
classified or only described.

### Retract: a person undoes an entry their answer wrote

- **target:** thread-flow
- **base:** main
- **goal:** an entry the person's own answer wrote can be retracted while the card has not moved
  past it, and the graph after the retraction equals the graph before the entry.
- **definition of done:** a retraction is an entry of its own; the graph compares equal; a
  retraction after the card moved on is refused with a reason; a second retraction of the same entry
  is refused.
- **verification:** a test that applies an entry, retracts it, and compares the graph to the one
  before; a test that refuses a late retraction.
- **non-goals:** no undo of a retraction. No window length in this issue. No voice.
- **surface:** `crates/domain`, `crates/service`
- **dependencies:** none
- **proof plan:** none.

### The window: one primitive, one card, one sentence

- **target:** thread-flow
- **base:** main
- **goal:** a client can ask what now and receive a window as `VOICE-window`, `VOICE-one`,
  `VOICE-say`, `VOICE-would`, and `VOICE-nothing` define it.
- **definition of done:** a `Window` view exists in the protocol; `say` is composed without a model
  host reachable from the call; the empty case returns a `defer` with a sentence; a test asserts no
  `say` exceeds 25 words over the fixtures.
- **verification:** a fixture per primitive; a property over the existing cards; a check that the
  selection call takes no model host.
- **non-goals:** no microphone, no speech, no notification change, no belief graph beyond what the
  cards already hold.
- **surface:** `crates/protocol`, `crates/service`, `design/seams/voice.md`
- **dependencies:** the fault reason issue, for the `verdict` window.
- **proof plan:** none.

### The primitive is chosen by a pure function, and the set is closed

- **target:** thread-flow
- **base:** main
- **goal:** which of the eight primitives applies is a pure function of the card, the attention set,
  and the belief graph, and two primitives cannot write the same entry kind.
- **definition of done:** selection is a function with no IO and no model; a test fails when two
  primitives are declared to write the same entry kind; one fixture per primitive including
  `defer`.
- **verification:** the closed-set test, and the per-primitive fixtures.
- **non-goals:** no ranking across cards. No belief graph construction.
- **surface:** `crates/service`, `crates/protocol`
- **dependencies:** the window issue.
- **proof plan:** none.

### A notice may carry a cause

- **target:** thread-flow
- **base:** main
- **goal:** a notice carries an optional cause, and the identity of a notice does not change.
- **definition of done:** the `Notify` record gains an optional cause; `(card, rule, at)` still
  dedupes two notices with the same cause and with different ones; no key appears on either side; a
  wrapper may ignore the cause.
- **verification:** a round trip that keeps the cause; a dedupe test with two causes; a test that a
  key placed in a cause is refused.
- **non-goals:** no phone adapter. No amendment of 0020 beyond what 0021 says.
- **surface:** `crates/ports`, `crates/protocol`, `crates/service`
- **dependencies:** the fault reason issue. 0021 accepted.
- **proof plan:** none; no secret is introduced, and the no-key half of 0020 stays.

### Speech for the ten attention rules

- **target:** thread-flow
- **base:** main
- **goal:** each `ATTN-*` rule has one sentence in the window's form, and the sentence is
  deterministic.
- **definition of done:** a table in the spec, one sentence per rule; a test per rule against a
  fixture card; the sentences fit the word budget.
- **verification:** the ten fixtures, and the word count.
- **non-goals:** no audio. No speech synthesis. No changes to the rules themselves.
- **surface:** `specs/08-voice.md`, `crates/service`
- **dependencies:** the window issue.
- **proof plan:** none.
