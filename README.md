# Green Wave

A traffic game for desktop and browser: you are the traffic engineer of a real place, read from an
OpenStreetMap file. Its roads are what they are. You change how they are used, and the same people
on the same errands show what that was worth.

**Play it in the browser: <https://moenarch-games.github.io/greenwave/>**

![Two junctions at Eberstadt in the morning](docs/eberstadt.jpg)

## Learn it first

Twelve short lessons on the title page, each a small place made for one idea. A lesson says what is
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
| Forty at a red light | signals that know a bus is coming | Hammer Straße in the morning: Hammer Straße at Goebenstraße |
| Past the queue | a bus lane where the queue stands, and times for who is left | Hammer Straße in the morning: Weseler Straße before Brunnenstraße |

## How to play

Choose a district and an hour. White rings on the map are junctions with signals; people who stand
colour the road behind them yellow, orange and red.

1. **Wait for the first column** of the table at the left: the whole hour as you found it, played
   behind the map. What people *lose* is the time they take over the same way on empty roads.
2. **Click a ring.** The panel at the right shows the signals' phases: who has green together, for
   how long, and how long people stood for it in the hour. Give more green where more stand. The
   map goes on with your change at once, and the hour is played again behind it; *before* and *now*
   then tell what it was worth, for cars, lorries, bicycles and those who go by bus apart.
3. **Choose the phases**: roads that face each other together, left turns apart, or one road after
   the other. Between two phases nobody goes for five seconds, so fewer phases let more through,
   until those who turn left find no gap. Signals can be switched off only at small junctions: where a
   road has more than one lane in a direction, people on foot need them.
4. **Choose how signals are run.** *Fixed* goes by the clock. *Work out* shares the clock's times out
   by who came. *Actuated* signals see who comes: they stay green while somebody does and leave out
   whoever is not there. *Pressure* gives green to the phase with most before it and least room taken
   behind it. The last two need loops in the road, which cost more than new times. *Buses first*, under
   any of them, lets a bus tell the signals that it comes: its green waits for it or comes early.
5. **Make a green wave.** Under fixed times the panel says when those the next signals let go arrive:
   "wait 14 s", or "find green". *Match* sets this cycle so that they do, *Wave* those of the whole
   road. That suits one direction; the other pays.
6. **See what slows people.** `V` changes what the map shows; one view colours each road by what costs
   most time on it: a bend, a turn over the junction, getting going again, the queue, or the line.
   Come near and click somebody on the way: the panel tells his speed, what the road allows, and
   what is between the two. For a bus it tells its line, its next stop and how many ride in it.
7. **Click a road** for its limit, how fast it is driven and why not faster, and a junction without signals for its right of way: right before
   left, give way, stop, and which road goes first.
8. **Mark its lanes anew.** The panel shows the road from kerb to kerb: whose each lane is, where it
   leads, how wide it is, and how long people stood in it. A road is only so wide. The left lane can be
   kept for turning left; before a junction a short lane for it can be cut out of the width; bicycles can
   have lanes, beside the cars' where there is room, with narrower and slower lanes for cars where there
   is just enough, or in place of a lane for cars. Where a line goes, buses can have a lane in the
   same ways, one direction at a time; bicycles without a lane of their own ride in it. The panel names what was paid and by whom. Roads are
   marked at night, so the hour begins again.
9. **Say which way it goes, and to whom it is closed.** Under *Access* a road becomes one-way: the lanes
   of the other direction go to those who still drive there, to bicycles in both directions, or to
   nobody. A one-way street can be turned round or opened. A road can be closed to lorries, to cars as
   well, or to all who only come through; whoever lives there still gets home. Nobody stays away because
   of it: they take another road, and the queue is there now.
10. **Meet the goal**: so much less lost than as found, for no more than €30,000, with as many arriving,
   and paid for by nobody: not by those who drive, not by those who cycle, not by those who go by bus. What you take back costs nothing. How
   much is asked for depends on the place and the hour, for your own files as well: when you begin, the
   game tries five things anybody would do without looking twice, and asks for something halfway between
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

**Buses** follow the lines the map has and stop where it says, in the road: whoever drives behind one
waits. A bus is a dozen metres long, slow to get going, and stands for as long as people get on and
off. Each of them counts like anybody else, from when he comes to the stop: at a red light a bus of
forty loses what forty cars would. What they take over waiting and riding if the bus had the
roads for itself is not lost, so the stops themselves cost nobody anything, and a late bus costs those
who wait for it. **How often a line runs, and how many ride, is made up**: hardly a map says the first and
none the second. A line of the town comes every quarter of an hour, one from further away every
half hour, one for a school twice before it begins; where a map gives an interval, that counts.
Coaches, night buses and those one has to call are left out. A bus never leaves its line: a closed
street is open to it, and lanes that would leave it no way are refused.

