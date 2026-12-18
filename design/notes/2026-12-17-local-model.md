# A character on a model served by this desk

For the owner and the session that takes this up. It says what the desk has, what is missing
before a character can run on a local model, the models to try, and how to compare them. This note is a
plan; nothing here exists yet. It resolves when one model wins and the path in
[`2026-12-15-mvp.md`](2026-12-15-mvp.md) has run once on it.

## What the desk has (read Dec 17)

- Processor Intel Core Ultra 7 265F with 20 cores, 32 GB of memory, an NVIDIA RTX 5080 with 16 GB
  of its own memory (3 GB in use by the desktop), Windows 11.
- One lettered volume, `C:`, with 178 GB free of 1878 GB. Disk 0 holds a 929 GB partition with no
  letter and a type Windows does not know; Windows cannot write to it as it stands.
- Ollama 0.35.0 with `qwen3` at 1.7b, 4b and 8b, and `mistral`; Ollama offers version 0.40.23.
  Rust 1.99.1, Node 24.20, uv, Python 3.12, and WSL 2 with Ubuntu 24.04 (stopped).
- The desk holds clones of `stol` and `thread-flow` from GitHub beside the older repos.
  `greenthread` is the older history on the org's git worker and shares no commit with
  `thread-flow`; nothing has touched it.

## What thread-flow already does

- When no one names a model, the app starts on a local one: first Ollama on port 11434, else llama.cpp's
  server on 8080 (`app/src-tauri/src/local.rs`). Provider profiles take any OpenAI-compatible
  address (roadmap milestone 1).
- `origin/fix/the-card-maker-finishes` adds `crates/server/tests/card_with_ollama.rs`: the card
  maker against a real Ollama model through the real door. Its commit says the corrected tests
  never had a full run. This is where the work stopped.
- The `coder` character has the tools `read`, `edit`, `write`, `ls`, `find`, `grep`, `run`.

## What is missing

1. **A place for the models.** Each candidate is 5 to 15 GB; six of them is about 60 GB.
2. **Windows.** The tree builds and runs on macOS. `stol.pin` names three assets, two for Linux
   and one for macOS, and none for Windows, so `cargo xtask stol` has nothing to fetch here and no
   weave runs. Whether the workspace builds and its tests pass on Windows is not known.
   The smallest answer is that thread-flow and stol run inside WSL (the Linux asset exists), Ollama
   stays on Windows where the graphics card is, and a browser opens the screens from
   `cargo xtask live`. The other answer is a Windows build of stol and a pass over every failing
   test, which is days, not today.

   What a native Windows build takes, counted Dec 17 by reading, with nothing built:
   - *stol:* 25 uses of `nix` and 9 of `std::os::unix` in `crates/server` and `crates/host`,
     for signals and for ending a command with its whole process group. Windows has no process
     group of that kind; the port is a job object. Then a Windows target in `release.yml`, a
     release, and a fourth line in `stol.pin`.
   - *thread-flow:* about 80 Unix-only places, 66 of them in `crates/server` and its tests:
     file modes (`PermissionsExt`), `/bin/kill` and `/bin/ps`, and a `PATH` split on `:`.
   - *The script sandbox:* a card's scripts and the gate run inside a sandbox runtime started
     with Node (`crates/server/src/sandbox.rs`). If that runtime is the one that uses Seatbelt on macOS
     and bubblewrap on Linux, it has no Windows form, and accepting a change (mvp piece 6) has
     nothing to run in. This is the part with no small answer.
   - *A weave's commands* are shell scripts, so Windows still needs a `bash`.
   - The pipeline runs on macOS only, so it proves neither Linux nor Windows.

   WSL gives up the Tauri window (the screens run in a browser instead), the keychain for
   a key (not needed for a local model), notifications, and a build that proves the Windows app.
   Files of a Windows folder are slow from inside WSL, so the checkouts live in WSL's own disk,
   which is a file on `C:` unless WSL moves to the new partition.
   The design-loop repository is not among the org's public repos on GitHub and is not on the
   desk; the mvp path needs it.
