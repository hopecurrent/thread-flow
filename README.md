# Thread Flow

A task dispatcher with a Tauri 2 desktop app. A person asks for work, a character does it, and the
person keeps the last word.

> **In development.** Thread Flow is early and unreleased. It is version `0.0.x`, persistence's shape
> still changes, and it has not been run end to end with a real model yet. Expect rough edges and
> breaking changes. It is proprietary software; see `LICENSE`.

`specs/` says what each part is and does. This README covers how to open the app and what to
install.

## Opening the app

The app is the Tauri shell in `app/src-tauri`, which on a desktop runs the server in its own
process. On a phone or tablet it opens its window and runs no server yet
(`design/seams/screens.md`, "On a phone or tablet").

```sh
cargo xtask app            # build and run the app
cargo xtask app --plan     # print the command it would run, and do neither
cargo xtask app --model openrouter/MODEL
```

A provider's model needs that provider's key in the environment, such as `OPENROUTER_API_KEY`.
The first start asks for a model: connect a provider or pass `--model`. Until a model is set, the
app stays in setup and no character runs.

`cargo xtask app --name N` keeps a separate data folder, so runs do not collide.

To build a single self-contained binary with the screens inside it:

```sh
cargo xtask build shell    # writes target/debug/bundle/macos/thread-flow.app
```

To run just the server with the screens in the foreground instead of the window:

```sh
cargo xtask live
```

## Dependencies

Install these before the first build:

- **Rust**, with Cargo, at least the version in `Cargo.toml` (`rust-version`).
- **Node**, 22.19 or later (builds the screens, runs the model host).
- On macOS the Tauri build needs the Xcode command line tools (`xcode-select --install`); on
  Linux the usual Tauri system libraries (WebKitGTK and friends, see the Tauri prerequisites
  page).

`cargo xtask setup` installs what `cargo xtask lint` and `cargo xtask check` need besides these
(`shfmt`, `shellcheck`, `jscpd`, the screens' packages, `cargo-nextest`, `cargo-llvm-cov`,
`cargo-mutants`, and the browser the page's test opens); `cargo xtask setup --check` only says
what is here. It installs with Homebrew, so on macOS only; on Linux and Windows it names each
tool and its version to install by hand.

`cargo xtask build` builds the parts in order (`packages`, `domain`, `cli`, `server`, `rubric`, `protocol`, `inference`,
`walk`, `channels`, `ports`, `persistence`, `service`, `testkit`, `screens`, `shell`). Name parts to build only those. `npm ci` in `app/` installs the frontend
dependencies.

## Checking and tooling

- `cargo xtask check` is the full run: lint, every test, coverage, and the mutation check.
- `cargo xtask test [PART...]` runs the parts' tests.
- On GitHub, the pipeline checks every pull request on macOS, Linux, and Windows
  (`.github/workflows/check.yml`), and builds the shell's library for Android and iOS once a
  week and when the shell changes (`.github/workflows/mobile.yml`).

- `cargo xtask lint` runs the standards checks.
- `cargo xtask migrate` brings every data folder on the desk forward to the current store shape.
- `cargo xtask stol` fetches the `stol` binary that runs weaves, from the one release in
  `stol.pin`, checks it against the checksum there, and keeps it in the data folder; its last
  line is the binary's path.
- `npm run e2e` in `app` opens the built page in a headless browser against a hub the test starts;
  `npx playwright install chromium` once installs the browser.

## The prose rules

The prose check does not keep its rules in this tree. It reads them from `hopecurrent/rules`, one set of rules for every repository that checks prose, so a rule changed there reaches each repository. Every repository pins a tag, and this one pins `v1`, so a run reads the same rules until someone moves the pin on purpose.

Clone the rules beside this checkout once, then fetch the style packages they name:

```sh
git clone --depth 1 --branch v1 https://github.com/hopecurrent/rules.git ../rules
vale sync --config ../rules/vale/vale.ini
```

`cargo xtask lint` fails the prose step when the rules are not there, and says which folder it looked for. The step prints the tag it read (`the rules: v1`), so a run that read another set says so in its log.

## Where to read next

- `USING.md`: one workflow, start to finish, from a mailbox to an approved reply.
- `design/`: the architecture, glossary, and the decisions behind them.
- `roadmap/`: what ships next, by release.
- `AGENTS.md`: the parts of the tree, the build and check commands, and the rules of this repo.
- `TESTING.md`: how to write a test here.
- `specs/`: what each part is and does.
