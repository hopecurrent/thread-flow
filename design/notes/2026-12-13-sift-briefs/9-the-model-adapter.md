---
date: 2026-12-13
state: ready; its paid run waits on the owner's key
size: S
blocked-by: [7]
waits-on: [the owner's key, for the paid run only]
touches: [sift/adapter/ask-model (new), sift/adapter/ask (new), sift/test/adapter, sift/README.md, sift/scripts/try-sift]
---

# 9. The model adapter

`sift/lib/ask` hands one request to the command line in `SIFT_ASK`. Until now that is a stand-in.
This brief builds the real one. A builder proves it against a stand-in for the model's address and
never makes a paid call.

## What to build

**`adapter/ask`**, the command `SIFT_ASK` names for a real run. It takes sift's request on stdin
(`model`, the NAME of a setting; `system`; `user`; `max_out`; `schema`) and answers as the
contract says: the reply on stdout, exit 0 answered, 3 wait, any other failed.

- It builds one chat-completions request: the model the setting holds, `system` as the first
  message and `user` as the second, `max_tokens` from `max_out`, and JSON output asked for.
- **The call goes through a copy of the design loop's `lib/ask-model`**, as `adapter/ask-model`,
  with the commit it was copied at written at its top. What that file already does is kept and
  not written again: an answer is never paid for twice, one call for one text, a cost row for
  each call, a daily limit. Its names are changed to sift's (`SIFT_DATA`, and the limit is
  `SIFT_CAP`) and nothing else. Its exit for "over the limit" becomes this adapter's exit 3.
- **The address and the key are settings**, so the same adapter serves OpenRouter and DeepSeek's
  own address: `SIFT_API_URL` and the variable `SIFT_API_KEY`. No address is written in a file
  but as the README's example of what the setting may hold.
- **Thinking is turned off for the decider**, and for the reader unless `SIFT_READ_THINKING` is
  set. How that is asked for differs by provider. Read each provider's own documentation for it
  before writing the request, and cite the page and the date read in a comment and in the README.
  What it takes goes in a setting, `SIFT_NO_THINKING`, a JSON object merged into the request, with
  the documented value for each provider written in the README. If a page cannot be read, say so
  in the README and leave the setting empty by default.
- **The cap is held before every call**, here, by the copied file's limit. `scripts/try-sift`'s
  own check between ideas stays as a second guard.

## Done when

- Against a stand-in address that answers as a chat-completions endpoint does, `adapter/ask`
  returns the reply's JSON, and the same request a second time makes no call.
- A reply that is not the JSON asked for fails.
- A cost row is written for each call made and none for a stored answer.
- A call that would pass `SIFT_CAP` is not made, and the exit is 3.
- The request sent holds what `SIFT_NO_THINKING` holds.
- `test/sift` still passes with the stand-in for `SIFT_ASK`.

## Not verified by this brief

Any real provider. The first paid run is the owner's, through `scripts/try-sift`.
