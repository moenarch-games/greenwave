# The districts that come with the game

Map data © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright), available under
the [Open Database License 1.0](https://opendatacommons.org/licenses/odbl/1-0/). The rest of this
repository has its own license; these files keep theirs.

| File | Where | West, south, east, north | Taken |
| --- | --- | --- | --- |
| `hammer-strasse.osm.gz` | Münster, around Hammer Straße | 7.6190, 51.9440, 7.6330, 51.9540 | 2026-12-28 |
| `kolde-ring.osm.gz` | Münster, around Kolde-Ring and Weseler Straße | 7.6000, 51.9430, 7.6160, 51.9540 | 2026-12-28 |
| `eberstadt.osm.gz` | Darmstadt-Eberstadt and the A 5 | 8.6020, 49.8120, 8.6380, 49.8260 | 2026-12-28 |

They come from OpenStreetMap's own interface, `api.openstreetmap.org/api/0.6/map`, by
`scripts/fetch-district.sh`, which leaves out who edited what and when, and packs the rest. Nothing
else is changed. Roads are read from them as they are when the game starts; the shipped file is the
database, not a picture of it.
