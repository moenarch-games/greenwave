# Green Wave

A traffic game for desktop and browser: you are the traffic engineer of a real place, read from an
OpenStreetMap file. Its roads are what they are. You change how they are used, and the same people
on the same errands show what that was worth.

**Play it in the browser: <https://moenarch-games.github.io/greenwave/>**

![Two junctions at Eberstadt in the morning](docs/eberstadt.jpg)

## Learn it first

Fourteen short lessons on the title page, each a small place made for one idea. A lesson says what is
wrong, you change something, the same people drive again, and it is passed when they lose so much
less.

| Lesson | What it is about | Where a district has a place for it | Everybody loses |
| --- | --- | --- | --- |
| What a stop costs | long greens on a busy road | Hammer Straße in the evening: Weseler Straße at Geiststraße, 10 s more green for Weseler Straße | −5.3 ± 0.8 |
| What a bend costs | a road that turns needs more green | Kolde-Ring in the morning only: 10 s more for Sperlichstraße into Weseler Straße | −5.2 ± 0.5 |
| Who goes first | a priority road instead of right before left | Kolde-Ring in the evening: Sperlichstraße at Von-Stauffenberg-Straße | −2.3 ± 0.2 |
| Count, then set | times worked out from who comes | Eberstadt in the morning: Pfungstädter Straße at B 426 | −35.1 ± 3.1 |
| | | Hammer Straße in the evening: every signal | −17.4 ± 0.9 |
| The green wave | neighbours timed to each other | Hammer Straße at midday: Hafenstraße from Friedrich-Ebert-Straße to Von-Steuben-Straße | −0.8 ± 0.1 |
| Signals that see | actuated signals where few come | every district at midday, most in Kolde-Ring: Weseler Straße at Sperlichstraße | −6.0 ± 0.2 |
| Room behind the line | pressure where a short road fills up | Kolde-Ring in the morning: Weseler Straße at Sperlichstraße | −15.8 ± 0.7 |
| Room to wait | a short lane for those who turn left | nowhere | |
| Who pays for a cycle lane | a car lane that is spare, and one that is not | Eberstadt at midday: the whole of B 426 | −5.3 ± 0.5 |
| | | and one that is not to spare, in the evening: the long stretch of Karlsruher Straße | +73.6 ± 3.6 |
| Where does it go? | a closed street moves its cars to the signals | Eberstadt in the morning: Pfungstädter Straße before B 426, closed to lorries | −12.8 ± 3.0 |
| | | and where it goes wrong, in the evening: Ostendstraße between Gutenbergstraße and Eberstädter Straße, closed to cars | riders +138 ± 12 |
| Forty at a red light | signals that know a bus is coming | Hammer Straße in the evening: Weseler Straße at Geiststraße | −6.9 ± 0.8 |
| Past the queue | a bus lane where the queue stands, and times for who is left | Eberstadt in the morning: Pfungstädter Straße from Görresstraße to Karlsruher Straße | for riders only, −32 ± 6 |
| Who stops for whom | one zebra crossing, where many cross and wait | for those on foot only, Hammer Straße in the evening: Geiststraße before Goebenstraße | on foot −0.7 ± 0.1 |
| Half a road at a time | an island where many walk and many drive | for those on foot only, Eberstadt at midday: Pfungstädter Straße before Marienburgstraße | on foot −0.3 ± 0.1 |

The last column is seconds a head, on 40 days on which the place was not picked (291 to 330), with the standard error. On day 1, the day
everybody plays, each of those that help does so as well. A priority road is worth its price at one of the 302 crossings where it fits, a lane
for turning left at none of 23 places. The lessons say so.

## How to play

Choose a district and an hour. White rings on the map are junctions with signals; people who stand
colour the road behind them yellow, orange and red.

1. **Wait for the first column** of the table at the left: the whole hour as you found it, played
   behind the map. What people *lose* is the time they take over the same way on empty roads.
2. **Click a ring.** The panel at the right shows the signals' phases: who has green together, for
   how long, and how long people stood for it in the hour. Give more green where more stand. The
   map goes on with your change at once, and the hour is played again behind it; *before* and *now*
   then tell what it was worth, for cars, lorries, bicycles, those who go by bus and those on foot apart.
