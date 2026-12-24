#!/usr/bin/env bash
# Puts M-Extension-Server (MPL-2.0) into FOLDER, untouched, at the one commit that both apps are built with.
# The Android classes and the source interface that extensions expect come from it.
#   runtime/upstream.sh FOLDER
set -euo pipefail
source=https://github.com/1Selxo/M-Extension-Server
commit=c482b09e43b6e6c35a21a7896b2646a59195fd6d

mkdir -p "$1"
[ -d "$1/.git" ] || git clone --quiet --no-checkout "$source" "$1"
cd "$1"
git cat-file -e "$commit" 2>/dev/null || git fetch --quiet origin "$commit"
git checkout --quiet --force "$commit"
git clean -fdxq -e .gradle -e build
