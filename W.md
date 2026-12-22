# C3: the first target leaves thread-flow

Task C3 in `design/notes/2026-12-22-moving-the-weaves-out.md` (pull request #139),
following decision 0037. The directory `targets/first-page/` holds a page with a
form, the four checks that judge it, three deliberately broken copies, and the
two records `B1.md` and `B2.md`. It moves to a repository of its own,
`hopecurrent/first-page`, which is public. The target is the thing worked on, not
the app, so it belongs in its own repository.

## Log

- Worktree `D:/hopecurrent/wt/tf-C3` on branch `work/C3` from `origin/main`.
- Created the public repository `hopecurrent/first-page`.
- Moved the target. See "History" below for how.
- Added `package.json` (playwright) and `.github/workflows/check.yml`, so the new
  repository runs its own checks on every push. Today nothing runs them.
- Removed `targets/first-page/` from thread-flow. The `targets/` directory is now
  empty, and git tracks no empty directory, so it left with the files.

## History

`git subtree split -P targets/first-page` worked cleanly, and the split branch
held the target's three commits, rooted at the target. The split did not come
cleanly for a public repository, though: two of the moved files carried a desk
path (`D:/hopecurrent/thread-flow/app`), one as a playwright fallback in
`gate/check.mjs` and one in `B1.md`. A public repository must hold no machine
path, so the split history was rewritten with `git filter-repo --replace-text` to
neutralize that path in every commit, and the tip files were then cleaned by
hand. The target came with its history, sanitized.

## Acceptance

- New repository: https://github.com/hopecurrent/first-page (public).
- History came with it, sanitized (see the section "History").
- The checks run in the new repository, from its own `npm install`:

  ```
  $ node gate/check.mjs --tree . --brief brief.md
  PASS  the page answers and the heading says "Notes"
  PASS  the form posts and the answer is kept in answers.txt
  PASS  the console reports no error
  PASS  the page is unchanged when nothing changed

  gate: PASS (4/4)
  EXIT=0
  ```

  ```
  $ node gate/known-bad.mjs
  PASS (exit 0)  site/                    — known good
  FAIL (exit 1)  known-bad/heading-drift/ — the heading drifts from the brief
  FAIL (exit 1)  known-bad/answer-not-kept/ — the answer is not kept where the brief said
  FAIL (exit 1)  known-bad/script-throws/ — a script throws

  known-bad: PASS — the good passes, each break fails on its own check, and every check is accounted for
  EXIT=0
  ```

  Each break fails on its own check. The heading break trips the heading check,
  the form break trips the form check, and the script break trips the console
  check.
- The workflow file: `.github/workflows/check.yml`. It installs, runs the good
  page, and runs the known-bad set. Its first run passed:
  https://github.com/hopecurrent/first-page/actions/runs/51004851889
- thread-flow's removal pull request: #146
  (https://github.com/hopecurrent/thread-flow/pull/146).
