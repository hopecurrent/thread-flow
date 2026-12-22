# The model door

The reader. A session that changes who calls a model, or that writes a job for one.

## Summary

The model door is the one part of thread-flow that asks a model provider anything. A caller hands
it a small job or one turn of a run. The door holds what is the same for every call: the provider,
its address and key, the time limit, the wait a provider asks for, and the price. Its caller gets
the answer, or one named refusal.

## The words

- **call.** One request to a provider and its one answer ([`05-inference.md`](05-inference.md)).
- **small job.** One question with one answer, asked of a character's model: the fixed
  instructions, the input, the JSON schema of the answer, and the two caps, on the tokens sent and
  the tokens answered.
- **run's turn.** One call of a character's run: the conversation, the tools, and the model the
  character has ([`06-resources.md`](06-resources.md)).
- **provider's wait.** The time in a provider's `Retry-After` header.
- **refusal.** Why the door gives no answer. One of:

  | refusal | when |
  |---|---|
  | no key | the provider needs a key, and there is none or it is not accepted |
  | busy, until a time | the provider asks to be tried later, or did not answer in time |
  | wrong shape | the model answered, and not in the job's shape, or with no text at all |
  | too large | the request is over its cap, or over what the model reads |
  | refused | the provider or the door refuses the request, and would refuse it again |

## The requirements

**`DOOR-one`.** Every call to a model provider MUST go through the door. A caller MUST NOT see a
key or an address.

**`DOOR-job`.** A small job MUST go to the provider and the model of a character: the run's own
character, unless the job names another. The door MUST NOT hold a provider or a model of its own
for a job, so a job of a character on a model on the device sends nothing off the device. It MUST
ask for no reasoning, temperature 0, and a provider that keeps nothing.

**`DOOR-order`.** A small job's request MUST hold the instructions first and the input last.

**`DOOR-caps`.** The door MUST refuse a job over its cap before anything is sent, counting a token
for every four bytes. The caps of a job MUST NOT be over 16000 tokens sent and 4000 answered.

**`DOOR-price`.** A small job MUST name the most a provider may cost, 0.10 dollars for a million
tokens sent and 0.30 for a million answered, and ask for the cheapest first.

**`DOOR-shape`.** The door MUST check a small job's answer against its schema. What the answer
means is the caller's to check. A refusal MUST NOT quote the answer.

**`DOOR-turn`.** A run's turn MUST go to the model its character has, as the run wrote it. Once the
run is stopped, the door MUST ask nothing more for it.

**`DOOR-retry`.** The door MUST ask again only when the provider says that asking again may be
answered, at most three times in all, and after the provider's wait. With no wait named it MUST
wait one second, and twice as long the next time.

**`DOOR-time`.** A small job MUST end within 60 seconds and a run's turn within 10 minutes, every
try and wait counted. A wait that would go past the end MUST be given back as a refusal with the
time to come back. At most eight small jobs are asked at once.

**`DOOR-warm`.** When the model a card's run takes is on the device, the program MUST ask the
door to load it once as it starts, before any request: the smallest call the provider takes, one
word in and one token back, with no tools. The start MUST NOT wait for it. The warm-up MUST NOT be
a run, MUST keep nothing, and MUST tell no use; the program MUST log a warm-up that fails, and
that warm-up MUST change nothing else. A model that answers the warm-up with no text has loaded,
and the warm-up MUST NOT fail.

**`DOOR-reads`.** When a provider's profile says where its host states the context a model
runs with, the door MUST read it there before each request of a run, and the run MUST tell the
core the room it leaves beside the instructions and tools. Ollama's comes from `/api/ps`, which
names the context of a loaded model, and from `/api/show`, which names the context the model
itself was built to read. The door MUST NOT guess one: a model not loaded, or a host
that does not answer within two seconds, reads none.

**`DOOR-context`.** The door MUST check the context a run would get against what the run needs:
its own instructions, its tools, and room for its answer. It MUST check once as the program
starts, before the person's first sentence, and MUST say so in the log when the context is less,
naming the model, the context read, and what the run needs. It MUST check once before a run's
first request too, and MUST refuse the run there with those words, so the core is not left to
refuse each sentence in its place. Where the host's profile says the door may set the context a
model runs with, the door MUST set it to what the run needs; where it may not, the words MUST
say what to set. Ollama's OpenAI-compatible wire may not, so the words name the context its
server reads, `OLLAMA_CONTEXT_LENGTH`.

**`DOOR-stream`.** A run's turn MAY ask to hear the answer's words as the provider writes them; the
door MUST then tell each piece as it comes, when the provider's profile says it streams, and MUST
still give back the whole turn. A small job MUST NOT ask: the job checks its answer whole against its
schema.

**`DOOR-key`.** The door MUST send nothing to a provider that needs a key when there is none.

**`DOOR-refusal`.** A call with no answer MUST name one refusal of the table.

## What is not protected

- **The value.** An answer in its shape may still be wrong.
- **The price of a run's turn.** The person chose its model.
- **The count of tokens.** Four bytes a token is an estimate, made before anything is sent.

## The tests

Each test's doc comment holds the id it covers. They are in `crates/server/tests/model_door.rs`,
over a host and a transport that answer from a script, on a clock the test holds. `DOOR-one` for a
run is held by `Ours`, which takes a door and nothing else. `DOOR-context` is held over a run in
`crates/server/tests/context_room.rs`, whose door answers what a model reads and what it was
built to read from the test.
