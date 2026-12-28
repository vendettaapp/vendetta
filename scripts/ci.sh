#!/usr/bin/env bash
# Runs a command in GitHub Actions. If it fails, its errors and last lines are added to the run as annotations, which can be read
# without an account, unlike the log.
#   scripts/ci.sh scripts/build-ios.sh
set -uo pipefail
log=$(mktemp)
"$@" 2>&1 | tee "$log" && exit 0
code=$?
# Removes colours and escapes line breaks, because an annotation has to be a single line.
escape() { sed -e $'s/\x1b\\[[0-9;]*m//g' -e 's/%/%25/g' | cut -c 1-400 | awk '{ printf "%s%%0A", $0 }'; }
errors=$(grep -E '(^|[^a-z])error(\[|:)' "$log" | sort -u | head -n 25 | escape)
[ -z "$errors" ] || echo "::error title=Errors::$errors"
echo "::error title=Last lines::$(tail -n 40 "$log" | escape)"
exit "$code"
