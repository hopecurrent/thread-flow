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
- Removed `targets/first-page/` from thread-flow and the now-empty `targets/`.

## History

(filled in once the move is complete)

## Acceptance

(filled in once the checks run)