3. **Choose the phases**: roads that face each other together, left turns apart, or one road after
   the other. Between two phases nobody goes for five seconds, so fewer phases let more through,
   until those who turn left find no gap. People on foot walk with the phase that lets nobody drive
   straight over their way, and no green is shorter than the slowest of them needs: the panel says how
   long that is. Signals can be switched off only at small junctions: where a road has more than one lane
   in a direction they stay, for old people and children, whom the figures alone would not protect.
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
10. **Help people over it.** Under *On foot* a road's panel lists where people cross it, how many, how long they
   wait for a gap, and how many go round because they do not dare. A zebra crossing stops those who drive; an
   island lets people cross one half of the road and wait in the middle. It needs two metres that the lanes can spare.
   Neither is worth much where few cross.
11. **Meet the goal**: so much less lost than as found, for no more than €30,000, with as many arriving,
   and paid for by nobody: not by those who drive, not by those who cycle, not by those who go by bus,
   not by those on foot. What you take back costs nothing. How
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
the junction before. How long a gap somebody needs depends on where he comes from and goes to: to turn right out of a side road
takes a shorter one than to go straight over or to the left, and whoever is second at the line has to come up to it and look first. Slow traffic is polite: everybody lets one in where a lane ends, and whoever
has waited for long at a side road. Bicycles are slower, need less room, may use lanes and paths
cars may not, and share the lane with cars where they have none of their own; a car passes them
where the lane beside is free.

**What a junction carries** is held against the American Highway Capacity Manual, the book engineers use
(`cargo run --release -p greenwave-sim --example carries`). Cars an hour out of an endless queue, one lane in each direction,
the game's figure and the book's:

| | 200 cars an hour on the main road | 600 | 1,000 |
| --- | --- | --- | --- |
| Right out of a side road | 982, book 961 | 774, 744 | 603, 575 |
| Straight over from a side road | 718, 699 | 439, 417 | 249, 245 |
| Left out of a side road | 774, 763 | 429, 416 | 222, 224 |
| Left from the main road, as many towards it | 1,136, 1,384 | 808, 987 | 503, 700 |

In an hour of green 1,877 cars go straight on from one lane, by the book 1,900. Those who turn stay below the book: a car
here takes the tight bend of a junction at 18 km/h. For right before left the book has no figure, so there the game is a guess.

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

**People on foot** walk on both sides of every road that allows it, from house to house, seldom more
than a kilometre, and into the district and out of it, by the way they take to be fastest. They cross at junctions, where the map has a
crossing, and in the middle of a long road. At signals they wait for their green, and whoever turns
over their way lets them go. At a zebra crossing whoever drives stops. Elsewhere they wait for a gap over the
whole road, or over half of it where there is an island. One in five walks slowly: they go round rather
than cross a wide or a fast road without help. What anybody waits, and what he goes round because of
the roads, is lost like a driver's time, and each counts as one. **How many walk, and where to, is made
up**: at the three places of the game they are a sixth to a quarter of all people. Nobody leaves the car
because the way on foot got better.

How wide a road is stands in few maps. Where it does not, the game takes the lanes there are, each as
wide as usual for its road, and the cars parked beside them, and the panel says so. In lanes narrower
than three metres nobody drives over 40 km/h.

How tight a bend is follows from the drawn line, which is smoothed first: where a curve is drawn with
two or three points, its speed is a guess. Turning over a junction is a tight bend like any other.
Hills are not in the file, so a lorry climbs as fast as it rolls.

It cannot show: accidents, the fear of a wide road, parking, trams, a full bus, one car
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

## What people on foot do

The same places, four days each, signals as found and with one thing done to all of them, whatever it costs
(`--example feet -- 1 4 4`). Seconds lost by everybody, by those who drive and by those on foot:

