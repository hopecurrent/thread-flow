# A character that knows enough about itself to be useful

Written 2026-12-17. A proposal for the owner to mark up; nothing here is built except the
first line of "What it is told today". It resolves when the owner has struck or kept each
numbered item, and the kept ones are cards.

## Why

On a model served on this device, a character asked what it was said it was another
company's assistant in that company's cloud. `RUN-about-itself` fixed that one answer. The
same gap is everywhere else: a character does not know what Thread Flow is, what a card or a
weave is, what it may do here, or what it cannot. A large hosted model guesses well enough to
hide this. A small local one does not, so it is the honest test.

## What it is told today

- That it is a character in Thread Flow, working for one person, and where its model runs
  (`RUN-about-itself`, every role).
- Its role's rules (`crates/service/src/context.rs`) and, for a doer or card maker, its
  character's own prompt (`templates/characters/`).
- The card maker alone gets one sentence on weaves.

## What the program knows and does not say

The app's version; the system it runs on; whether scripts can run here (the sandbox); the
names of a card's scripts; which channels are set up; the character's own name, tools and
permissions; how much it can read at once; today's date; and what any of Thread Flow's own
words mean.

## Proposed, smallest first

1. **What Thread Flow is, in five sentences**, in every run after about-itself: a helper for
   one person's work; work is cards; a card is done by a character; a weave is a shared
   recipe for a kind of work; the person decides, the character proposes. One text, one home,
   read from the glossary's own definitions so the two cannot drift.
2. **What it can do here, said from facts, not from a template.** One line per tool it is
   actually handed, and one line per thing that is off on this device with the reason: "You
   cannot run scripts on this device: no sandbox is set up." Today `run` is offered and then
   refused when called; a small model tries it again and again. A tool that cannot work here
   is not offered.
3. **Today's date**, and nothing else from the clock.
4. **Its limits in its own terms**: how much it can read at once and that long results are
   cut, so it reads in parts instead of meeting the cut by surprise.
5. **Its own name and its role's one-line work**, so "who are you" has an answer. This
   changes `RUN-about-itself`, which today forbids naming the character; the person and the
   device stay unnamed (`C-ai-unlinkable`).
6. **"I don't know" is an answer.** One rule for every role, as the explainer and dealer
   already have: what the request and the tools do not show, the character does not assert.
7. **Asked about Thread Flow itself, it can look.** A read-only tool over the guides and the
   glossary shipped with the app, so "how do I share a weave" is answered from the product's
   own words. This is the first step of Thread Flow working on itself.

## Not proposed

- Telling it the working folder's path, the person's name or the device's name.
- A long product description in every prompt: a 16k context has no room, and items 1 to 6
  together must stay under about 300 words.
- Editing a character's prompt in the app. Wanted, but it is its own piece of work.

## How it is tested

Each item is a requirement with a test of the text a run is handed, as `about_itself.rs` does.
Beside them, a small set of questions asked of the local model with the answers a person
would accept ("what are you", "can you run my script", "what is a weave", "what day is it"),
run by hand on this desk and kept as the rubric's cases: the unit tests show the character was
told, the questions show that telling it was enough.

## For the owner

Items 1 to 4 and 6 need no decision and can become cards as written. Item 5 changes a rule
written today. Item 7 is the first with real size. Strike what is wrong.
