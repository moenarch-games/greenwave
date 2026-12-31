# Green Wave

A traffic engineering game for desktop and browser, played on places read from OpenStreetMap files. The README has how to play, the traffic model and the commands.

## Boundaries

- `greenwave-sim` owns the game. It draws nothing and reads no input. `greenwave-client` draws it and turns input into commands; it decides no rule.
- `import` turns an OpenStreetMap file into `network::Plain`. It is the only place that knows tags (`import/tags`) or `geo-io-osm`; the simulation and saves see typed lanes, links, junctions and buildings. What the parser lacks belongs in geo-analysis; there is no second parser here. `import/graph` joins the nodes of one crossing into one junction, `import/land` gives buildings to links, `import/scenery` reads what is only looked at.
- A file that cannot be played is refused with a sentence for the player. The limits stand at the top of `import.rs`; a page has to ask for the size before it loads a file.
- `scenery` has houses, green, water, paths and trees for the picture. It is read on its own and is no part of a district's hash: nothing in it may change an hour. A lesson's place gets houses and fields from `scenery::invent`.
- `network::Network` is `Plain` with what follows from it: the turns from lane to lane, where their paths conflict, and the movements signals speak about. It never changes in a game: the player changes how roads are used, not the roads. What the lanes are for is use as well: `Network::marked` gives a network with other lanes and the same links, junctions and people, `District::marked` the district with it, and `District::as_found` leads back. The other direction of a one-way street is a link without lanes. Demand and the district's hash come from the district as found only.
- `plan::District` is a network and how it was found. `plan::Plan` is the difference the player makes; `Command` is the only way to change it, and `Plan::cost` its price. Taking something back leaves no trace. `plan::yields` alone decides who waits for whom.
- `section` shares a road's width out: what fits, the markings there are (`Tool`), and what each took from whom. A road that is marked begins the hour again (`Command::SetLanes`); all other commands work at once. A closure (`Plan::shut`) is no lane but a cost in `World::learn`: a road closed to somebody feels an hour longer to him, so he takes it only where there is no other way.
- `signal` has the programmes and works times out, `controller` runs them while an hour is played (by the clock, by who is there, or by the queues) and lets buses go first where a programme says so (`Programme::buses`), `wave` has what neighbouring signals mean to each other. The client shows what `wave` says and works nothing out itself. What the client explains stands in its `words`.
- `lesson` has the lessons, one file each in `crates/greenwave-sim/lessons`: a `sketch` (junctions, roads, signals, who drives where), an hour and a goal. `sketch` makes the same `Plain` of it as the import does of a file. Their words are the client's. `pupil` has who does what it teaches in each, and who does half of it; `tests/lessons.rs` holds that the first pass and the others do not, on several days.
- `bus` has the lines, how often they run where the map does not say it, and who rides. `import/lines` lays the relations of the file onto the links. A line is no part of `Network::hash`, which seeds how signals are set, but of `District::hash`, which a save is checked by. A bus is a trip with a `run`; `Report` counts its riders and never the bus.
- `foot` has the pavements, the crossings and who walks where; it follows from the links and their lanes as the turns do, and is no part of a hash. `world/feet` moves the walkers and says who waits for whom. Nobody who walks is a trip: `Demand::strolls` has them, `Report::on_foot` counts them. How long a green has to be for them is `signal::least`, and every programme keeps to it. What a player builds for them is `Plan::helps`, laid over the crossings by `District::marked` like the lanes; `plan::helps` alone says what fits where.
- `demand` draws the trips from the district, the hour and a seed, never from the plan. That is what makes two plans comparable: keep it so.
- `world::World` is an hour being played; `World::tick` is the only way time passes. `vehicle` has the kinds and the following rule, `geometry::bends` how tight a drawn road is, `route` the choice of a way, `measure` the figures. `trial` plays an hour with another plan; the game's verdicts come from it, never from the hour on show.
- `replay::Session` records commands. A save is a district (its name, or a player's own network), an hour, a seed and commands: raise `replay::VERSION` when the same commands no longer give the same hour.
- `engineer` has the scripted engineers that tests and tools use. They play through the same plans and prices as anyone.
- `book` has what a junction carries by the Highway Capacity Manual, `yard` test junctions with an endless queue to hold the game against it. Neither is part of an hour: the game's rules are never read from the book, they are measured beside it.
- The simulation is deterministic: a fixed tick, no clock, no ambient randomness, `libm` for transcendental functions (`crates/greenwave-sim/clippy.toml` refuses the standard library's). `scripts/cross-build-hashes.sh` checks that native and `wasm32` agree.
- In the client, `game` is the game as the player holds it, `hud` the panels, `view` the picture, `app` the window, `stage` image files and `clicks.json`, the places `scripts/check-web.mjs` clicks with the figures it must find.
- `view` is made of `ground`, `streets`, `houses` and `traffic`, whose meshes are made in `mold`. `kit` reads the models and surfaces from the two kits in `assets/kits/`, `road-vehicles` and `street-kit`, by their names; `scripts/pack-kits.sh` packs them into `target/`. Their recipes are in `kits/` (`kits/README.md` says how to change one), and asset-tooling is the tool that runs them.
- The picture serves the traffic: queues, lights and signs must be told apart from any height. Houses have their real height down in the streets and are drawn lower the farther the camera is.
- The browser draws with WebGPU, or mirrors the render world into render-engine's WebGL 2 lane (`gpu/webgl.rs`, `web/webgl.js`). `scripts/fetch-webgl.sh` pins that lane to the revision of render-engine in `Cargo.toml`; raise both together.
- Reusable rendering, reading of map files, audio, input and settings belong in their own repositories, pinned by commit in `Cargo.toml`. Report what they lack there; keep a workaround here small and name its issue.
- Map data is OpenStreetMap's, under the ODbL: the game says so wherever a map shows, and `crates/greenwave-sim/districts/README.md` says where and when a file was taken. Take files from OpenStreetMap only, with `scripts/fetch-district.sh`.
- `docs/decisions/atlas.md` separates the owner's decisions from open questions. Do not record your own choice as decided.

## Checks

Before a push, run here:

- `scripts/pack-kits.sh` once, and after a model changes: the client and its tests need the models
- `cargo fmt --all -- --check`
- `cargo clippy` and `cargo test --locked` for what changed: `-p greenwave-sim` or `-p greenwave-client`, and a test's name where one covers it

CI (`Validate`) runs these on every pull request. Run one here only to reproduce a failure, with `heavy` in front:

- `rust`: `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --workspace --all-features --locked`, and `scripts/cross-build-hashes.sh`, the same hour on native and wasm32
- `wasm`: `cargo check --workspace --lib --target wasm32-unknown-unknown --locked`
- `page`, `stage` and `browser`: `scripts/build-web.sh`; `cargo run -p greenwave-client -- --screenshot target/shots`; then `node scripts/check-web.mjs PLAYWRIGHT_DIRECTORY target/web-check [URL]`: a district is begun, signals are changed, and the page's figures must be the native client's. It reaches WebGL 2 only; headless Chromium has no WebGPU. The pictures are the run's artifacts `stage` and `web-check`. Look at them after a change to what is drawn

Tools for looking at a result, started with `heavy` here:

- `cargo run --release -p greenwave-sim --example motion [-- DISTRICT]` after a change to how vehicles drive: what a stop costs each kind, how many a green lets through, and what shifting four signals in a row against each other is worth in each direction
- `cargo run --release -p greenwave-sim --example map -- FILE…|DISTRICT…` after a change to the import: what was read, and a drawing of it
- `--example held -- FIRST LAST [DISTRICT…]` tells what the time is lost by, behind whom, and where: read it before building a tool for something
- `--example buses -- FIRST LAST THREADS [DISTRICT…] [--often 0,1,2]` tells what the buses do to everybody, and which lines were read: look at it after a change to `import/lines` or `bus`
- `--example feet -- FIRST LAST THREADS [DISTRICT…]` tells what people on foot lose and what each way of running all signals, or switching them off, does to them and to drivers; `--example gaps` how long somebody waits at a road without help, beside the figure of the Highway Capacity Manual: look at both after a change to `foot` or `world/feet`
- `--example carries -- [DAYS] [saturation|side|left|right|others]` after a change to how people give way or follow each other: how many get over a test junction at a signal, out of a side road and to the left, beside the manual's figures; it takes half a minute. `tests/capacity.rs` holds the same curves. Judge such a change by this and never by what it does to a district
- `--example loads -- FIRST LAST THREADS [DISTRICT…]` tells what the junctions with signals see in the busiest quarter of an hour, what the manual says they would do with signs alone, and what the game says when one is switched off
- `--example tools -- FIRST LAST THREADS [DISTRICT…] [--only bus,short] [--keep 4] [--report 24]` after a change to `section`, `controller` or a price: every tool at every place alone. Every tool should help somewhere and harm elsewhere. The best of hundreds of places is mostly luck, so the days FIRST to LAST only pick places, and the figures told of them are from the 24 days after LAST, each with its standard error; a place that `may be chance` is named nowhere
- `… --at LINK|PLACE,…` tries the places given on the days FIRST to LAST. Before README, `words` or a report names a place, try it so on days that neither picked nor told it, and look at day 1 too: that is the day everybody plays. If nothing holds, say that instead of naming a place
- `--example waves -- FIRST LAST [DISTRICT…]` after a change to `wave`: what a green wave on each road gives those along it, and takes from those who come towards it and all others
- `--example lessons -- FIRST LAST [LESSON|FILE.json…] [--pupils]` after a change to the rules or a lesson: which scripted engineers pass it; with `--pupils`, on how many days whoever does what it teaches passes, and whoever does half of it. Ask at least 40 days that it was not tuned on: a change to how people drive has broken lessons before without a test noticing
- `--example places -- SEED [DISTRICT…]` tells where in a district each lesson might be found again, from a single day: only `tools --at` tells whether it is
- `--example join` tells whether holding back who joins a motorway could help
- `--example hour -- DISTRICT` tells one hour minute by minute, with the worst roads and whoever stands longest: nobody should stand for ever
- `--example engineers -- FIRST LAST THREADS [DISTRICT…]` after a change to the rules or prices: every scripted engineer plays every district and hour. Looking should beat doing nothing on most, no single rule should win everywhere, and what helps drivers should not always help cyclists. Judge a change on seeds, hours and districts it was not made for