| | As found | Every signal actuated | Pressure everywhere | Every signal off, which is not allowed |
| --- | --- | --- | --- | --- |
| Hammer Straße, morning | 64, 108, 28 | 39, 59, 30 | 44, 75, 28 | 39, 76, 28 |
| midday | 37, 48, 19 | 20, 24, 16 | 20, 24, 17 | 13, 15, 14 |
| evening | 67, 108, 24 | 38, 54, 24 | 36, 52, 25 | 23, 34, 21 |
| Kolde-Ring, morning | 50, 130, 19 | 29, 59, 18 | 26, 49, 17 | 16, 25, 19 |
| midday | 29, 40, 15 | 16, 21, 12 | 16, 22, 12 | 9, 9, 11 |
| evening | 39, 75, 18 | 27, 48, 17 | 31, 63, 16 | 14, 23, 18 |
| Eberstadt, morning | 170, 167, 30 | 72, 81, 36 | 74, 87, 32 | 64, 81, 25 |
| midday | 61, 66, 22 | 40, 43, 18 | 40, 44, 19 | 33, 36, 20 |
| evening | 261, 345, 31 | 212, 274, 42 | 316, 454, 34 | 278, 357, 37 |

- **They are many and lose little**: 16 to 26 % of the people, 3 to 13 % of the time lost. A car waits in a queue,
  somebody on foot only for the next green. They cost those who drive up to 17 seconds each, who give way to them
  and wait for their green.
- **What helps drivers in the rush hour often takes from them.** An actuated signal holds the green while cars come, and
  they stand meanwhile.
- **Short cycles are no longer free.** With 50 seconds for all, those on foot lose a little less, and at Kolde-Ring in the morning
  those who drive 192 seconds and not 130, for the greens cannot be shorter than people need to get across.
- **Switching signals off would be the best plan** in seven of nine hours, for time alone. That is mostly true to life: by the Manual,
  too, most of these junctions see too few vehicles to need signals for the time they save. In the busiest hours it is not so. In Eberstadt
  in the evening everybody would lose more without signals than with them, and on Hammer Straße in the morning as much as with actuated
  ones, and those who drive a good deal more. Signals stand for safety as well, which the game does not count, so it keeps them wherever a
  road has more than one lane in a direction.

**What helps them.** Zebra crossings and islands were tried one at a time at every place of the three districts where they fit.
On the average of all places neither changes what everybody loses by more than a second. The best place of each hour was then
told on other days, 40 at a time, and once more since drivers take the gaps the Manual gives: none saves time for everybody together. What
holds is what those on foot gain, and what a zebra crossing takes from drivers at a wrong place. Seconds lost more or less than before, on the
last 40 days (291 to 330), with the standard error of each figure:

| | Where | All | By car | On foot |
| --- | --- | --- | --- | --- |
| A zebra crossing, €6,000 | Geiststraße before Goebenstraße, in the middle, Hammer Straße, evening (link 132) | +1.0 ± 0.4 | +1.5 ± 0.8 | **−0.7 ± 0.1** |
| | Pfungstädter Straße before Industriestraße, Eberstadt, morning (link 95) | −3.7 ± 2.5 | +0.9 ± 3.4 | **−4.1 ± 0.3** |
| | Sperlichstraße before Dunantstraße, Kolde-Ring, evening (link 53) | +1.2 ± 0.2 | +4.6 ± 0.6 | −1.0 ± 0.1 |
| | Scharnhorststraße before Offenbergstraße, Kolde-Ring, morning (link 296) | +0.2 ± 0.1 | +0.7 ± 0.4 | −0.1 ± 0.1 |
| | Geiststraße where Antoniusstraße comes in, Hammer Straße, evening (link 331) | **+6.5 ± 1.0** | **+12.3 ± 1.5** | −0.9 ± 0.1 |
| | the same stretch, 25 m further on, in its middle | +1.0 ± 0.6 | +2.4 ± 0.9 | −0.6 ± 0.1 |
| An island, €9,000 | Pfungstädter Straße, Eberstadt, midday, at four places | −0.2 to 0.0 ± 0.1 | −0.2 to +0.1 ± 0.1 | −0.2 to −0.4 ± 0.1 |
| | Kolde-Ring before Von-Lüninck-Straße, morning (link 191) | +0.2 to +0.6 ± 0.2 | +0.7 to +2.2 ± 0.9 | −0.1 to +0.4 ± 0.1 |