3. **The Ollama test run.** Finish the branch `fix/the-card-maker-finishes`: one full run of the ignored tests.
4. **The mvp list.** Pieces 2 and 3 of the mvp note (a weave's commands ask the door; Thread Flow
   gives a weave the door's address) decide whether the design loop can use a local model at all,
   since the design loop calls its provider itself today.
5. **The door's rules against a local model.** A local model meets `DOOR-price` and
   "a provider that keeps nothing"; `DOOR-time` (60 seconds for a small job, 10 minutes for a turn) is
   the one a slow model breaks. A model's first load takes 10 to 40 seconds and counts.

## The models to try

Nothing that fits in 16 GB equals `deepseek-v4-flash`; the question is which one is good enough
for small jobs and for a short run with tools. The list is from what the session knows as of
mid-2026; read Ollama's library for newer ones before pulling.

| model | size at 4 bits | fits the card | why this one |
|---|---|---|---|
| `qwen3:8b` | 5 GB | yes | already here; the floor |
| `qwen3:14b` | 9 GB | yes | tools and JSON, room for a long context |
| `gpt-oss:20b` | 13 GB | yes, tight | built for tool calls |
| `devstral-small` (24b) | 14 GB | tight; context is short | trained for coding agents |
| `gemma3:12b` | 8 GB | yes | strong reader for slot filling; weak at tools |
| `qwen3-coder:30b` | 19 GB | no; part runs on the processor | the ceiling, to see what slower buys |

Ollama keeps a model's context length per model, low by default; each runs at 16k and 32k,
because a run's turn with seven tools and file contents passes 8k quickly.

## How to compare them

Each level runs only for the models that passed the one before.

| level | what runs | what the level measures | passes when |
|---|---|---|---|
| 0, fit | one fixed prompt, three times | tokens a second, card memory, time to first token when cold and when warm | all on the card and at least 20 tokens a second |
| 1, small jobs | the door's small jobs: slot filling from `design/policies/models.md`'s table of examples, and the card maker (`card_with_ollama.rs`), 20 times each at temperature 0 | answers in the schema's shape; right values; seconds | no wrong shape in 20, under 60 seconds |
| 2, one turn with tools | the `coder` character on a small fixture folder with three fixed tasks: read and answer, a one-line fix that makes a failing test pass, a new function with its test | tool calls that parse; tasks whose check passes; turns and minutes used | two of three tasks, no turn over 10 minutes |
| 3, the path | the mvp note's path in `cargo xtask live --tape`, once per model left | whether it ends with an accepted change; the run keeps the tape | the path ends |

The baseline is the same levels 1 and 2 on `deepseek/deepseek-v4-flash` through OpenRouter, which
spends a few cents and needs the owner's key; without it the comparison is among local models
only. Level 0 needs no thread-flow and can start as soon as the models have a place. Results go
in a dated section at the end of this note.

## The other route, a coding agent that runs here

If no model passes level 2 inside thread-flow, a session tries the same models under an existing coding
agent pointed at Ollama (opencode or aider; the desk has neither), on the level 2 tasks. That says
whether the model or thread-flow's runtime is the limit, and gives a local agent for the work
meanwhile.

## The order

1. A place for the models; Ollama brought to the current version.
2. Level 0 on every candidate.
3. thread-flow built and `cargo xtask test` run in its chosen home (WSL or Windows); the count of
   failures decides how much of the day goes there.
4. The Ollama branch finished; level 1.
5. Level 2, then the baseline if the owner wants it.
6. Level 3 on the one or two models left, when mvp pieces 2 and 3 have landed.

## The first wait, the context, the last request, and streaming (measured Dec 17)

On this desk, with `gpt-oss:20b` on Ollama 0.35 started with a 16k context, each time read
through the hub's own stream of views, as the screens read it:

| what | before | after |
|---|---|---|
| a first request with the model unloaded, from a say to the card maker's question | 17.5 s | 4.2 s, when it comes after the warm-up the start makes (16.8 s, and 24.2 s on a busy desk) |
| the same request with the model loaded | 2.0 s | the same; the model now stays loaded 30 minutes after a call |
| a character's answer of five sentences, from adding the card to its words | 5.3 s, all at once | first words at 4.5 s, the whole answer at 5.3 s |

- The model loads as the program starts, through the model door, with the smallest call Ollama
  takes (`DOOR-warm`). A request made while it still loads waits for the rest of the load.
- The Ollama profile keeps the model loaded 30 minutes (`keep_alive`, in
  `crates/inference/src/profiles/ollama.json`); a person's own copy of a profile made in Settings
  carries none yet.
- The service budgets a run's context to the context Ollama really runs the model with, read from
  `/api/ps` (16,384 here), less the instructions, the tools, and 4,000 tokens for the answer; the
  service refuses, in words, a context that still does not fit (`RUN-context`, `DOOR-reads`).
- The card maker's last request offers only `ask`, `draft` and `ready`; one that still ends with
  neither a question nor a draft tells the person so (`CORE-maker-last`).
- A reply shows as the model writes it (`INF-stream`, `DOOR-stream`, `RUN-partial`). With
  `gpt-oss:20b` most of a short answer's wait is the model's reasoning, which is not shown, so the
  first words come late in the run; a longer answer gains more. A card maker's turn that is only
  tool calls shows nothing to stream.
