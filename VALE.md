# The Vale prose check, and why it never ran

Branch `work/vale`, worktree `D:/hopecurrent/wt/tf-vale`, from `origin/main`.

## The fault

`cargo xtask lint` ends with `lint: clean in what ran; 1 check skipped: app/node_modules`, and it never touches prose. `crates/xtask/src/lint.rs` had no prose step at all, though `AGENTS.md` says that `cargo xtask lint` runs every code, test, prose, and duplication check. The green light says nothing about prose. The only prose pass wired into the repo is the org spec's `spec/vale/prose-check.sh`, which `.githooks/pre-commit` runs.

## The real error, by hand

`vale` is 3.30.0, at `D:/hopecurrent/tools/bin/weave/vale.exe`. The spec's own config works when it gets a native path.

    vale --config D:/hopecurrent/spec/vale/vale.ini README.md

The prose pass hands it a Unix path instead. `prose-check.sh` computes its own folder with `pwd -P`, which on MSYS gives `/d/hopecurrent/spec/vale`, so it runs

    vale --config /d/hopecurrent/spec/vale/vale.ini staged.md

and the native Windows `vale.exe` cannot open a `/d/...` path.

    E100 [--config] Runtime error
    path '/d/hopecurrent/spec/vale/vale.ini' does not exist

A path that only a Unix machine has went to a native Windows program. That is the whole fault. `prose-check.sh` then prints `prose: Vale failed on <file>; prose not checked` and exits 0, so the commit goes through with the prose unchecked.

## The fix

1. `crates/xtask/src/lint.rs` gains a `prose` step. It runs Vale over the repo's Markdown with the org spec's `vale/vale.ini`, resolved to a native absolute path, and it gates only on the lines this branch changes. That is the org's own rule, that the old text stays quiet until someone edits it. The step fails, and never skips and never says clean, when Vale is missing, when the config is missing, when Vale refuses the config with exit 2 or more, or when a warning or error stands on a changed line.
2. `spec/vale/prose-check.sh` hands Vale a native path, through `cygpath -w` where it exists, so the hook's prose pass runs on Windows too.
3. `.githooks/pre-commit` no longer lets a prose pass that could not run pass silently: a missing spec, or a check that says `not checked`, stops the commit.

## Acceptance

`vale --version`

    vale version 3.30.0

The hand-run that shows the original error, with the config path MSYS gives:

    $ vale --config /d/hopecurrent/spec/vale/vale.ini staged.md
    E100 [--config] Runtime error
    path '/d/hopecurrent/spec/vale/vale.ini' does not exist

The same hand-run, clean, naming the file it checked:

    $ vale --config D:/hopecurrent/spec/vale/vale.ini README.md
    README.md
     1:3    warning     'Thread Flow' should use sentence-style capitalization.   Google.Headings
     ...
    ✖ 0 errors, 3 warnings and 15 suggestions in 1 file.

The prose pass itself, over a changed line, now runs and stops the commit:

    $ sh spec/vale/prose-check.sh
    README.md:87: warning (Google.Will): Avoid using 'will'.
    README.md:87: warning (HopeCurrent.ForcedShutdown): ... not 'kill' ...
    prose: a warning or an error is on a changed line; the commit stopped.

`cargo xtask lint`, its prose step and its last line:

    == Prose: Vale over the repository's Markdown (the org spec's rules)
       vale checked 116 Markdown files; 346 errors, 1875 warnings, 7943 suggestions; 0 on a changed line
    ...
    lint: clean in what ran; 1 check skipped: app/node_modules; `cargo xtask setup` installs them

The fail case, a bad line in a scratch file, then removed:

    $ printf '# Scratch\n\nThe supervisor will kill it.\n' > SCRATCH-PROSE.md
    $ cargo xtask lint
    SCRATCH-PROSE.md:3: warning (Google.Will): Avoid using 'will'.
    SCRATCH-PROSE.md:3: warning (HopeCurrent.ForcedShutdown): ... not 'kill' ...
    lint: prose: 2 warning(s) or error(s) stand on a changed line; rewrite those lines
    $ rm SCRATCH-PROSE.md

A dead check fails loudly, never a skip and never clean:

    $ cargo xtask lint        # with no vale on the PATH
    lint: prose: vale is not installed, so the prose was not checked (https://vale.sh)

## What remains

The repo's Markdown carries 346 errors and 1875 warnings from the org's rules, all on lines
this branch does not change, so the prose step leaves them quiet, as the org's own rule says.
They are real findings for a later pass over the docs, not silence.