- **A zebra crossing** gives those on foot something wherever many cross. On a busy road it takes many times more from those who
  drive. On the same stretch of Geiststraße it costs a second in the middle and is the worst mistake of all 25 m before,
  so try it before you build it.
- **An island** costs drivers nothing, and gives little. It fits at one crossing in eight.
- **Where people stand longest is at signals**: 50 of the 72 crossings with the longest waits. No zebra crossing may be there; the times
  of the signals are what counts.

## What buses do

The three places of the game as they are found, three days each, with buses as often as the game makes up
(`cargo run --release -p greenwave-sim --example buses`). Seconds lost by each, morning / midday / evening, everybody with those on foot; the first column is of
those who do not walk. The buses fill part of the greens, and cars come only as many as the rest bears:

| | People in buses | By car, no buses | By car, with buses | By bus | Everybody, no buses | Everybody, with buses |
| --- | --- | --- | --- | --- | --- | --- |
| Hammer Straße | 38 / 28 / 35 % | 97 / 46 / 102 | 109 / 48 / 108 | 52 / 34 / 58 | 63 / 37 / 69 | 64 / 37 / 68 |
| Kolde-Ring | 65 / 43 / 53 % | 133 / 40 / 73 | 134 / 40 / 77 | 28 / 25 / 26 | 78 / 30 / 49 | 51 / 29 / 40 |
| Eberstadt | 19 / 10 / 14 % | 140 / 62 / 301 | 185 / 68 / 345 | 223 / 78 / 418 | 144 / 57 / 227 | 185 / 62 / 262 |

- **Buses are few and carry many**: 8 to 67 of them in the forty minutes that count, with 10 to 65 % of the
  people. Half as many buses would still carry 11 to 50 % in the morning.
- **A bus that stops in the road holds up few.** Drivers lose 0.1 to 2.9 hours behind buses out of 8 to 164.
  With buses that never stop, those who drive lose up to 5 seconds less on Hammer Straße and up to 13 at Kolde-Ring; in Eberstadt one day
  differs from the next by more. A bay would give them less than that, so there are none to build.
- **Riders lose their time where drivers do**, at red lights and in queues. What helps them has to
  bring the bus past those.

**What serves them**: each tool alone at one place, seconds lost by each more or less than before, on 40 days (291 to 330) on
which none of the places was picked, with the standard error of each figure:

| | Where | All | By car | By bus |
| --- | --- | --- | --- | --- |
| Buses first, €5,000 | Weseler Straße at Geiststraße, Hammer Straße, evening | **−6.9 ± 0.8** | −15.0 ± 1.4 | −5.1 ± 1.9 |
| | Kardinal-von-Galen-Ring at Kolde-Ring, midday | −0.9 ± 0.1 | +0.3 ± 0.2 | −3.4 ± 0.2 |
| | Hammer Straße at Goebenstraße, morning | −0.5 ± 0.6 | +2.6 ± 1.4 | −5.4 ± 1.1 |
| | Weseler Straße at Sperlichstraße, Kolde-Ring, midday | +1.4 ± 0.4 | +9.7 ± 1.0 | −6.7 ± 0.3 |
| | the same, morning | **+17.7 ± 1.2** | **+80.9 ± 4.3** | −1.3 ± 0.6 |
| Bus lane for a car lane | Pfungstädter Straße from Görresstraße to Karlsruher Straße, Eberstadt, morning, €3,614 (link 116) | −3.0 ± 2.7 | +4.0 ± 3.6 | **−31.5 ± 6.0** |
| | Pfungstädter Straße before Industriestraße, Eberstadt, evening, €1,286 (link 172) | −9.1 ± 2.5 | +5.6 ± 3.5 | **+34.7 ± 12.0** |
| | Weseler Straße before Brunnenstraße, Hammer Straße, evening, €2,141 | −1.5 ± 0.7 | −0.9 ± 1.2 | −3.9 ± 1.9 |
| | Weseler Straße before Geiststraße, evening, €1,806 | **+27.0 ± 1.5** | **+20.3 ± 1.5** | **+71.4 ± 4.1** |

