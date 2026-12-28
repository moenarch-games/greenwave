#!/usr/bin/env bash
# Takes a district from OpenStreetMap's own API, as its website's export does, and leaves out who
# edited what and when: the game has no use for it.
#
#   scripts/fetch-district.sh NAME WEST,SOUTH,EAST,NORTH [FILE]
#
# With FILE, an export that is there already is cut down instead. The data is © OpenStreetMap
# contributors, under the ODbL; crates/greenwave-sim/districts/README.md says what was taken when.
set -euo pipefail
cd "$(dirname "$0")/.."
name=$1 box=$2 file=${3:-}
if [[ -z "$file" ]]; then
  file=$(mktemp)
  trap 'rm -f "$file"' EXIT
  curl -fsS -A curl --max-time 180 -o "$file" "https://api.openstreetmap.org/api/0.6/map?bbox=$box"
fi
sed -E '/<(node|way|relation) /s/ (visible|version|changeset|timestamp|user|uid)="[^"]*"//g' "$file" |
  gzip -9n >"crates/greenwave-sim/districts/$name.osm.gz"
