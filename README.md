# Green Wave

A traffic game for desktop and browser: you are the traffic engineer of a real place, read from an
OpenStreetMap file. Its roads are what they are. You change how they are used, and the same people
on the same errands show what that was worth.

**Play it in the browser: <https://moenarch-games.github.io/greenwave/>**

![Two junctions at Eberstadt in the morning](docs/eberstadt.jpg)

## Learn it first

Ten short lessons on the title page, each a small place made for one idea. A lesson says what is
wrong, you change something, the same people drive again, and it is passed when they lose so much
less.

| Lesson | What it is about | Where a district has a place for it |
| --- | --- | --- |
| What a stop costs | long greens on a busy road | Hammer Straße in the evening: Weseler Straße at Geiststraße |
| What a bend costs | a road that turns needs more green | Kolde-Ring: from Sperlichstraße into Weseler Straße |
| Who goes first | a priority road instead of right before left | Kolde-Ring, a little: Sperlichstraße at Dunantstraße |
| Count, then set | times worked out from who comes | Hammer Straße, most of all in the evening |
| The green wave | neighbours timed to each other | Hammer Straße: from Goebenstraße to Geiststraße |
| Signals that see | actuated signals where few come | every district at midday |
| Room behind the line | pressure where a short road fills up | Kolde-Ring in the morning: Weseler Straße at Sperlichstraße |
| Room to wait | a short lane for those who turn left | Hammer Straße in the morning: Hammer Straße before Jägerstraße |
| Who pays for a cycle lane | a car lane that is spare, and one that is not | Eberstadt in the evening: Ostendstraße, then Karlsruher Straße |
| Where does it go? | a closed street moves its cars to the signals | Eberstadt in the evening: Ostendstraße before Eberstädter Straße |

## How to play

Choose a district and an hour. White rings on the map are junctions with signals; people who stand
colour the road behind them yellow, orange and red.

1. **Wait for the first column** of the table at the left: the whole hour as you found it, played
   behind the map. What people *lose* is the time they take over the same way on empty roads.
2. **Click a ring.** The panel at the right shows the signals' phases: who has green together, for
   how long, and how long people stood for it in the hour. Give more green where more stand. The
   map goes on with your change at once, and the hour is played again behind it; *before* and *now*
   then tell what it was worth, for cars, lorries and bicycles apart.
3. **Choose the phases**: roads that face each other together, left turns apart, or one road after
   the other. Between two phases nobody goes for five seconds, so fewer phases let more through,
   until those who turn left find no gap. Signals can be switched off only at small junctions: where a
   road has more than one lane in a direction, people on foot need them.
4. **Choose how signals are run.** *Fixed* goes by the clock. *Work out* shares the clock's times out
   by who came. *Actuated* signals see who comes: they stay green while somebody does and leave out
   whoever is not there. *Pressure* gives green to the phase with most before it and least room taken
   behind it. The last two need loops in the road, which cost more than new times.
5. **Make a green wave.** Under fixed times the panel says when those the next signals let go arrive:
   "wait 14 s", or "find green". *Match* sets this cycle so that they do, *Wave* those of the whole
   road. That suits one direction; the other pays.
6. **See what slows people.** `V` changes what the map shows; one view colours each road by what costs
   most time on it: a bend, a turn over the junction, getting going again, the queue, or the line.
   Come near and click somebody on the way: the panel tells his speed, what the road allows, and
   what is between the two.
7. **Click a road** for its limit, how fast it is driven and why not faster, and a junction without signals for its right of way: right before
   left, give way, stop, and which road goes first.
8. **Mark its lanes anew.** The panel shows the road from kerb to kerb: whose each lane is, where it
   leads, how wide it is, and how long people stood in it. A road is only so wide. The left lane can be
   kept for turning left; before a junction a short lane for it can be cut out of the width; bicycles can
   have lanes, beside the cars' where there is room, with narrower and slower lanes for cars where there
   is just enough, or in place of a lane for cars. The panel names what was paid and by whom. Roads are
   marked at night, so the hour begins again.