- **Buses first** helps riders at most signals they come to. Where the cross street is full it takes from many
  cars what it gives to a few buses. An actuated signal gives most of that by itself.
- **A bus lane** helps riders at one place of the three districts: on Pfungstädter Straße in Eberstadt in the morning, on the 235 m that have a
  third lane. Before Industriestraße in the evening only bicycles gain by it, by 103 s, and riders lose. Elsewhere the queue stands where
  its signal needs every lane, and there the lane makes it longer, for the buses behind it too.
- At Eberstadt in the rush hour the queues block each other. One day then differs from the next by
  dozens of seconds for riders, so a single day says nothing about a tool there; forty days do.

## What plans are worth

Scripted engineers play the same hours (`cargo run --release -p greenwave-sim --example engineers`).
Time lost that each saves, on days it did not plan for, morning / midday / evening. The rules for buses were
made at the first three places; the other five were looked at only once they were done, and again
when buses began to count for how many cars there are, when people on foot came, and when drivers got the gaps of the Manual, by which nothing was tuned. The last five are town
centres looked at once, when the tools for people on foot were done.

| | Actuated, for €24,000 | Times worked out | Buses first, for €30,000 at most | Actuated, then tries 60 times | Pressure everywhere |
| --- | --- | --- | --- | --- | --- |
| Hammer Straße | 22 / 20 / 27 % | 16 / 12 / 20 % | −3 / 9 / 7 % | 13 / 11 / 23 % | 32 / 48 / 46 % |
| Kolde-Ring | 41 / 37 / 27 % | 19 / 7 / 1 % | −36 / 5 / −15 % | 40 / 28 / 26 % | 46 / 43 / 21 % |
| Eberstadt | 31 / 19 / 7 % | 15 / 0 / 3 % | 14 / 4 / 0 % | 35 / 12 / 4 % | 55 / 35 / −18 % |
| Wiesbaden | 30 / 25 / 32 % | 13 / 18 / 17 % | 8 / 5 / 28 % | 29 / 24 / 40 % | 24 / 52 / 18 % |
| Aachen | 18 / 20 / 19 % | −45 / −13 / −200 % | 13 / 20 / 9 % | 13 / 19 / 19 % | 43 / 57 / 43 % |
| Lübeck | 17 / 16 / 33 % | 21 / 25 / 22 % | 12 / 13 / 19 % | 22 / 26 / 21 % | 48 / 56 / 50 % |
| Trier | 4 / 21 / −2 % | 10 / 9 / −15 % | 6 / 9 / −5 % | 30 / 22 / 17 % | −13 / 47 / 36 % |
| Regensburg | 46 / 25 / 20 % | 42 / 27 / 10 % | 16 / 15 / 16 % | 27 / 33 / 14 % | 68 / 50 / 25 % |
| Mainz | 4 / 15 / 12 % | −7 / 7 / 9 % | 7 / −1 / 0 % | 19 / 12 / 3 % | 14 / 43 / 25 % |
| Bonn | 17 / 15 / 1 % | 13 / 12 / −3 % | 7 / 4 / 2 % | 11 / 10 / −14 % | 33 / 39 / −3 % |
| Kassel | −1 / 8 / 1 % | −9 / 3 / 3 % | −1 / −1 / 1 % | −5 / 0 / 4 % | 8 / 21 / 5 % |
| Heidelberg | 17 / 15 / 12 % | 26 / 27 / 14 % | 10 / 7 / 1 % | 16 / 14 / 3 % | 49 / 54 / 20 % |
| Potsdam | 42 / 25 / 27 % | 16 / 17 / 6 % | 1 / 4 / −2 % | 44 / 20 / 2 % | 58 / 53 / 34 % |

**The goal** asks for a fifth less time lost on the average, and that no group pays: neither those who drive, nor
cyclists, nor riders, nor those on foot may lose over 5 % more. Of 96 days at the first eight places, no measure the goal
is set by met it for a third of the money or less. In each of the 24 hours some plan within the budget met it, the best of each on
86 of the 96 days; at Eberstadt in the evening on one of four only.

