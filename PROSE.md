# The prose check finds the org's rules on CI

Branch `work/vale` (PR #125), worktree `D:/hopecurrent/wt/tf-vale`. This file records the work and why, written as it went.

## The question that decided it

Can a workflow in `hopecurrent/thread-flow` read `hopecurrent/spec` with the credentials it already has?

**Yes.** The spec repository is **public** (`gh api repos/hopecurrent/spec` gives `"private": false`, `"visibility": "public"`), so a checkout needs no secret. The workflow's own `GITHUB_TOKEN` reads it, and an anonymous clone reads it too. The proof follows, with every credential helper turned off:

    $ GIT_TERMINAL_PROMPT=0 GIT_CONFIG_GLOBAL=/dev/null git -c credential.helper= ls-remote https://github.com/hopecurrent/spec.git HEAD
    8bf2b7c16d288e4b8ff381c79a3ce7736939c477	HEAD

The answer is yes, so the workflow takes the **preferred** way. One copy of the org's rules, the spec checked out beside the repo, exactly as the desk has it. The workflow adds no secret, token, or PAT anywhere.

## The catch inside the catch

`actions/checkout` (the pinned v7.0.1) **refuses any path outside `$GITHUB_WORKSPACE`**, with

    ##[error]Repository path '.../spec' is not under '.../thread-flow'

so `path: ../spec` cannot work. The workflow clones the spec beside the repo with `git` instead, a documented workaround for exactly this limit. The lint reads it at `../spec/vale/vale.ini`, the path it already looks for.

## Two more things CI needs, found by running it by hand

Once the lint's prose step finds the config, it still needs its tool and its styles.

- **CI has no Vale.** `cargo xtask setup` installs shfmt, shellcheck, jscpd, playwright-chromium, and cargo-nextest, but not vale (the CI log confirms it). The workflow installs it with `brew install vale`, as the org already uses Homebrew on macOS for shfmt and shellcheck.
- **The spec's git holds no styles but the org's own.** `vale/styles/.gitignore` keeps only `HopeCurrent`. Google, write-good, and Voices come from `vale sync`. A fresh clone fails:

      $ vale --config <fresh spec>/vale/vale.ini probe.md
      {"Code":"E201", ... "Style 'Google' isn't on the StylesPath ... run `vale sync`."}
      EXIT=2

  so the workflow runs `vale sync --config ../spec/vale/vale.ini` once before the lint.

## What changed

`.github/workflows/check.yml`, in the `system` job, two steps gated on `matrix.lint` (only the macOS leg runs the lint), placed before "Lint and test":

1. `Check out the org's spec beside this repo (the prose rules)` runs `git clone --depth 1 https://github.com/hopecurrent/spec.git ../spec`.
2. `Install Vale and fetch the org's prose styles` runs `brew install vale` and then `vale sync --config ../spec/vale/vale.ini`.

The change does not weaken the check. A missing config still fails the lint (`lint: prose: the org spec's vale.ini is not beside this repo ...`) rather than skipping or reporting clean. Nothing touches the desk path (`D:/hopecurrent/spec`), which still resolves. The change touches no prose of a file this branch leaves alone.

## Acceptance

The workflow diff:

    diff --git a/.github/workflows/check.yml b/.github/workflows/check.yml
    @@ -149,6 +149,24 @@ jobs:
           cargo xtask setup "${tools[@]}"

    +      # The org's prose rules live in the spec repository, one copy for every
    +      # repo, read at ../spec/vale/vale.ini — beside this checkout, as on a
    +      # desk. actions/checkout refuses a path outside $GITHUB_WORKSPACE, so
    +      # the spec is cloned beside it by git instead. The spec is public, so
    +      # the workflow's own credentials read it; no secret is added.
    +      - name: Check out the org's spec beside this repo (the prose rules)
    +        if: matrix.lint
    +        run: git clone --depth 1 https://github.com/hopecurrent/spec.git ../spec
    +
    +      # Vale is the prose check's tool, and the org's rules are packages it
    +      # fetches (Google, write-good, Voices), so it is installed and synced
    +      # once, before the lint reads them.
    +      - name: Install Vale and fetch the org's prose styles
    +        if: matrix.lint
    +        run: |
    +          brew install vale
    +          vale sync --config ../spec/vale/vale.ini
    +

The lint step resolving the rules on the path it uses in CI. A clone of the branch sits at `<sim>/thread-flow`, the spec beside it at `<sim>/spec`, as the workflow makes them. The workflow cannot run here, so the lint itself runs in that layout:

    $ cd <sim>/thread-flow && git rev-parse --git-common-dir
    .git
    $ ls ../spec/vale/vale.ini
    ../spec/vale/vale.ini
    $ xtask lint
    == Prose: Vale over the repository's Markdown (the org spec's rules)
       vale checked 116 Markdown files; 346 errors, 1875 warnings, 7948 suggestions; 0 on a changed line
    ...

The desk still resolving `D:/hopecurrent/spec`:

    $ cd D:/hopecurrent/wt/tf-vale && xtask lint
    == Prose: Vale over the repository's Markdown (the org spec's rules)
       vale checked 117 Markdown files; 346 errors, 1875 warnings, 7963 suggestions; 0 on a changed line
    ...

The fail case, the rules made unfindable by hand (the spec moved away), still loud:

    $ mv <sim>/spec <sim>/spec-away && cd <sim>/thread-flow && xtask lint
    == Prose: Vale over the repository's Markdown (the org spec's rules)
    lint: prose: the org spec's vale.ini is not beside this repo (../spec/vale/vale.ini), so the prose was not checked
    $ echo $?
    1
