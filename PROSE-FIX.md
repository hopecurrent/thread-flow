# PROSE-FIX, PR #129's macOS prose failure

Branch `work/loud`, worktree `D:/hopecurrent/wt/tf-loud`. The macOS leg failed only in
`Lint and test`, on the prose check, over this branch's own new prose. Rewrote the flagged
lines; did not weaken the check (no exclusion, no `vale` ignore, no ruleset edit, no
line-shuffling, no sentence deleted to dodge a rule).

## What ran

The desk resolves the org's rules: `cargo xtask lint` finds `../spec/vale/vale.ini` beside the
main checkout (`D:/hopecurrent/spec/vale/vale.ini`) and runs Vale with it. The acceptance is
the real command, `cargo xtask lint`, run in the worktree.

The branch forks from `467ed51`, before the prose check landed on `main` (commit `4950827`,
PR #124), so the branch's own `cargo xtask lint` had no prose step. CI runs on the pull
request's merge ref (branch + `main`), which is why the prose check runs there. This fix merges
`origin/main` into `work/loud` (GitHub reports PR #129 MERGEABLE, so it auto-merged with no
conflict) so the local command is the same check CI runs, and so the branch is no longer stale.
The merge commit is `chore(merge): bring main into work/loud`; it changes no Rust of this
branch's own (the PR diff against `main` stays unchanged).

## Before, `cargo xtask lint` (the same command, full prose section)

```
== Prose: Vale over the repository's Markdown (the org spec's rules)
FIX.md:13: warning (Voices.ColonReveal): Colon reveal: 'Fix: r'. Rewrite as a plain sentence.
FIX.md:27: error (Google.EmDash): Don't put a space before or after a dash.
FIX.md:32: error (write-good.So): Don't start a sentence with 'So '.
FIX.md:34: warning (Voices.ColonReveal): Colon reveal: 'Fix: u'. Rewrite as a plain sentence.
FIX.md:53: warning (write-good.TooWordy): 'equivalent' is too wordy.
FIX.md:64: error (Google.EmDash): Don't put a space before or after a dash.
FIX.md:68: error (Google.EmDash): Don't put a space before or after a dash.
FIX.md:6: error (Google.EmDash): Don't put a space before or after a dash.
FIX.md:71: warning (write-good.Passive): 'are fixed' may be passive voice. Use active voice if you can.
FIX.md:72: warning (write-good.Passive): 'is installed' may be passive voice. Use active voice if you can.
FIX.md:9: warning (write-good.Passive): 'be launched' may be passive voice. Use active voice if you can.
FIX.md:9: warning (write-good.Passive): 'was written' may be passive voice. Use active voice if you can.
FIX.md:9: warning (write-good.TooWordy): 'It was' is too wordy.
LOUD.md:101: error (Google.EmDash): Don't put a space before or after a dash.
LOUD.md:10: warning (write-good.Passive): 'are named' may be passive voice. Use active voice if you can.
LOUD.md:119: error (Google.EmDash): Don't put a space before or after a dash.
LOUD.md:132: warning (write-good.TooWordy): 'It is' is too wordy.
LOUD.md:133: error (Google.EmDash): Don't put a space before or after a dash.
LOUD.md:133: error (Google.EmDash): Don't put a space before or after a dash.
LOUD.md:137: error (Google.Units): Put a nonbreaking space between the number and the unit in '39s'.
LOUD.md:139: warning (write-good.Passive): 'is added' may be passive voice. Use active voice if you can.
LOUD.md:140: warning (write-good.Passive): 'are unchanged' may be passive voice. Use active voice if you can.
LOUD.md:142: error (Google.EmDash): Don't put a space before or after a dash.
LOUD.md:154: error (Google.EmDash): Don't put a space before or after a dash.
LOUD.md:159: error (Google.EmDash): Don't put a space before or after a dash.
LOUD.md:159: error (Google.EmDash): Don't put a space before or after a dash.
LOUD.md:160: warning (write-good.TooWordy): 'it is' is too wordy.
LOUD.md:169: warning (write-good.Passive): 'are named' may be passive voice. Use active voice if you can.
LOUD.md:170: warning (write-good.Passive): 'are left' may be passive voice. Use active voice if you can.
LOUD.md:1: warning (Voices.ColonReveal): Colon reveal: 'LOUD: c'. Rewrite as a plain sentence.
LOUD.md:20: warning (write-good.Passive): 'was skipped' may be passive voice. Use active voice if you can.
LOUD.md:34: error (Google.EmDash): Don't put a space before or after a dash.
LOUD.md:41: error (Google.EmDash): Don't put a space before or after a dash.
LOUD.md:54: error (Google.EmDash): Don't put a space before or after a dash.
LOUD.md:54: warning (write-good.Passive): 'was appended' may be passive voice. Use active voice if you can.
LOUD.md:55: warning (write-good.Passive): 'is used' may be passive voice. Use active voice if you can.
LOUD.md:66: warning (write-good.Passive): 'is unaffected' may be passive voice. Use active voice if you can.
LOUD.md:6: warning (write-good.Passive): 'was read' may be passive voice. Use active voice if you can.
LOUD.md:6: warning (write-good.TooWordy): 'it was' is too wordy.
LOUD.md:74: error (Google.EmDash): Don't put a space before or after a dash.
LOUD.md:76: error (Google.EmDash): Don't put a space before or after a dash.
LOUD.md:97: warning (write-good.Passive): 'is unchanged' may be passive voice. Use active voice if you can.
TESTING.md:81: warning (write-good.TooWordy): 'it is' is too wordy.
   vale checked 130 Markdown files; 430 errors, 2018 warnings, 8474 suggestions; 43 on a changed line
lint: prose: 43 warning(s) or error(s) stand on a changed line; rewrite those lines
```

**43 findings stood on a changed line** (FIX.md 13, LOUD.md 29, TESTING.md 1).

## After, `cargo xtask lint`

```
== Prose: Vale over the repository's Markdown (the org spec's rules)
   vale checked 130 Markdown files; 411 errors, 1994 warnings, 8455 suggestions; 0 on a changed line
== Rust: rustfmt, clippy, cargo-semver-checks (Google's Rust guide)
lint: clean in what ran; 1 check skipped: app/node_modules; `cargo xtask setup` installs them
```

**0 on a changed line**, and `lint: clean`. The one skip is `app/node_modules` (the desk has no
`node_modules`; `cargo xtask setup` installs them), the desk's normal state, not a prose skip.
The prose check ran and found nothing on a changed line.

## One before/after line per rule the check named

- `Google.EmDash` (error, spaced dash). Before: `## Finding 1 — zero tests must fail` →
  After: `## Finding 1, zero tests must fail`. (Also `**FAIL** — the desk skips ...` →
  `**FAIL**, the desk skips ...`; `the change — exactly what should gate a merge — so ...` →
  `the change, exactly what should gate a merge, so ...`.)
- `write-good.Passive` (warning). Before: `a selection that has tests is unaffected:` →
  After: `a selection that has tests still passes:`. (Also `it was read with` → `the branch read
  it with`; `a lint tool was skipped` → `the run skips a lint tool`; `No new step is added` →
  `The change adds no new step`; `are unchanged` → `stay unchanged`; `are named` → `names`.)
- `write-good.TooWordy` (warning). Before: `It is the one check that catches ...` →
  After: `This is the one check that catches ...`. (Also `it was` → `the branch read it`;
  `it is no worse` → `it's no worse`; `the equivalent crate tests` → `the crate tests`.)
- `write-good.So` (error). Before: `So the plan's output text changed for a legitimate reason.`
  → After: `The plan's output text changed for a legitimate reason.`
- `Voices.ColonReveal` (warning). Before: `# LOUD: checks that cannot fail` →
  After: `# LOUD, checks that cannot fail`. (Also `Fix: route it through ...` → `Route it
  through ...`; `Fix: update the snapshot ...` → `Update the snapshot ...`.)
- `Google.Units` (error). Before: `5 mutants took ~35–39s` → After: `5 mutants took ~35–39 s`
  (a space between the number and the unit; Vale accepts a regular space here, so this fix uses
  one rather than an invisible nonbreaking space).

## Findings left unfixed

None from the CI check. Every finding `cargo xtask lint` named was a real style fault in prose
this branch wrote, and each rewrite keeps what its sentence says. Three notes for the person:

- The `Google.EmDash` rule carries an `edit` action (`trim` the spaces), and Vale then skips
  some later matches in the same file: it flagged 12 of the ~15 spaced dashes in `LOUD.md`.
  This fix rewrites every spaced dash in the two new files rather than only the reported ones,
  so the doc reads consistently and no dash surfaces on a later run.
- `Google.Units` asks for a nonbreaking space; Vale passes a regular space too, and this fix
  uses a regular one so the character is visible in the diff.
- The hook's own `prose-check.sh` finds an older Vale (3.26.0, the WinGet build) than CI's
  (3.30.0, from `brew install vale`). The older one flags `Google.Headings` on the
  `LOUD, checks that cannot fail` heading, wanting sentence-style capitalization; the newer one
  does not, and the all-caps name is the doc's own. That rule does not fit that line, so the
  heading stays.

## Files touched

`LOUD.md`, `FIX.md`, `TESTING.md` (prose only). No Rust, no test, no workflow changed.