- **Actuated** signals alone are no sure use of the money: they meet the goal on 48 of the 96 days. Before there were people on foot it was
  77, and the new gaps changed hardly anything, 49 before them. They save time for everybody together, but in 10 of the 16 rush hours those on foot lose over 5 % more, up
  to 43 %, for the green stays with the cars as long as they come. At midday they hardly do. Then some of the money has to go elsewhere:
  to times worked out, to shorter greens, to buses.
- **In the five town centres** the goal is harder: no cheap measure met it on any of 60 days, and in Kassel nothing did in the morning and at midday. The best
  plan of each hour met it on 38 of the 60 days, actuated signals alone on 24. There are 14 to 37 signals, and the money is for four. A cheap plan that looks closely
  can do: in Potsdam in the evening whoever looked at the queues 40 times, for €3,000 on 3 of 4 days. 29 to 46 % of the
  people there are on foot, with 8 to 32 % of the time lost.
- **For those on foot or for cars?** In 14 of these 15 hours, and in six of nine at the places of the game, the plan made for one is worse for
  the other: Bonn in the evening, seconds lost by car and on foot: as found 272 and 62, the best plan for cars 260 and 62, the best for those on foot
  406 and 54. What they gain is little beside what drivers pay; the plan for them met the goal on none of the 60 days.
- **Crossings wherever people wait**, for all the money, save those on foot up to 3 s and in Bonn in the evening 12, met the goal nowhere, and in Bonn cost everybody
  6 to 43 % more.
- **Buses first** at fixed signals lets riders lose less in 14 of the 15 hours at the five places from Wiesbaden to Regensburg, and saves time
  for everybody in 14 of them. In 9 of them those who drive lose more.
- **Bus lanes** laid by rule, wherever riders stand longest, make 13 of these 15 hours worse, in Trier in the evening twice as bad.
- **For buses or for cars?** The two plans pull apart in 11 of these 15 hours. In Lübeck at midday, seconds lost by
  car and by bus: as found 72 and 61, the best plan for cars 66 and 45, the best for buses 73 and 36.
- **In the middle of a town** 47 to 79 % of those who do not walk are in buses, by the made-up timetable. In Aachen 220 buses
  come in forty minutes. What everybody loses, those on foot with them, is 112 s with the buses in the morning and 63 without.
- **Pressure** everywhere costs two to six times the budget. It is worth its price at single signals with
  a short road behind them, and harms where many junctions are full at once.

Single measures by rule, at places of their own, each on 15 days it was not planned for. The ± is by how much one day differs from
another:

- **Lanes for turning left** wherever they fit save 6 % ± 4 in Oldenburg in the evening. In Osnabrück they lose 23 % ± 9 in the
  evening and in Ulm 9 % ± 8: a lane for few takes room from many.
- **A green wave** saves 7 % ± 6 in Oldenburg in the evening for €6,000, on 14 of 15 days, and with the lanes for turning left 15 % ± 4.
  In Ulm in the evening it is worth nothing: 1 % ± 8, better on 8 of 15 days. Along Hammer Straße from Goebenstraße to Geiststraße
  it is good for those who drive along it and for nobody else: on 20 days they lost 49 s at midday and not 69, those who came
  against it 69 and not 54, and everybody together as much as before.
- **Cycle lanes** make cars and bicycles faster where a lane is to spare. Along the main road of Eberstadt in the evening they save
  21 % ± 8, on each of 15 days, and the bicycles pay: they lose 312 s instead of 243. The goal was met on one day of 16. One stretch alone, on 40 days, with
  the standard error: taken from the cars on Pfungstädter Straße before Industriestraße in the evening (€1,772), the lane saves everybody
  13.0 ± 2.3 s, though not on day 1; on the long stretch of Karlsruher Straße (link 169) it costs 73.6 ± 3.6 s.
- **Closing the small streets** to those who cut through makes nearly every hour worse: by 17 to 22 % ± 8 in Ulm, 18 % ± 8 in
  Oldenburg in the morning and more than twice as bad in the evening, 9 and 51 % in Osnabrück, 2 to 8 % ± 15 in Eberstadt.
- **For whom?** Oldenburg in the morning, seconds lost by cars and by bicycles, before there were buses: as found 122 and 109. The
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
