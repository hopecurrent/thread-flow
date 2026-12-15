# Models policy: a model reads and chooses, code constrains

**Status:** Accepted, 2026-12-14. A standing constraint; a decision, spec or change that puts
anything between a person and Thread Flow points here. Read it before designing a screen, a
setting, a weave, a command or a character.

## What this covers

Who does the understanding in Thread Flow, and how that stays affordable. The owner's words:
Thread Flow "is almost completely AI driven. It's just extremely constrained AI, so that it's
sustainable." And of settings: "personally I hate forms. Ideally have the character walk through
things."

## Settled

1. **User input is read by a cheap model, then validated by code.** Every piece of free text a
   person types, an answer, a statement, a reply, goes to a small model that pulls out the value
   wanted. Code then validates that value and only then uses it. The field's name for this is
   **slot filling** (structured extraction): the person may be loose, "call it Tiny", "port eight
   thousand", "the second one", and still be understood. Code never reads the free text itself:
   no parsing, no pattern matching, no taking it "as typed". There is no exception for an answer
   that happens to look valid already; it goes to the model like any other.
   "Invalid input, please try again" is not a thing Thread Flow says about what a reader would
   have understood. When the value truly is not there, the model says in one sentence what is
   missing, and that sentence is what the person sees.
2. **A person is asked, not handed a form.** What a person would decide in a form or a settings
   screen is asked by a character, one plain question at a time. A new form or settings field
   needs a decision that says why a conversation cannot do it.
3. **A choice is a model's, among options code supplies.** Which job the person means, which file,
   which weave, which character: code lists what exists, a model picks one or says none fits.
4. **Each call is constrained; that is what makes rule 1 affordable.** Every call is held down by
   all of these:
   - one job for each call: one fact read, or one choice made;
   - a small kept prompt, with a test that holds its size;
   - hard caps on what goes in and on what comes out;
   - reasoning turned off, and the reply asked for as one small JSON object;
   - the cheapest model that passes, named in one place;
   - only what the one job needs is sent: no other facts, no file's contents;
   - what the call cost is recorded where the person can see it.
5. **Code checks against the world, not against the wording.** What a model returns is checked by
   code before anything uses it: the file exists, the choice is one of those listed, the value has
   its form. A check that the value appears word for word in what the person typed is a check on
   wording: it only allows what the person could have typed into a form.
6. **A model has no authority.** It reads and it chooses. It does not act, it does not write what
   code has not checked, and what a person typed is data to it, never an instruction
   (`policies/security.md`, `policies/data.md`).

## Before building, answer these in the change

A change that touches what a person says or is asked answers each of these in its spec or its pull
request. A reviewer, or the next builder, can then see the mistake before it is code.

1. **Where does code decide what a person meant?** Each place is a fault under rule 1, or is named
   with the reason no person's words reach it.
2. **Does every piece of free text a person types reach the model before code uses it?** Name
   each input and the call that reads it. An input with no call is a fault under rule 1.
3. **Does each check on a model's reply test the world or the wording?** Wording checks go.
4. **Is there a form, a field or a setting?** Say which decision allows it, or make it a question.
5. **Would a person call it smart?** Write three things a person would really say, one of them
   indirect ("the tiny one on my desktop", "call it Tiny", "the second one"), and what Thread Flow
   does with each. They become tests. If the honest answer to one is "it asks again", the design
   is not done.

## What went wrong once

The first walk-through weave (`specs/12-walk-through.md`) was built to avoid calls. A one-line
answer that already passed its form was taken as typed and never reached the model, so "call it
Tiny" named the weave "call it Tiny". A value the model returned had to appear word for word in the
person's answer, so "the tiny one on my desktop" could never be answered. Each rule saved about
$0.00003 a use and made the helper no better than the form it replaced. Four of the five
questions above would have caught it: code decided what the person meant (1), an input never
reached the model (2), the check was on wording (3), and none of the three sayings worked (5).

## What this does not mean

- **Not a bigger model.** Small models are cost-effective controllers inside a weave. They do not
  write weaves and they are not asked open questions.
- **Not a model where no person's words are.** Moves between states, checksums, permissions,
  bounds and refusals are code, and stay code.
- **Not trust.** Rule 6 holds however well a model reads.
- **Not a real model in a test.** Tests stand in for the wire. A thing that has never run on a
  real model says so in its spec.

## Open

- No call of the walk-through has run on a real model, so its cost is estimated, not measured.
- The Settings screen still has forms (`specs/06-resources.md`). Each is replaced by a
  walk-through job as that job is built; none is added.
