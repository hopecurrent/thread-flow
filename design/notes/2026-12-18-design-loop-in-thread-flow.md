# design-loop as a thread-flow weave: the runbook

How to register `weave-design-loop` as a weave Thread Flow runs, with the settings
the loop needs on this desk's local model. It is written to be followed by someone
who has not read either repository: each step names the screen or command it uses,
the exact value, and what should be true afterwards.

Every name and line reference below was read from source on 2026-12-18, not from
memory:

| what | where |
|---|---|
| a started weave's environment | `crates/server/src/supervisor.rs` 574–615 (`env_clear`, `kept_environment`, the `setting.name` / `command.env(name, value)` loop at 581–609, the token at 610–615) |
| the names a weave's process keeps | `crates/system/src/environment.rs` 10–14 (`kept_names`) |
| the threading Thread Flow writes | `crates/server/src/threading.rs` 22–31 (constants), 40–58 (`Run`), 164–217 (`of`, `Threading::text`: key order) |
| a weave's body and its settings | `crates/service/src/resources.rs` 1342–1362 (`WeaveBody`), 1201–1230 (`WeaveRuns`), 1405–1450 (`check`); `crates/protocol/src/lib.rs` 487–548 (`WeaveSettingRow`, `WeaveInput`) |
| the Settings screen's weave form | `app/screens/src/screens/settings.ts` 317–320 (`WEAVE_SETTING_ROWS`), 331–421 (`settingsOf`, `weaveForm`) |
| what the model address resolves from | `crates/server/src/registry.rs` 306–312 (`wire_profile`, `base_env`) and `crates/inference/src/profiles/ollama.json` |
| the loop's own names | `weave-design-loop/README.md` "Run by Thread Flow" (440–488), "A real run on a local model" (515–599); `lib/settings` 38–50; `lib/service` 16–95; `lib/ask-model` 78–102, 146; `leaves/report-stuck` 63, 94; `threading.json` |
| the relay and the container address | `D:\hopecurrent\tools\containers.md`, "A container reaching Ollama on Windows" |

It resolves with `specs/11-weaves.md` (`WEAVE-body`, `WEAVE-env`, `WEAVE-validate`,
`WEAVE-runs`, `WEAVE-threading`, `WEAVE-start-env`, `WEAVE-start-env-model`) and
`specs/04-server.md` (`PROG-env-file`, `PROG-data-default`). The specs stay
normative; this note only applies them.

## 1. Where the hub and the weave run

Thread Flow starts the pinned `stol` binary itself and hands it a threading of its
own (`WEAVE-threading`, `threading.rs`), so the weave's commands run where the hub
runs: `threading.rs` writes `weave`, `listen`, `port`, `data` and `token`, and no
image, so `stol` runs each leaf as a child of the hub's machine, not in a
container (stol's threading has an `image` key; Thread Flow never writes it).

design-loop's commands cannot run on Windows:

- `weave-design-loop/scripts/setup` 435–441 dispatches on `$(uname -s)` and says
  `this script installs on macOS and Linux, not <os>` for anything else;
  `lib/settings` 35 runs `scripts/setup --path` on every command, so on Windows
  every record stops at its first command, in `broken`, with
  `scripts/setup has not been run on this machine, or did not finish`.
- The loop's own answer to a non-macOS/Linux machine is its image (`Containerfile`,
  Ubuntu 24.04, the checkout at `/weave`, `stol` at the pin).

So there are two places this runbook can be followed, and the two differ only in
the file path and the model address:

