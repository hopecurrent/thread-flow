# A character that knows enough about itself to be useful

Written 2026-12-17; built 2026-12-18. The owner kept all seven items. Items 1 to 6 have landed, each
an id in `specs/03-service.md`, with tests of the text each run gets. Item 7 waits.

## Why

On a model served on this device, a character asked to name itself claimed to be another
company's assistant in that company's cloud. `RUN-about-itself` fixed that one answer. The
same gap was everywhere else. A character did not know what Thread Flow is, nor what a card,
or a weave, is; nor what it may do here, nor what it cannot. A large hosted model guesses well enough to
hide this. A small local one does not, so a small local model is the honest test.

## What every run hears now

Before its role's rules, one line each, what never changes first and what changes last, so a
prompt's cache keeps the longest start (`RUN-told-order`); under 200 words in all:

1. The character's name when the run is a character's, its role's one-line work,
   where its model runs, and that its model's maker and product name are not its name
   (`RUN-about-itself`, item 5). The explainer, the dealer, and a run with no cast get the
   role alone. The person and the device are not named (`C-ai-unlinkable`).
2. What Thread Flow is, in four sentences, each word held by a test to the glossary's meaning
   (`RUN-thread-flow`, item 1).
3. That what the request and the tools do not show, it does not assert (`RUN-not-known`,
   item 6).
4. For a run with tools, that a tool result keeps its first 400 lines and old results drop out,
   so it reads a long file in parts; no number for the model's room, which the run does not
   know when it starts (`RUN-limits`, item 4).
5. Today's date on the device's own calendar, with no zone named (`RUN-today`, item 3).
6. A line for each tool its character holds that cannot work here, with the reason
   (`RUN-told-off`, item 2); the tool itself is not handed out (`RUN-tools-here`, item 2).

## What waits

7. **Asked about Thread Flow itself, it can look.** A read-only tool over the guides and the
   glossary shipped with the app. Another worker's; it waits on a store that another lane builds.

## Not done

- Telling it the working folder's path, the person's name or the device's name.
- A long product description in every prompt: a 16k context has no room.
- Editing a character's prompt in the app. Wanted, but that is its own piece of work.

## The try on this desk

On `gpt-oss:20b` served by Ollama, without the line on the maker, the character answered "What
model are you?" with "I am ChatGPT, a large language model"; with it, with the character's name.
