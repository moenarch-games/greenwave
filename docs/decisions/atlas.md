# Decision Atlas

The canonical map of product intent for Green Wave. **Decisions** are approved by the owner.
**Questions** are open: each says what is implemented meanwhile, which is an interim choice and not
a decision, and what is recommended. Answered entries are never rewritten; a later Decision links to
and supersedes them. New entries take an issue-derived ID (`D2.i12`, `Q3.i12`) so parallel pull
requests never collide.

What works today is described in the [README](../../README.md).

## Decisions

- **D1** (owner, 2026-12-28): "I want you to create a game for simulating and managing traffic, like
  cars and bicycles and so on. One should be able to import OSM files in order to simulate real
  cities and highways and so on."
- **D2** (owner, 2026-12-28): It is a new game in moenarch-games, built like Railhead and the others.
  It reads OpenStreetMap through the parser city-game uses too (geo-analysis) and shares no rules
  with city-game. Asked where it should live.
- **D3** (owner, 2026-12-28): The player is a traffic engineer. The words chosen: "The city's roads
  are given by the import. The player changes how they are used: signals and their timing, right of
  way, lanes, speed limits, bicycle and bus lanes, one-way streets, closures. Judged by how long
  people take and how many arrive, within a budget." Offered beside it and not chosen: an engineer
  who also builds roads, and a sandbox without a goal.
- **D4** (owner, 2026-12-28): The game is called Green Wave; its repository and page are `greenwave`.
- **D5** (owner, 2026-12-28, for all the new games): "Focus on coherent and nice game mechanics, not
  so much on graphics here".

## Questions

- **Q1.i1** Which hour is played, and for how long? Interim: 40 minutes of trips in the morning, at
  midday or in the evening, judged ten minutes later; the clock shows 7:15, 12:00 or 16:30.
  Recommended: keep it. It is long enough for a queue to grow and to go, and short enough to play
  again many times. The alternative, a whole day with a signal programme for each part of it, would
  come after the lanes.
- **Q2.i1** What is a good district? Interim: people lose as little time as possible against the
  same way on an empty road, everybody counting the same whether they drive, ride or wait outside
  the district. Recommended: keep it. Counting a lorry or a bus by the people in it is the question
  once there are buses.
- **Q3.i1** What wins? Interim: one goal everywhere, 10 % less time lost than as found, for no more
  than €40,000, with as many arriving and neither drivers nor cyclists losing more than 5 % more
  than before. The figures are placeholders. The README tells which scripted engineers meet it.
- **Q4.i1** May a change pay for one kind of traveller with the time of another? Interim: it may be
  made and played, but does not meet the goal. Recommended: keep it as the condition of the goal,
  not as a forbidden move, since the game is about that choice.
- **Q5.i1** Where do people go? An OpenStreetMap file does not say. Interim: from and to the edges
  of the district by the size of the roads there, and from and to its buildings by their floor
  space. Most of those who only pass through stay on their road, as far as it leads out on the other
  side. Every trip follows from the district, the hour and a seed, and never from what the player
  does. Recommended: keep it; people who give up a trip or change to a bicycle because of a plan are
  a later, larger question.
- **Q6.i1** How are signals timed before the player comes? The file does not say either. Interim: 80
  seconds everywhere, in the phases that bear most, shared out by what an average of the morning and
  the evening would bring if everybody took the shortest way, and begun at moments that have nothing
  to do with each other. So the signals found are right for a day that is neither morning nor
  evening, and for nobody's neighbour. Recommended: keep it, and say so in the game, as the help
  does. The scores are then measured against a guess and not against the real city.
- **Q7.i1** Is the hour the player watches the one that is judged? Interim: no. The map goes on with
  the change at once; behind it the whole hour is played again from its beginning, with the same
  people, and that is what the table compares. Recommended: keep it.
- **Q8.i1** What do changes cost? Interim: €1,500 for other times at signals, €8,000 for other
  phases, €3,000 for other signs at a junction, €10,000 to take signals out of use, €60,000 for new
  ones, and for a limit €400 a stretch and €4 a metre, both directions together. What is taken back
  costs nothing. The figures are guesses in the right order of size.
- **Q9.i1** Are the three districts the right ones? Interim: Hammer Straße and Kolde-Ring in
  Münster, Eberstadt with the A 5. They were taken for their signals, their bicycles and a motorway
  with slip roads at a size a page can hold. Recommended: ask for a place the owner knows.
- **Q10.i1** Which tool comes next? D3 names lanes, bicycle and bus lanes, one-way streets and
  closures; none of them is in this milestone, and there are no buses. Recommended: bicycle lanes
  and lanes for turning first, since they decide between the two kinds of traffic there are.
- **Q11.i1** Does the game drive on the left too? Interim: no; a file from a country that does is
  driven on the right, and the import does not notice. Recommended: refuse such a file with a
  sentence until it can.
- **Q13.i1** How much traffic is there? The file does not say. Interim: as much as the size of the
  roads suggests, made more or less so that the busiest signals of the district get six tenths of
  what they can let through on the average day; the middle of a morning or evening is half as much
  again. Every imported place is then full at one or two junctions and neither stands still nor runs
  empty. Recommended: keep it, and later let the player choose a busier or quieter day.
- **Q14.i1** How patient are people? Interim: everybody lets one other into his lane, and slow
  traffic lets in whoever has waited fifteen seconds, whatever the signs say. Without it a side road
  or a lane that ends waits for as long as the main road is full. Recommended: keep it.
- **Q12.i1** People on foot: they are not in the game, so signals have no green for them. Interim:
  signals may be switched off only where nobody on foot has to cross more than one lane in a
  direction; without that rule switching everything off was the best plan everywhere. Recommended:
  give signals a shortest green for crossing before there are people to see.
