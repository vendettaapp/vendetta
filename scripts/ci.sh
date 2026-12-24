#!/usr/bin/env bash
# Runs a command for GitHub Actions. When it fails, its errors and last lines stand on the page of the run, where everyone
# can read them without an account.
#   scripts/ci.sh scripts/build-ios.sh
set -uo pipefail
log=$(mktemp)
"$@" 2>&1 | tee "$log" && exit 0
code=$?
# Without colours, and in one line, as GitHub wants it.
said() { sed -e $'s/\x1b\\[[0-9;]*m//g' -e 's/%/%25/g' | cut -c 1-400 | awk '{ printf "%s%%0A", $0 }'; }
errors=$(grep -E '(^|[^a-z])error(\[|:)' "$log" | sort -u | head -n 25 | said)
[ -z "$errors" ] || echo "::error title=Errors::$errors"
echo "::error title=Last lines::$(tail -n 40 "$log" | said)"
exit "$code"
