#!/bin/sh
# SPDX-License-Identifier: LicenseRef-Proprietary
# Run the owner's held-out tests against this worktree's build. The folder
# lives outside the worktree; the session does not see it.
set -eu
folder=${THREAD_FLOW_HELDOUT:?set THREAD_FLOW_HELDOUT to the held-out folder}
if [ ! -d "$folder" ]; then
  echo "the held-out folder is not there: $folder" >&2
  exit 2
fi
found=0
for case_file in "$folder"/*.sh; do
  [ -f "$case_file" ] || continue
  found=1
  echo "held-out: $case_file"
  sh "$case_file"
done
if [ "$found" -eq 0 ]; then
  echo "the held-out folder holds no .sh tests: $folder" >&2
  exit 2
fi