9. **Say which way it goes, and to whom it is closed.** Under *Access* a road becomes one-way: the lanes
   of the other direction go to those who still drive there, to bicycles in both directions, or to
   nobody. A one-way street can be turned round or opened. A road can be closed to lorries, to cars as
   well, or to all who only come through; whoever lives there still gets home. Nobody stays away because
   of it: they take another road, and the queue is there now.
10. **Meet the goal**: so much less lost than as found, for no more than €30,000, with as many arriving,
   and paid for neither by those who drive nor by those who cycle. What you take back costs nothing. How
   much is asked for depends on the place and the hour, for your own files as well: when you begin, the
   game tries four things anybody would do without looking twice, and asks for something halfway between
   what the best cheap one saves and what the best one saves for all the money.

`Tab` goes to the next signals, `F` to the next phase, `G` and `B` give it more or less green, `,` and
`.` shift the cycle, `L` changes the layout, `V` what the map shows, `R` plays the hour again, `Space`
pauses, `1` to `3` set the speed. Drag moves the map, the right button turns it, the wheel zooms.

## Your own place

On [openstreetmap.org](https://www.openstreetmap.org), *Export* gives a file of any place; two to six
square kilometres are a good size. In the browser choose *Open a map file* or drop the file on the
page; the desktop client takes it as an argument or dropped on its window. It reads `.osm` and
`.osm.pbf`, packed with gzip or not.

A file may have up to 60 MB, 160 MB unpacked, 700,000 elements with a road or a building, and 3,000
stretches of road from junction to junction. A larger one is refused with a sentence before anything
hangs. The file stays on your computer; the save holds the roads read from it.

## What the traffic is, and what it is not

Every car, lorry and bicycle is on the road by itself, in steps of half a second. Each has a place
to set out from, a place to go to, and takes the way that is fastest by what it has heard of the
queues. It gets going as its kind does (a car takes 9 seconds to 50 km/h, a lorry 22), brakes before
a bend or a turn to the speed it can take it at, comes to a crossing slowly where others may go first
and no signal says so, keeps a distance it can stop in, changes to the lane its next turn needs (one that ends up in the wrong
lane takes another way), waits at a red light, gives way by the signs or to
the right, and enters a junction only when there is room behind it: a queue that reaches back blocks
the junction before. Slow traffic is polite: everybody lets one in where a lane ends, and whoever
has waited for long at a side road. Bicycles are slower, need less room, may use lanes and paths
cars may not, and share the lane with cars where they have none of their own; a car passes them
where the lane beside is free.

How wide a road is stands in few maps. Where it does not, the game takes the lanes there are, each as
wide as usual for its road, and the cars parked beside them, and the panel says so. In lanes narrower
than three metres nobody drives over 40 km/h.

How tight a bend is follows from the drawn line, which is smoothed first: where a curve is drawn with
two or three points, its speed is a guess. Turning over a junction is a tight bend like any other.
Hills are not in the file, so a lorry climbs as fast as it rolls.

It cannot show: accidents, people on foot and the green they need, parking, buses, one car
overtaking another through the oncoming lane, impatience, or people who give up a trip because of
the queue. A map file says neither how signals are timed nor where people go, nor how many: the
signals are timed for an average day by the size of the roads and the buildings, and there is as
much traffic as the busiest of them can just bear. These are guesses, so the figures compare your
plans with each other and tell nothing about the real place.

## What the picture is, and what it is not

Houses, their floors, roofs and colours, lawns, woods, water, paths, trees, bus stops and crossings are
where the map has them. What it does not say is made up from a house's size and kind: its windows, most
of its colours, and street lamps and garden trees altogether. Seen from high up houses are drawn lower
than they are, so that they do not hide the streets. Everything lies on one level: a bridge is drawn as
a crossing road.

![Hammer Straße from close by](docs/hammer-strasse.jpg)

Signals show their phase on the post and on the stop line, signs follow the plan, brake lamps and
indicators what a driver does.

## What plans are worth

Scripted engineers play the same hours (`cargo run --release -p greenwave-sim --example engineers`).
Time lost that each saves, on days it did not plan for, morning / midday / evening. The rules were
made at the first three places; the last three, in Göttingen, Bremen and Braunschweig, were looked at
only once they were done.

| | Actuated, for €40,000 | Pressure everywhere | Times worked out | Looks and tries, 40 times |
| --- | --- | --- | --- | --- |
| Hammer Straße | 28 / 34 / 48 % | 30 / 54 / 52 % | 14 / 15 / 37 % | 7 / 11 / 33 % |
| Kolde-Ring | 57 / 48 / 32 % | 64 / 50 / 19 % | 35 / 8 / 3 % | 58 / 32 / 20 % |
| Eberstadt | 37 / 27 / 16 % | 43 / 33 / −24 % | 17 / 1 / 10 % | 27 / 23 / 10 % |
| Göttingen, Weender Landstraße | 19 / 26 / 2 % | 25 / 47 / −5 % | 6 / 18 / −64 % | 4 / 9 / −6 % |
| Bremen, Schwachhauser Heerstraße | 29 / 45 / 38 % | 42 / 57 / 48 % | 12 / 19 / 13 % | 13 / 27 / 27 % |
| Braunschweig, Hamburger Straße | 9 / 29 / 6 % | 9 / 26 / 7 % | 4 / −4 / −9 % | 6 / −2 / 4 % |

- **Actuated** signals are the best use of the money nearly everywhere, most of all where few come: at
  a third of the traffic they save 72 % at Kolde-Ring, at half as much again 11 %.
- **Pressure** everywhere costs two to six times the budget. It is worth its price at single signals with
  a short road behind them, and harms where many junctions are full at once.
- **Times worked out** are the cheapest help, and wrong where a road does not get rid of its queue.
- **A green wave** is good for those who drive along it and for nobody else: along Hammer Straße from
  Goebenstraße to Geiststraße they lose 69 s before and 49 s after at midday, those who come the other
  way 55 s and 64 s. Few go all the way, so all together gain nothing.
- A cycle of 120 seconds, left turns always apart, or 30 km/h on every road make nearly every hour
  worse. A cycle of 50 seconds helps at some places and harms at others.

## Building it

```sh
scripts/fetch-kits.sh                               # the models, once
cargo run --release -p greenwave-client             # play
cargo run --release -p greenwave-client -- my.osm   # play your own place
scripts/build-web.sh                                # the page, into web/dist
```

Rust as `rust-toolchain.toml` says; Linux needs `libasound2-dev`. [AGENTS.md](AGENTS.md) has how the
code is divided and how it is checked, [the Decision Atlas](docs/decisions/atlas.md) what is decided
and what is open.

## Credits

Map data © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright), under the
[Open Database License](https://opendatacommons.org/licenses/odbl/1-0/). The districts that come with
the game were taken on 2026-12-28; [their README](crates/greenwave-sim/districts/README.md) says
where. The font is Barlow Semi Condensed, under the SIL Open Font License.

Models and surfaces are [asset-tooling](https://github.com/moritzbrantner/asset-tooling)'s road vehicles and
street kit. The cars, the van and the lorry are adapted from the Free Low Poly Vehicles Pack by Rgsdev,
the bicycle from Quaternius' LowPoly Public Transport, both CC0.

The game is built on [render-engine](https://github.com/moritzbrantner/render-engine),
[geo-analysis](https://github.com/moritzbrantner/geo-analysis),
[game-audio](https://github.com/moritzbrantner/game-audio),
[input-bindings](https://github.com/moritzbrantner/input-bindings) and
[settings](https://github.com/moritzbrantner/settings).