How wide a road is stands in few maps. Where it does not, the game takes the lanes there are, each as
wide as usual for its road, and the cars parked beside them, and the panel says so. In lanes narrower
than three metres nobody drives over 40 km/h.

How tight a bend is follows from the drawn line, which is smoothed first: where a curve is drawn with
two or three points, its speed is a guess. Turning over a junction is a tight bend like any other.
Hills are not in the file, so a lorry climbs as fast as it rolls.

It cannot show: accidents, people on foot and the green they need, parking, trams, a full bus, one car
overtaking another through the oncoming lane, impatience, or people who give up a trip because of
the queue or leave the car because the bus got faster. A map file says neither how signals are timed nor where people go, nor how many: the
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

## What buses do

The three places of the game as they are found, three days each, with buses as often as the game makes up
(`cargo run --release -p greenwave-sim --example buses`). Seconds lost by each, morning / midday / evening:

| | People in buses | By car, no buses | By car, with buses | By bus | Everybody, no buses | Everybody, with buses |
| --- | --- | --- | --- | --- | --- | --- |
| Hammer Straße | 37 / 26 / 34 % | 96 / 47 / 130 | 103 / 49 / 138 | 63 / 39 / 56 | 84 / 46 / 109 | 79 / 45 / 95 |
| Kolde-Ring | 64 / 42 / 53 % | 103 / 37 / 62 | 103 / 39 / 66 | 29 / 26 / 27 | 91 / 37 / 57 | 51 / 33 / 43 |
| Eberstadt | 19 / 10 / 13 % | 141 / 64 / 343 | 165 / 67 / 336 | 179 / 66 / 420 | 147 / 68 / 303 | 171 / 69 / 319 |

- **Buses are few and carry many**: 8 to 67 of them in the forty minutes that count, with 10 to 64 % of the
  people. Half as many buses would still carry 11 to 50 % in the morning.
- **A bus that stops in the road holds up few.** Drivers lose 0.1 to 3.1 hours behind buses out of 8 to 165.
  With buses that never stop they lose at most 4 seconds less. So there are no bays to build.
- **Riders lose their time where drivers do**, at red lights and in queues. What helps them has to
  bring the bus past those.

**What serves them** (`--example tools -- 3 6 4 --only bus`): each tool alone at one place, seconds lost by each more or
less than before. The places were picked on two days, the figures are from four others.

| | Where | All | By car | By bus |
| --- | --- | --- | --- | --- |
| Buses first, €5,000 | Hammer Straße at Goebenstraße, morning | −8 | −9 | −10 |
| | Kardinal-von-Galen-Ring at Kolde-Ring, midday | −1 | +1 | −4 |
| | Weseler Straße at Sperlichstraße, midday | +3 | +12 | −7 |
| | Weseler Straße at Sperlichstraße, morning | **+26** | **+94** | −1 |
| Bus lane for a car lane | Weseler Straße before Brunnenstraße, morning, €2,141 | −5 | −6 | −6 |
| | the same, evening | −2 | −4 | −2 |
| | Kolde-Ring, any of 37 stretches, midday | 0 to +4 | 0 to +3 | 0 to +6 |
| | Weseler Straße before Geiststraße, evening, €1,806 | **+43** | **+28** | **+86** |

- **Buses first** helps riders at most signals they come to. Where the cross street is full it takes from many
  cars what it gives to a few buses. An actuated signal gives most of that by itself.
- **A bus lane** helps at few places. The queue of a real road mostly stands where its signal needs every lane, and
  there the lane makes the queue longer, for the buses behind it too. It pays where a road is wide before a
  narrow piece.
- At Eberstadt in the rush hour the queues block each other. There any change moves riders' loss by
  dozens of seconds either way, so nothing about single tools can be read from it.

## What plans are worth

Scripted engineers play the same hours (`cargo run --release -p greenwave-sim --example engineers`).
Time lost that each saves, on days it did not plan for, morning / midday / evening. The rules for buses were
made at the first three places; the other five were looked at only once they were done.

