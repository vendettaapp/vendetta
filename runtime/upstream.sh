#!/usr/bin/env bash
# Checks out M-Extension-Server (MPL-2.0) in FOLDER, at the commit that both apps are built with.
# It provides the Android classes and Mihon's source interface, which extensions expect.
#   runtime/upstream.sh FOLDER
set -euo pipefail
source=https://github.com/1Selxo/M-Extension-Server
commit=c482b09e43b6e6c35a21a7896b2646a59195fd6d

mkdir -p "$1"
# Parallel builds would fail on git's own lock.
if command -v flock >/dev/null; then exec 8>"$1.git.lock"; flock 8; fi
[ -d "$1/.git" ] || git clone --quiet --no-checkout "$source" "$1"
cd "$1"
git cat-file -e "$commit" 2>/dev/null || git fetch --quiet origin "$commit"
git checkout --quiet --force "$commit"
git clean -fdxq -e .gradle -e build
