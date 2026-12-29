#!/bin/sh
# SPDX-License-Identifier: LicenseRef-Proprietary
#
# Runs the walk-through weave on this device, in the foreground, at the port
# walk-through.json names: builds the weave's one command, fetches the
# pinned `stol` when it is not here, and starts it with the threading
# (specs/12-walk-through.md, WALK-threading). The model's key is read from
# OPENROUTER_API_KEY when the model reads a statement or an answer.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../.."
cargo build -p thread-flow-walk
stol=$(cargo xtask stol | tail -n 1)
exec "$stol" --host "$here/walk-through.json"
