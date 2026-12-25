#!/bin/bash
# SPDX-License-Identifier: LicenseRef-Proprietary
# The pre-push hook hands git's arguments and standard input to the spec's
# tools/sanitize-push.sh, from the main checkout and from a worktree under it,
# and runs no python3 of its own: on Windows python3 is a Store alias that
# exits 49. On Windows (MSYS) it also hands the check a path a native Python
# can open: `pwd -P` answers a POSIX path, which the check's Python cannot
# read. cargo xtask check runs this.
set -euo pipefail
REPO="$(cd "$(dirname "$0")/../.." && pwd -P)"
T="$(mktemp -d)"
trap 'rm -rf "$T"' EXIT

# A stand-in spec whose check says what it was handed and, in $0, the path it
# was handed as, and a python3 that fails the way the Windows alias does.
mkdir -p "$T/spec/tools" "$T/bin" "$T/repo/.githooks"
cat >"$T/spec/tools/sanitize-push.sh" <<'EOF'
#!/bin/sh
printf 'handed: %s %s\n' "$2" "$(cat)"
printf '%s\n' "$0" >"${SCRIPT_PATH_FILE:-/dev/null}"
EOF
printf 'print("sanitize: clean")\n' >"$T/spec/tools/sanitize.py"
printf '#!/bin/sh\nexit 49\n' >"$T/bin/python3"
chmod +x "$T/bin/python3"
cp "$REPO/.githooks/pre-push" "$T/repo/.githooks/"
cd "$T/repo"
git init -q
git -c user.name=test -c user.email=test@test commit -q --allow-empty -m init
git worktree add -q .claude/worktrees/lane

url="https://github.com/hopecurrent/example.git"
refs="refs/heads/lane 1111111111111111111111111111111111111111 refs/heads/lane 0000000000000000000000000000000000000000"
want="handed: $url $refs"

fail=0
for dir in "$T/repo" "$T/repo/.claude/worktrees/lane"; do
  rm -f "$T/script_path"
  out="$(cd "$dir" && printf '%s\n' "$refs" \
    | PATH="$T/bin:$PATH" SCRIPT_PATH_FILE="$T/script_path" \
      sh "$T/repo/.githooks/pre-push" origin "$url" 2>&1)" || true
  if [ "$out" = "$want" ]; then
    echo "ok: the hook handed over from ${dir#"$T"/}"
  else
    echo "FAILED: the hook did not hand over from ${dir#"$T"/}: $out"
    fail=1
  fi
  # On Windows (MSYS) the check runs a native Python, which cannot open a
  # POSIX path, so the hook must hand the check a drive-letter path.
  if command -v cygpath >/dev/null 2>&1; then
    handed="$(cat "$T/script_path")"
    case "$handed" in
      [A-Za-z]:/*) echo "ok: the check got a Windows path from ${dir#"$T"/}" ;;
      *)
        echo "FAILED: the check got a POSIX path from ${dir#"$T"/}: $handed"
        fail=1
        ;;
    esac
  fi
done
exit "$fail"