| | hub on Linux inside the `design-loop` image | hub on the bare machine (macOS/Linux) |
|---|---|---|
| weave file | `/weave/design-loop.stol.json` | the absolute path of `design-loop.stol.json` in a checkout, e.g. `/home/<you>/weave-design-loop/design-loop.stol.json` |
| model address that works | `http://host.containers.internal:11434/v1` (the relay's inside listener) | `http://127.0.0.1:11434/v1`, or `http://<bridge-gateway>:11434/v1` from inside WSL (the gateway is the first address on the podman bridge, as `tools/containers.md` says) |
| `scripts/setup` | already run in the image (`Containerfile` runs it) | run it once, by hand |

Verified today: `host.containers.internal` does **not** resolve on the Windows host
(`nslookup host.containers.internal` → `Non-existent domain`). It is an alias the
container runtime writes into a container's hosts, and it points at the podman
bridge gateway (`tools/containers.md`). The value below,
`http://host.containers.internal:11434/v1`, is therefore the address of a
**containerised** weave. A weave whose commands run directly on the Windows host
would need `http://127.0.0.1:11434/v1` and would still fail at `scripts/setup`.

## 2. What is registered: the body

A weave Thread Flow runs is one `WeaveBody` (`resources.rs` 1342–1362) and is
added with one `add-weave` operation of the `Settings` intent
(`WEAVE-settings`, `WEAVE-add`):

| field | value for design-loop | why |
|---|---|---|
| `id` | `design-loop` | a resource id: 1–64 bytes, lowercase letters, digits and `-`, beginning with a letter, not ending with `-` (`crates/domain/src/resource.rs` 344–353) |
| `name` | `design-loop` | 1–100 bytes, not blank (`resource.rs` 299–305) |
| `address` | `""` | not read for a weave with `runs`: the service fills in loopback at the port and refuses any other (`resources.rs` 1405–1431, `WEAVE-runs`). It must still be present: `WeaveInput.address` has no default (`protocol/src/lib.rs` 530–533) |
| `tokenEnv` | `STOL_TOKEN` | the variable that holds the token, never the token (`WEAVE-token`); 1–128 bytes of `A–Z`, `0–9`, `_` |
| `runs.file` | `/weave/design-loop.stol.json` | an absolute path ending `.stol.json`, at most 4,096 bytes (`resources.rs` 1216–1230). Adding the weave reads this file in place of a running weave's answer (`WEAVE-add`, `weave_runs.rs::read_file`) |
| `runs.port` | `4251` | 1–65,535; the address becomes `http://127.0.0.1:4251` (`resources.rs` 1209–1214) |
| `settings` | the five rows of §3 | typed values, verbatim, in this order |

`WeaveInput` is camelCase on the wire, a setting is tagged by `kind` in
kebab-case (`protocol/src/lib.rs` 487–519, 525–548). The whole intent, which is
what the Settings screen posts to `/intent`:

```json
{
  "kind": "settings",
  "op": {
    "kind": "add-weave",
    "weave": {
      "id": "design-loop",
      "name": "design-loop",
      "address": "",
      "tokenEnv": "STOL_TOKEN",
      "runs": { "file": "/weave/design-loop.stol.json", "port": 4251 },
      "settings": [
        { "kind": "typed", "name": "DESIGN_LOOP_SERVICE",   "value": "plain" },
        { "kind": "typed", "name": "OPENROUTER_URL",        "value": "http://host.containers.internal:11434/v1" },
        { "kind": "typed", "name": "DESIGN_LOOP_MODEL",     "value": "gpt-oss:20b" },
        { "kind": "typed", "name": "DESIGN_LOOP_REASONING", "value": "low" },
        { "kind": "typed", "name": "DESIGN_LOOP_DATA",      "value": "/var/lib/thread-flow/design-loop" }
      ]
    }
  }
}
```

`DESIGN_LOOP_DATA` in the last row is the one value that is a place, not a
constant: it must be an absolute folder, inside the hub's data folder, that the
weave's process can write (see §3). The example assumes the hub's data folder is
`/var/lib/thread-flow`. With the default it is `~/.local/share/thread-flow` in the
container, `~/Library/Application Support/thread-flow` on a Mac, and
`%APPDATA%\thread-flow` on Windows (`PROG-data-default`, `specs/04-server.md`
182–185).

## 3. The settings, and the token

A setting is a name and a value the weave's process is given. The names are not
translated: `supervisor.rs` 581–609 walks `start.settings` and calls
`command.env(&setting.name, value)` with the name as written, so a typed
`DESIGN_LOOP_SERVICE` arrives as the environment variable `DESIGN_LOOP_SERVICE`.
That is `WEAVE-start-env` ("each typed value as typed", `specs/11-weaves.md`
462–468) and it is what T2 confirmed for exactly these five names plus
`STOL_TOKEN` (`design/notes/2026-12-18-first-loop-tasks.md`, T2's result).

| setting (`kind: typed`) | value | what the loop does with it | source |
|---|---|---|---|
| `DESIGN_LOOP_SERVICE` | `plain` | `lib/service` 16–34 and `key_needed` 44–57: `plain` means an OpenAI-compatible `/chat/completions` that takes no key, so `OPENROUTER_API_KEY` is not needed and no money is spent | `README.md` 518, 541; `lib/service` 16–34, 44–57 |
| `OPENROUTER_URL` | `http://host.containers.internal:11434/v1` | `lib/ask-model` 102: the base URL of the service; with `plain` it must be set (`ask-model` 146) | `README.md` 542; `lib/ask-model` 86–102, 146 |
| `DESIGN_LOOP_MODEL` | `gpt-oss:20b` | the model's name at that service; overrides `lib/settings`'s default `mistralai/mistral-small-3.2-24b-instruct` | `README.md` 470, 543; `lib/settings` 25–26, 44 |
| `DESIGN_LOOP_REASONING` | `low` | the reasoning effort; with `plain` it goes on the request as a top-level `reasoning_effort`, which Ollama maps to the model's own. Without it `gpt-oss:20b` at temperature 0 reasons past its cap and the statement stops at `reading-angles` | `README.md` 544, 555–574; `lib/service` 34–42, 70–95 |
| `DESIGN_LOOP_DATA` | an absolute folder in the hub's data folder | where `costs.jsonl` and the checkouts go; `lib/settings` makes it if unset, and "whoever writes makes it" | `README.md` 471, 1336; `lib/settings` 20–24, 38–43 |

Not settings, and deliberately so:

- **`STOL_TOKEN`** is the weave's `token_env`, the sixth name in the body. The
  supervisor reads it from the server's own environment — process environment,
  then a line of the data folder's `env` file (`PROG-env-file`) — and hands it to
  the process only through this variable (`supervisor.rs` 610–615,
  `WEAVE-token`). `WEAVE-validate` refuses a setting named as the token variable
  (`resources.rs` 1443–1448), so it must not be repeated in `settings`.
  `threading.json` names the same variable, so the `stol` it starts asks every
  request for it.
- **`OPENROUTER_API_KEY`** is not needed at all with `plain`: `key_checked`
  returns at once (`lib/service` 36–52), and `README.md` 518 says the same.
- **`DESIGN_LOOP_STOL_URL`** is not needed while the port is 4251, which is the
  default `leaves/report-stuck` 94 uses (`http://127.0.0.1:4251`). It becomes
  necessary only if `runs.port` changes; then the setting must be added at
  registration, since a weave's settings cannot be changed in place.
- **`DESIGN_LOOP_CI`** is for records that came from a GitHub issue with a
  `source`; a statement has none, and the folder must exist if it is set. Leave
  it out for statements.
- **`DESIGN_LOOP_DAILY_LIMIT`, the `_MAX_PRICE_*` and the per-rung caps** all have
  defaults in `lib/ask-model`; nothing spends money with `plain`.

## 4. The threading: what Thread Flow writes, and the port

Thread Flow does not use the weave's own `threading.json`. For each weave it runs,
it writes `DATA/weaves/<id>/threading.json` (`threading.rs` 22–31: `FOLDER =
"weaves"`, `FILE = "threading.json"`, `RECORDS = "records.journal"`,
`LISTEN = "127.0.0.1"`), atomically, and the keys come out in this order
(`threading.rs` 200–217):

```json
{
  "weave": "/weave/design-loop.stol.json",
  "listen": "127.0.0.1",
  "port": 4251,
  "data": "<DATA>/weaves/design-loop/records.journal",
  "token": { "env": "STOL_TOKEN" }
}
```

That order is fixed by the code, not by taste: `weave`, `listen`, `port`, `data`,
then `token` when the weave names a variable. It names no adapters — Thread Flow
asks and takes no request from a weave (ADR 0021, `threading.rs` 1–12), so the
ClickHouse adapter of the weave's own `threading.events.json` is not used here:
`trace` and `rung-cost` events go nowhere, and the costs are still written to
`costs.jsonl` in `DESIGN_LOOP_DATA`.

The port must be **4251**, for three reasons that all point the same way:

1. `threading.json` in the weave ships 4251, and so does `threading.events.json`.
2. `leaves/report-stuck` falls back to `http://127.0.0.1:4251` when
   `DESIGN_LOOP_STOL_URL` is unset (`leaves/report-stuck` 63, 94).
3. `scripts/start`'s default is `DESIGN_LOOP_PORT=4251` (`scripts/start` 72, 91).

The hub's own port is unrelated (`cargo xtask live` defaults to 1421,
`crates/xtask/src/live.rs` 69); 4251 must be free on the machine the hub runs on.

## 5. Steps

Each step says what to use, the exact value, and what to expect.

**Step 1 — put the tools where the commands will look.**
Tool: a shell in the place the hub will run (the `design-loop` image's `/weave`,
or the checkout on macOS/Linux).
Run `scripts/setup` once from the root of a `weave-design-loop` checkout.
Expected: each tool at the version in `versions`, and the spec's Vale style at its
commit; exit 0. The image has already done this at build time.
Why it matters: `lib/settings` 35 puts `scripts/setup --path` first on every
command's `PATH`, and `set_up` (56–67) ends a command with exit 1 and the message
`scripts/setup has not been run on this machine…` when a tool or the style is
missing, so a record rests in `broken` with that line in its log.

**Step 2 — the stol binary.**
Tool: a shell on the machine that runs the hub.
Run `cargo xtask stol`. Expected: the last line is the binary's path,
`DATA/stol/v0.1.0-rc.3/stol` (`stol.pin`'s tag;
`crates/server/src/stol.rs::binary`, `data/stol/<tag>/<program>`), checked
against the pin's SHA-256. In the image,
copy the Linux asset in by hand if `gh` is not there: the server only wants the
file at that path (`supervisor.rs` 563–565 refuses to start without it, with
`crates/xtask`'s `cargo xtask stol` named in the fault, `WEAVE-runs-fault`).

**Step 3 — the token, in the server's environment.**
Tool: a text editor, on `DATA/env` (`PROG-env-file`: `NAME=value`, `#` comments,
nothing else; the file must not be readable by another account).
Add one line: `STOL_TOKEN=<32 or more random hex characters>`. Generate it, do not
choose it — `scripts/start` uses `od -An -N16 -tx1 /dev/urandom` (`scripts/start`
221–223) and the README 549 uses `openssl rand -hex 16`. Expected: the file is
read once at the hub's start; a missing or empty `STOL_TOKEN` is a fault that
names the variable (`supervisor.rs` 610–615, `WEAVE-start-env`).

**Step 4 — unset `OLLAMA_HOST` in the hub's environment** (see §6). Tool: the
shell that starts the hub, or the `env` file. Expected: `echo "${OLLAMA_HOST:-unset}"`
prints `unset` before the hub starts.

**Step 5 — start the hub.**
Tool: `cargo xtask live` (the trace on standard error, Ctrl-C to stop). With the
local model and the default data folder:
`cargo xtask live --model ollama/gpt-oss:20b`.
Expected: the hub listens on `127.0.0.1:1421`, has written `DATA/protocol.token`,
and serves the screens at that address.

**Step 6 — register the weave.**
Tool: the Settings screen, or one `add-weave` intent.
- The screen (`app/screens/src/screens/settings.ts` "Add a weave") takes id, name,
  address, the token variable, the file, the port, and **three** setting rows
  (`WEAVE_SETTING_ROWS = 3`, line 317–320). design-loop needs five, and a weave's
  settings cannot be added after it is added, so use the intent.
- Post the JSON of §2 to the hub's `/intent`, with the protocol token from
  `DATA/protocol.token` in the `x-token` header (`http.rs` 32–47, `admits`
  179–195; `Host` must be the hub's own `127.0.0.1:1421`, `http.rs` 288–297):

```sh
curl -sS -X POST "http://127.0.0.1:1421/intent" \
  -H "x-token: $(cat DATA/protocol.token)" \
  -H "content-type: application/json" \
  --data-binary @add-design-loop.json
```

Expected: `202 Accepted` with `{}`. The service has read
`/weave/design-loop.stol.json` through the files port and refused the add if it
could not be read (`WEAVE-add`); nothing is written on a refusal.

**Step 7 — check the row.**
Tool: the Settings screen's weaves list (or the `Settings` view).
Expected: one row `design-loop`, address `http://127.0.0.1:4251`, "Thread Flow
runs it, from /weave/design-loop.stol.json at port 4251"
(`S.settings.weaveRuns`), the token line `Token variable: STOL_TOKEN`, and the
five settings listed in the order they were sent (`WEAVE-settings`). No fault
line. If there is one, §6.

**Step 8 — check the process, not just the row.**
Tool: the weave screen (`WEAVE-view`) or `GET /health` at 4251 with the token.
Expected: the row has no fault, and the health answer's SHA-256 equals the file's
(`WEAVE-runs-same-weave`); a mismatch means another process answers at 4251, and
the hub stops the one it started and says so.

**Step 9 — one statement.**
Tool: the hub's New card, or `POST /intent` with `new-card`, the words being a
change that names a file, e.g. the sentence the README 580–581 uses. Expected, on
`gpt-oss:20b` with reasoning `low` (README 576–599): `reading-angles >
drafting-issue > mechanical > reading-issue > reading-guidelines >
checking-scope > clean > ready` — two model calls for the statement (the angles,
then the issue) of 2 to 9 seconds each, an issue touching one file, and nothing
sent to GitHub. A statement that names no file is refused by `mechanical` (check
4) and rests `sent-back` — that is the weave working, not a fault.

## 6. Troubleshooting

**`OLLAMA_HOST` — the hub's model address, not the weave's.**
The Ollama profile takes its base URL from the first of its address variables
that is set: `crates/inference/src/profiles/ollama.json` has
`"base_env": ["OLLAMA_HOST"]` and `"base_url": "http://127.0.0.1:11434/v1"`, and
`registry.rs::wire_profile` (306–312) reads
`profile.base_env.iter().find_map(|name| env(name).filter(|v| !v.is_empty()))`,
falling back to `base_url`. On this desk Ollama is started with
`OLLAMA_HOST=0.0.0.0` (its *bind* address, `2026-12-18-first-loop-tasks.md` 30),
so the profile would take the string `0.0.0.0` as the base URL of
`/chat/completions` and every model call in the hub fails. Therefore:

- hub on the same machine as Ollama: **unset `OLLAMA_HOST`** before starting the
  hub, and the profile's own `http://127.0.0.1:11434/v1` is used;
- hub in a container: `OLLAMA_HOST` may be set, but only to a full base URL
  ending `/v1`, e.g. `http://host.containers.internal:11434/v1` — never the bind
  address;
- this variable never reaches the weave: `WEAVE-start-env` clears the process's
  environment and hands it only the names of `kept_names` (`PATH`, `HOME`, `LANG`,
  `TMPDIR` on Unix; `PATH`, `PATHEXT`, `SystemRoot`, `ComSpec`, `TEMP`, `TMP`,
  `USERPROFILE` on Windows), the weave's settings, and the token
  (`environment.rs` 10–14, `supervisor.rs` 574–615). A weave that cannot reach
  the model is a wrong `OPENROUTER_URL`, never `OLLAMA_HOST`.

**`http://host.containers.internal:11434` does not resolve.** The relay's inside
listener is `--front <bridge-gateway>:11434`, the podman bridge, which only a container
reaches; on the Windows host the name is `Non-existent domain` (checked). Start
both halves of the relay (`tools/containers.md`, "A container reaching Ollama on
Windows") and check from the container before blaming the weave:
`docker run --rm design-loop curl -s http://host.containers.internal:11434/api/version`
(README 532–534).

**The weave did not start.** The fault is on its row (`WEAVE-runs-fault`). It is
one of: the `stol` binary is not at `DATA/stol/<tag>/stol` (fault names
`cargo xtask stol`); `STOL_TOKEN` is unset or empty (fault names the variable);
the file is not an absolute `.stol.json` path; or another weave answers at the
port. A weave that did not start is not retried until it is removed and added, or
the hub restarts.

**Every record rests in `broken` at its first command.** The line says which tool
or style is missing and to run `scripts/setup` — the command ran on a machine
where setup has not been run, or on Windows, where it cannot be (step 1).

**`DESIGN_LOOP_REASONING is '…', none of none, minimal, low, medium, high, xhigh, max`.**
`lib/service` 70–78 accepts exactly those; anything else ends the command. Use
`low`.

**The Settings screen cannot hold five settings.** It offers three rows; there is
no operation that changes a weave's settings in place, so remove the weave and add
it again with the intent of §2 rather than trying to top it up.

## 7. What this note does not settle

- Whether the hub is run inside the `design-loop` image (where
  `host.containers.internal` is right) or on a Linux host next to a native Ollama
  (where `127.0.0.1:11434` is). The body is the same; only `runs.file` and
  `OPENROUTER_URL` change, and both are listed in §1.
- Thread Flow has never started this weave (README 486–488). The first real run
  is what will settle step 9's shape on this desk's `gpt-oss:20b`.
- Whether a containerised hub should ship `stol` at the pin in the image instead
  of fetching it with `cargo xtask stol` (step 2). Nothing here decides it.
- The order of the settings list: the order the person sends is the order the
  body keeps (`WEAVE-env`), and the order above is the one `lib/settings` reads
  them in. No step depends on it, but the screen shows it back.

## 8. Open questions

1. Does the desk want the hub in the image (so the weave's commands are
   containerised and the relay is enough), or the weave on the host (so Ollama is
   `127.0.0.1` but `scripts/setup` must run on the host)?
2. Should the screen's weave form grow past three setting rows, or stay as it is
   with the intent as the documented way to add a weave with more?
3. Should Thread Flow's threading ever name an `image`, so that a weave's commands
   can run in a container while the hub stays on the host?
