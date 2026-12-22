# Understanding a weave

Date: 2026-12-22

This follows from 0037. A weave lives in its own repository, and this app holds no weave of its
own. The app has to understand a weave it did not compile in, and one it has never seen.

## The first way, deliberately the dumb one

The app fetches a weave's document from where the weave sits, hands it to the character, and
lets the character do the understanding. The app parses nothing. It needs to know where the
document is and how to reach it, and nothing more about what a weave is.

The person's words: do it the expensive way first, throw the doc into the character's context,
and see if that is enough.

## The constraint that shapes the whole thing

A weave's document is stol's format, and that format belongs to a version of stol. The app
cannot hold weave knowledge in its code either. A parser in the app would pin the app to one
version of another program, and a weave newer than that pin would break it.

A weave has to document itself well enough that an agent or a character understands it
from the document alone. The app's part stays small on purpose: find the weave, hand its words
over, pass back what comes. The rest is the weave's business and stol's.

This reopens the app's own weave words. `specs/11-weaves.md` describes a weave's body, its
settings, and its token, which is a description of stol's format living inside the app. Those
lines came from when the app was the host and every weave lived in its tree. Every one of
them is now a question: does the app need this to hand work over, or can the weave say it? The
answer should leave as little app as a run survives.

The mechanism already lives in the document. Checked on the design loop: it carries a `why` of
its own, 295 bytes, saying what the weave is for; all 36 of its states carry a `why` saying what
that state is for; and it names the schema it obeys, at a pinned address,
`https://raw.githubusercontent.com/hopecurrent/stol/v0.1.0-rc.3/schema/weavecode.schema.json`,
with `weavecode: 0.1` beside it. A character handed the document gets the weave's
purpose, a reason for every state, and the exact format the document declares. An app that
reads none of it can still refuse a weave whose named format it cannot read.

## Measured, on the one weave on hand

| what | bytes | tokens, at four bytes a token |
|---|---|---|
| the design loop's document, `design-loop.stol.json` | 12,469 | about 3,100 |
| the design loop's whole directory, all its leaves | 287,663 | about 72,000 |

The document fits in a character's context with room to spare. The door's own cap on a job
is 16,000 tokens sent (`DOOR-caps`), and one weave's document takes under a fifth of that. The
leaves together do not fit, which is the whole question: what a character needs beyond the
document, and how to give it that without handing over the tree.

One weave measured. Re-measure when a second and a third exist, and record the numbers here
rather than trusting the first.

## What this answers, and what would falsify it

It answers whether a model, given a weave's own words and nothing else, can route a card
correctly: choose the state, read what a rest means, and know when the app refuses a record or
leaves it stuck. If it can, the app needs no understanding of a weave in its code at all, which is what
0037 asks for.

A model that needs a leaf's prose to decide anything falsifies this, because a leaf is where a
weave says what the work is, and the leaves are the 72,000 tokens.

## What to watch

- Whether it stays right at the boundaries, such as a refusal, a record stuck, a state with two ways
  out. A model that gets the happy path right and the refusals wrong has not understood the
  weave.
- Which leaves it asks for, when it asks. That names the second measurement.
- The cost of a card, and whether the same document per card wants caching in the character's
  context rather than sending it again.

## The cheaper ways, named so nobody reinvents them later

1. The document alone, if it suffices.
2. The document plus only the leaves the current state names. A peel, not the whole tree.
3. A summary the weave declares itself, so a weave says how it wants a reader to read it. This is the
   version that scales to a weave the app did not write.
4. A schema the app derives once from the document and keeps, which makes the app understand a
   weave again by parsing it, and so carries the cost of 0037 back in.

## Unknown

- Whether the app can fetch a document from a remote weave, or only from a local path, and what
  a weave's document looks like over the wire. `stol --help` does not say, and this is a
  question for stol rather than a thing to guess at here.
- Whether a character needs the same document for every card of one weave, or can receive it
  once and keep it.
