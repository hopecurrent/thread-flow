# A built-in weave: design loop

Written 2026-12-21. It explains why the program holds the design-loop weave itself, what it
vendors, and where the copy lives. `specs/11-weaves.md` states the behaviour as `WEAVE-builtin`;
this note describes and requires nothing.

## The choice

Thread Flow ships characters as templates (`CHAR-builtin`) and the knowledge base over its own
words (`KB-builtin`). The program holds both and lays them out under the data folder, so a build
carries them and a person reads them there. The design-loop weave takes the same place: a person
starting the hub finds it in Settings and sends a card to it, and adds nothing.

The alternative was to leave the weave in its own checkout and let the person add it by hand. That
keeps one copy of the weave. It also makes Thread Flow's first useful weave depend on a checkout
at an absolute path the person types, and it stops "a person turns a conversation into a task" at
a settings form. The weave is the only thing Thread Flow ships that turns a person's few words
into a checked issue, so a build without it leaves the hub with no weave to offer a card.

The registry keeps the weave beside the person's and writes it nowhere. A `weave` resource is the
person's (`WEAVE-kind`), and the store is where the person's own weaves live. A remove in Settings
lasts until the next start, and the next start brings the weave back, as it brings a builtin
template back. A store row that already holds `design-loop`, by id or by name, refuses the
builtin's registration instead of shadowing it: two weaves of one name under one Settings row
would be worse than an error at start.

The model's address is loopback on Ollama's port, `http://127.0.0.1:11434/v1`, the address
`WEAVE-start-env-model` writes as its example. The owner's desk reaches its model at a private
address of its own, and the repository's sanitizer refuses a private address in the tree, so the
shipped default names the service on the weave's own machine. A person whose model answers
elsewhere removes the weave and adds it with their address; the other four settings stay as they
are.

## What it vendors

`weaves/design-loop/` copies the weave's own repository, cut to what a run reads:

- `design-loop.stol.json`: the weave itself.
- `leaves/`: one command for each name the weave runs. The ten are `check-scope`, `ci`,
  `draft-issue`, `mechanical`, `read-angles`, `read-guidelines`, `read-issue`, `remember`,
  `report-stuck`, and `send`. A `stol` finds them beside the weave file.
- `lib/`: what the commands share and run. The seven are `add-cost`, `ask-model`, `day-spent`,
  `service`, `settings`, `summaries`, and `write-cost`.
- `mechanical/`: the CUE rules, the words, and the Vale configuration the `mechanical` rung reads.
- `prompts/`: the six prompts a command reads, `check-scope.md`, `draft-issue.md`,
  `read-angles.md`, `read-guidelines.md`, `read-issue.md`, and `summary.md`.
- `guidelines/guidelines.tsv`: the guidelines `read-guidelines` chooses from.
- `scripts/setup`, `versions`, `Brewfile`: `lib/settings` asks `scripts/setup --path` for the
  `PATH` each command runs with, and the setup reads the versions and the Brewfile.

Five other parts of the repository stay out, because no run reads them: `cases/`, which `stol
test` reads; `test/`, `work/`, and the scripts that start a `stol` by hand; the `github/`
converters; `lib/run-pi` and `pi/`, the coding agent's path, which no state of this weave takes;
and the READMEs and the `Containerfile`. `threading.json` stays out too, since Thread Flow writes
its own threading for a weave it runs (`WEAVE-threading`).

## Where the copy lives

`DATA/weaves/design-loop/` is the folder the server gives a weave it runs (`WEAVE-threading`,
`WEAVE-left`). Its `threading.json`, its records, and its process note go there already.
`DESIGN_LOOP_DATA` is `DATA/weaves/design-loop/data`, so the weave's own costs and checkouts stay
under the hub's data folder.

The start lays the files out from the build's own copies, and leaves a file alone when its content
already matches, as it does for the program's own words. On Unix the commands get the executable
bit, since `stol` runs `leaves/<name>` and `lib/<name>` directly. Windows has no such bit, and the
weave there runs in a container of its own image, as the weave's README says.

## What this does not settle

- **The tools.** The commands need `jq`, `cue`, `vale`, `node`, `pi`, and the spec's Vale style,
  which `scripts/setup` installs at the versions `versions` pins. A hub without them still starts
  the weave. The first rung then fails, and the record rests in `broken`. The Settings row shows
  no fault, because the weave started. Whether a start should look for the tools and say so on
  the weave's row is open.
- **A second builtin.** `WEAVE-builtin` names the design-loop weave alone. Another builtin needs
  its own line in the spec, so the spec does not grow a list that a build fills in.
- **Updating it.** Each start rewrites the copy from the build, so a person's edit to a command
  lasts until the next start. Whether the weave should keep the copy a person edits, as a cloned
  template does, is open.
