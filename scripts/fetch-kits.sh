#!/usr/bin/env bash
# Fetches the models, two of asset-tooling's releases, into target/. The releases are rolling, so
# assets/kits.pin.json names each archive by its hash: one published since fails here until the pin
# is raised.
set -euo pipefail
cd "$(dirname "$0")/.."

pin=assets/kits.pin.json
mkdir -p target
work="$(mktemp target/kit.XXXXXX)"
trap 'rm -f "$work"' EXIT
python3 -I -c 'import json, sys
for kit in json.load(open(sys.argv[1]))["kits"]: print(kit["release"], kit["tar"], kit["sha256"])' "$pin" |
  while read -r release tar digest; do
    kit="target/${tar##*/}"
    matches() { echo "$digest  $1" | sha256sum --check --status >/dev/null 2>&1; }
    matches "$kit" && continue
    curl -fsSL --retry 3 --max-time 120 --max-filesize 16777216 -o "$work" "$tar"
    if ! matches "$work"; then
      echo "$release has changed: raise $pin to $(sha256sum "$work" | cut -d' ' -f1)" >&2
      exit 1
    fi
    cp "$work" "$kit"
    echo "$release is in $kit"
  done
