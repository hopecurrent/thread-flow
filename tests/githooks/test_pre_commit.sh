#!/bin/bash
# SPDX-License-Identifier: LicenseRef-Proprietary
# The pre-commit hook runs the rules' prose check from the main checkout and
# from a worktree under it: the rules sit beside the main checkout, never
# beside a worktree. cargo xtask check runs this.
set -euo pipefail
REPO="$(cd "$(dirname "$0")/../.." && pwd -P)"
T="$(mktemp -d)"
trap 'rm -rf "$T"' EXIT

# A stand-in rules folder whose prose check only says where it ran.
mkdir -p "$T/rules/vale" "$T/repo/.githooks"
printf '#!/bin/sh\necho "prose: ran"\n' >"$T/rules/vale/prose-check.sh"
cp "$REPO/.githooks/pre-commit" "$T/repo/.githooks/"
cd "$T/repo"
git init -q
git -c user.name=test -c user.email=test@test commit -q --allow-empty -m init
git worktree add -q .claude/worktrees/lane

fail=0
for dir in "$T/repo" "$T/repo/.claude/worktrees/lane"; do
  out="$(cd "$dir" && sh "$T/repo/.githooks/pre-commit" 2>&1)" || true
  if [ "$out" = "prose: ran" ]; then
    echo "ok: the prose check ran from ${dir#"$T"/}"
  else
    echo "FAILED: the prose check did not run from ${dir#"$T"/}: $out"
    fail=1
  fi
done
exit "$fail"