| | Actuated, for €24,000 | Times worked out | Buses first, for €30,000 at most | Actuated, then tries 60 times | Pressure everywhere |
| --- | --- | --- | --- | --- | --- |
| Hammer Straße | 25 / 27 / 36 % | 9 / 21 / 26 % | −1 / 7 / 14 % | 8 / 16 / 32 % | 26 / 54 / 55 % |
| Kolde-Ring | 42 / 42 / 26 % | 16 / 10 / 0 % | −35 / 6 / −7 % | 33 / 31 / 13 % | 48 / 50 / 20 % |
| Eberstadt | 24 / 18 / 6 % | 18 / 4 / −5 % | 17 / 4 / 4 % | 26 / 7 / 5 % | 53 / 34 / −18 % |
| Wiesbaden | 27 / 31 / 31 % | 12 / 22 / 0 % | 20 / 5 / 25 % | 29 / 29 / 35 % | 51 / 56 / 32 % |
| Aachen | 36 / 41 / 24 % | 7 / 8 / −26 % | 20 / 33 / 35 % | 46 / 38 / 53 % | 61 / 72 / 67 % |
| Lübeck | 14 / 9 / 1 % | 20 / 28 / 27 % | 13 / 11 / 17 % | −7 / 26 / 38 % | 40 / 57 / 30 % |
| Trier | 24 / 25 / 14 % | 29 / 3 / 19 % | 17 / 3 / −17 % | 49 / 19 / 33 % | 1 / 51 / 28 % |
| Regensburg | 41 / 25 / 21 % | 45 / 31 / 16 % | 20 / 16 / 20 % | 45 / 35 / 21 % | 65 / 54 / 25 % |

**The goal** asks for about a quarter less time lost. Of 96 days at the eight places, no measure the goal is set
by met it for a third of the money or less, and in each hour some plan within the budget met it, on 89 of the
96 days in all. Cheap plans that are not among those measures sometimes do: two phases everywhere, for €8,000, met it on
7 of 8 rush-hour days in Aachen.

- **Buses first** at fixed signals lets riders lose less in every hour at the five new places but one, and saves time
  for everybody in the same 14 of 15 hours. In 9 of them those who drive lose more.
- **Bus lanes** laid by rule, wherever riders stand longest, make 13 of these 15 hours worse, by up to 96 %.
- **For buses or for cars?** At midday the two plans pull apart at all five new places. In Lübeck, seconds lost by car and by
  bus: as found 85 and 74, the best plan for cars 76 and 49, the best for buses 92 and 40. In the rush hour they do so
  in only 3 of 10 hours: where buses are most of what stands in the queue, what helps them helps all.
- **In the middle of a town** 48 to 77 % of the people are in buses, by the made-up timetable. In Aachen 220 buses
  come in forty minutes and double what everybody loses there. That is more than these streets are likely to
  have: the traffic of cars fills the signals as if there were no buses, and the buses come on top.
- **Actuated** signals are still a sure use of the money. Alone they meet the goal on 59 of the 96 days.
  No tool for the roads replaces good signals; it adds to them.
- **Pressure** everywhere costs two to six times the budget. It is worth its price at single signals with
  a short road behind them, and harms where many junctions are full at once.

From before there were buses, at places of their own:

- **Lanes for turning left** wherever they fit save 15 % in Oldenburg in the evening and lose 25 % in
  Osnabrück: a lane for few takes room from many.
- **A green wave** saves 9 % in Ulm in the evening for €6,000. In Oldenburg it finds nothing to match
  until those who turn left have their lane; then both together save 22 % and not 15. In the three
  districts of the game it is good for those who drive along it and for nobody else.
- **Cycle lanes** make cars and bicycles faster where a lane is to spare. Along the main road of Eberstadt in
  the evening they save 25 %, and the bicycles pay: they lose 285 s instead of 161, so the goal is not met.
- **Closing the small streets** to those who cut through makes nearly every hour worse, by up to 185 %.
- **For whom?** Oldenburg in the morning, seconds lost by cars and by bicycles: as found 122 and 109. The
  best plan for cars leaves 101 and 104, the best for bicycles 128 and 64, one for both alike 115 and 65.
- A cycle of 120 seconds, left turns always apart, or 30 km/h on every road make nearly every hour
  worse. A cycle of 50 seconds helps at some places and harms at others.

## Building it

```sh
scripts/pack-kits.sh                               # the models, once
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

Models and surfaces are the road vehicles and the street kit, made in Blender by the recipes in [`kits/`](kits/README.md). The cars, the van and the lorry are adapted from the Free Low Poly Vehicles Pack by Rgsdev,
the bicycle from Quaternius' LowPoly Public Transport, both CC0.

The game is built on [render-engine](https://github.com/moritzbrantner/render-engine),
[geo-analysis](https://github.com/moritzbrantner/geo-analysis),
[game-audio](https://github.com/moritzbrantner/game-audio),
[input-bindings](https://github.com/moritzbrantner/input-bindings) and
[settings](https://github.com/moritzbrantner/settings).
