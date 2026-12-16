#!/usr/bin/env sh
# Modified for Veyra (2026-12-03): Read sequences.txt from XDG veyra state dir.

cat "${XDG_STATE_HOME:-$HOME/.local/state}/veyra/sequences.txt" 2>/dev/null

exec "$@"
