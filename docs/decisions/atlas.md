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
- **D6.i2** (owner, 2026-12-28): "For Green Wave, we should make some kind of tutorial where you can
  learn different kinds of traffic algorithms." The game has a tutorial in which one learns different
  kinds of traffic algorithms. Which these are and how it is built is left open by "some kind of".
- **D7.i2** (owner, 2026-12-28, in the same message): "It should also have some way of dealing with
  curves and speed of cars, taking into account acceleration and so on". How fast vehicles are takes
  curves and acceleration into account. By which model is left open by "some way" and "and so on".
- **D8.i6** (owner, 2026-12-29, for all games): "Update the graphics of my games who still have
  placeholders." It follows D5: the mechanics came first.
- **D9.i10** (owner, 2026-12-30): Buses may run at invented frequencies. Asked whether buses with
  frequencies invented by the kind of line are acceptable as long as the game says that they are
  invented, the owner answered: "buses with invented frequencies are fine, keep it". That answers
  Q39.i8: where the map gives no frequency for a line, the game invents one and marks it as invented.
  The figures themselves, how many ride, and what waiting at a stop counts were not put to the owner
  and stay open with the milestone that builds the buses.
- **D10.i12** (owner, 2026-12-30): The models live in this repository, with the recipes that build them. The owner had
  said of Household: "I think we shouldn't commit models to asset-tooling anymore, because it will bloat the repo. We
  should let the models be in household or create special kits and push them to moenarch-games, if we are dealing with
  shared assets." Asked whether the existing kits that only one game uses should move into that game, the owner
  answered "Yes". asset-tooling stays the tool.

## Questions

- **Q1.i1** Which hour is played, and for how long? Interim: 40 minutes of trips in the morning, at
  midday or in the evening, judged ten minutes later; the clock shows 7:15, 12:00 or 16:30.
  Recommended: keep it. It is long enough for a queue to grow and to go, and short enough to play
  again many times. The alternative, a whole day with a signal programme for each part of it, would
  come after the lanes.
- **Q2.i1** What is a good district? Interim: people lose as little time as possible against the
  same way on an empty road, everybody counting the same whether they drive, ride or wait outside
  the district. A bus counts as the people in it (Q42.i9), a lorry as one. Recommended: keep it.
- **Q3.i1** What wins? Interim: so much less time lost than as found, for no more than €30,000, with as
  many arriving and neither drivers nor cyclists losing more than 5 % more than before. How much follows
  from the district and the hour, and is found the same way for a file of the player's own. The game
  plays five single measures behind the map: times worked out, actuated signals where most stand for a
  third of the money and for all of it, pressure for all of it, and, since there are buses, buses first for a
  third of the money: without it, that alone met the goal on 10 of 60 days at five new places. It asks for halfway between the best that
  costs no more than a third and the best of all, at least 5 points more than the cheap one, at least
  10 % and at most 60 %. Before, a quarter was asked for everywhere for €40,000: at some hours one signal
  did that, at others nothing could, and for that money actuated signals were as good as any plan. Where no
  single measure saves 5 % the game says that signals alone help little. Recommended: keep the rule and
  set its figures anew once somebody has played by hand.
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
  phases, €8,000 for signals that see who comes to them and €14,000 for those that also see who is
  behind the junction, €3,000 for other signs at a junction, €10,000 to take signals out of use, €60,000 for new
  ones, and for a limit €400 a stretch and €4 a metre, both directions together. What is taken back
  costs nothing. The figures are guesses in the right order of size.
- **Q9.i1** Are the three districts the right ones? Interim: Hammer Straße and Kolde-Ring in
  Münster, Eberstadt with the A 5. They were taken for their signals, their bicycles and a motorway
  with slip roads at a size a page can hold. Recommended: ask for a place the owner knows.
- **Q10.i1** Which tool comes next? D3 names lanes, bicycle and bus lanes, one-way streets and
  closures. Interim: all of them are in or, as lanes for buses, follow the buses at once.
  Recommended: people on foot next (Q12.i1), who are the last to be missing at a signal.
- **Q11.i1** Does the game drive on the left too? Interim: no; a file from a country that does is
  driven on the right, and the import does not notice. Recommended: refuse such a file with a
  sentence until it can.
- **Q13.i1** How much traffic is there? The file does not say. Interim: as much as the size of the
  roads suggests, made more or less so that the busiest signals of the district get just under half
  of what they can let through on the average day (six tenths before vehicles took time to get
  going and slowed for bends, D7.i2); the middle of a morning or evening is half as much
  again. Every imported place is then full at one or two junctions and neither stands still nor runs
  empty. Recommended: keep it, and later let the player choose a busier or quieter day.
- **Q14.i1** How patient are people? Interim: everybody lets one other into his lane, and slow
  traffic lets in whoever has waited fifteen seconds, whatever the signs say. Without it a side road
  or a lane that ends waits for as long as the main road is full. Recommended: keep it.
- **Q12.i1** People on foot: they are not in the game, so signals have no green for them. Interim:
  signals may be switched off only where nobody on foot has to cross more than one lane in a
  direction; without that rule switching everything off was the best plan everywhere. It counts the
  lanes as they are marked now, so a second lane is refused where signals are off. Recommended: give
  signals a shortest green for crossing before there are people to see.
- **Q15.i2** How do vehicles gain and lose speed (D7.i2)? Interim: each kind has a pull from standing
  that fades with speed, a way of braking at ease and one at need, a distance it keeps, and a pull
  to the side it accepts in a bend; the speed of a bend is the square root of that pull times the
  radius. A car takes 9 s to 50 km/h, a lorry 22, a bicycle is at its 18 km/h after 7. Everybody
  begins to brake before the bend and gains speed only once his rear is round, and in a queue each
  begins to move after the one before. One value for all cars, one for all lorries. Recommended:
  keep it; powerful and weak cars side by side would be seen but change no decision.
- **Q16.i2** How is a bend found in a map drawn by hand? Interim: the drawn line is smoothed by a
  metre, each corner is rounded as widely as its sides allow and as someone cutting the lane by three
  metres would, and corners less than ten metres apart count as one bend. So the many small corners
  of a curve drawn with care give its real radius, and a curve drawn with three points gives a
  guess. What cannot be told: a wide junction mouth from a narrow one, a banked bend, how far one
  sees. A turn over a junction gets its bend by the same rule from the lanes it joins. Recommended:
  keep it, and mark nothing in the map as measured.
- **Q17.i2** Where does someone wait who turns left? Interim: where the junction is large enough he
  pulls into it and waits before those who come towards him, one at a time, so that those who go
  straight on get past, and clears it when the others have to stop. At a small junction he holds up
  his lane. Recommended: keep it.
- **Q18.i2** Do hills count? Interim: no. An OpenStreetMap file has no heights, and a lorry on a
  slope is therefore too quick. Recommended: leave it out until the owner asks for heights from
  another source.
- **Q19.i2** Which ways of running signals are there to choose (D6.i2)? Interim: fixed times; times
  worked out by Webster's rule from those who came; traffic actuated signals, which keep green while
  somebody comes and leave out phases nobody waits for; max pressure, which serves the phase with
  most before it and least behind it; and a green wave along a road, one button for all its signals.
  Recommended: keep these five. Each is a different idea, and variants of one would teach nothing new.
- **Q20.i2** What decides who goes first where there are no signals? Interim: right before left, a
  priority road, or a priority road with stop signs, and a roundabout only where the map has one. A
  junction where everybody has to stop is left out: it is no way of running traffic in the country the
  districts are from. Recommended: keep it, and offer it once districts from elsewhere are played.
- **Q21.i2** Is a green wave's price fair to the player? Interim: €1,500 for each of its signals, like
  any other times. The game says that the other direction pays. Recommended: keep it; what it costs is
  the people who drive the other way, and the table shows them.
- **Q22.i2** How fast does one come to a crossing without signals? Interim: whoever may have to let
  others go comes at 25 km/h to look, whether anybody is there or not; whoever has right of way over
  all does not slow down. Under right before left that is nearly everybody, on a priority road only
  the side roads. Without it a priority road was worth nothing anywhere. Recommended: keep it; how far
  one sees into the other road would decide it better, and the file does not tell.
- **Q23.i2** How does the tutorial teach (D6.i2)? Interim: ten lessons, each a small place drawn for
  one idea and a game like any other: it says what is wrong, the player changes something, the same
  people drive again, and the goal, a figure, passes it. Nothing is locked, nothing is asked for in a
  certain order, and what works another way passes too. In order: what a stop costs, what a bend
  costs, who goes first, counting before setting, the green wave, signals that see, room behind the
  line, a short lane for turning, who pays for a cycle lane, where the cars of a closed street go.
  Recommended: keep it; ask whoever plays them first which one was not understood.
- **Q24.i2** Do motorways get a signal at the slip road and a limit that falls before a jam? Interim:
  no. Both help where a jam lets fewer through than the free road does. In this simulation a full
  join lets about as many through as before it filled (`--example join`), so either would only move
  the waiting to another place, and the game would teach something it cannot show. Recommended: wait
  until drivers in a jam leave more room than those who flow; that is a change of its own.
- **Q25.i5** How wide is a road? The lanes, the cars parked and the bicycles share what there is from
  kerb to kerb, and few maps say how much that is. Interim: `width` where the map has it; else the
  lanes there are, each as wide as usual for its road (3.75 m on a motorway, 3.5 m on a main road, 3.25
  m on one below, 3 m in a side street, 3.5 m where that is one-way), with 1.75 m for a cycle lane and 2 m
  for a row of parked cars, more where they stand across. The narrowest piece between two junctions
  counts for all of it. The road's panel shows this cross-section and says whether it is guessed.
  Recommended: keep it. A guessed road has no metre to spare, so the guess never gives the player room
  that may not be there; it refuses some that is.
- **Q26.i5** How little is enough? Interim: no lane for cars under 2.75 m, unless it was narrower before;
  in lanes under 3 m nobody drives over 40 km/h; a cycle lane has 1.75 m, or 1.5 m where the cars would
  have to slow down for it. Recommended: keep it. Taking the width from the cars' speed rather than from
  a lane is the cheap way out, and the panel names it as what was paid.
- **Q27.i5** What does marking cost? Interim: €800 a road and €12 a metre for each direction whose lanes
  change, €1,500 for arrows alone, €4,000 for a short lane before the junction. Other phases for the
  signals there cost what they always do. Guesses, as in Q8.i1. Recommended: keep them until somebody has
  played with them; a cycle lane along one stretch then costs less than new phases, and one along a
  whole road most of the budget.
- **Q28.i5** What is a short lane for turning? Interim: 45 m before the junction, or six tenths of a
  shorter road; it takes the room of cars parked there, and the lanes beside it move together. It holds
  some seven cars. Whoever turns after them waits in the lane beside it, with all behind him.
  Recommended: keep it, and offer other lengths only if somebody misses them.
- **Q29.i5** When is a road marked? Interim: at night. The hour on show begins again with the new lanes and
  runs on quickly to where it was; limits and signals change at once, as before. Recommended: keep it.
- **Q30.i5** May parked cars be taken away for a cycle lane? Interim: no; only a short lane before a
  junction takes their place. Nobody in the game looks for a place to park, so it would be free, and
  many streets are full from kerb to kerb for no other reason. Recommended: offer it with a price in
  money and, once people park, in the time they take to find a place.
- **Q31.i7** What is closed when a road is closed? Interim: the way through, to lorries, to cars as well,
  or to all. Whoever lives there, or has no other way to where he goes, still comes, and lorries that
  deliver do as well. Roads that lead out of the district and motorways cannot be closed, and nothing
  can be closed or made one-way that would leave somebody without a way. Recommended: keep it. A road
  closed to everybody at every hour would be a building site, not a tool.
- **Q32.i7** Do people stay away when a road is closed? Interim: no. All who came before still come, by
  other roads, so a closure moves traffic and never removes it. Real closures lose a part of it: some
  change to a bicycle, some do not go. Recommended: keep it until people choose how they go (Q5.i1), and
  say so in the game, as the button does.
- **Q33.i7** Who gets the lanes that a one-way street frees? Interim: the player says: those who still
  drive there, bicycles both ways, or nobody. Bicycles keep the direction that cars lose only where they
  get a lane for it. Recommended: keep it.
- **Q34.i7** What do these cost? Interim: €1,500 for the signs that make a stretch one-way or two-way, with
  its marking beside that as in Q27.i5; €1,500 a stretch to close it to lorries, €3,000 to close it to
  cars, both directions together. Recommended: keep them until somebody has played with them.
- **Q35.i7** What if a place cannot be helped? In one place it was tried on, a crossing of large roads is
  drawn as a chain of junctions 15 to 46 m apart. A stretch that short holds a few cars, so at rush hour
  the queues block each other, and no way of running signals frees them; with 30 % less traffic they do
  not form. The rule for how much traffic there is (Q6.i1) looks at the busiest signals and not at the room
  between them. Interim: the game says that signals alone help little there. Recommended: let the room
  between signals limit the traffic as well; that changes every district, so it is a step of its own.
- **Q36.i6** How high are houses drawn? Interim: as high as the map says, or its floors, down in the
  streets; from 350 m on they are drawn lower, down to 45 % from 1,500 m, because real houses and
  their shadows hide the streets behind them. Recommended: keep it.
- **Q37.i6** Which vehicles are seen? Interim: six kinds of cars, one lorry with a trailer and three
  riders, chosen by chance, and one bus. They all drive alike; a van is drawn longer than the car it
  is. Recommended: keep it.
- **Q38.i8** What is a closure good for? For the time of all together hardly ever: a street that cars cut
  through is room for them, and in the small places tried for the lesson good times at the signals always
  did more than closing one arm. It helps where the cars cutting through stand in somebody's way, or
  others stand for them, and only with more green where they go instead. The lesson is such a place, with
  far more pupils on bicycles than any street has. Interim: closures are judged by time like everything
  else, so quiet, safety and air count for nothing. Recommended: count those who live beside a road
  through which strangers drive, once the owner wants the game to be about more than time.
- **Q39.i8** When do buses come, and how often? The map has their lines and stops: 11 lines at Eberstadt,
  21 at Kolde-Ring, 38 at Hammer Straße, with 6 to 18 stops inside. None of the 212 variants of these lines
  says how often it runs (30 give the hours in which it does), and how many ride stands nowhere.
  Interim: buses run, as often as the kind of their line suggests, and every rider counts; Q41.i9 to
  Q44.i9 say how. Recommended: keep it until a map or a timetable tells better.
- **Q40.i8** Are actuated signals too good? For €24,000 of the €30,000 they meet the goal on 71 of 96 days
  without a look at the place, and the tools for the roads seldom beat them. No cheap measure does it (Q3.i1).
  Interim: left so; the loops cost what they did. Recommended: once somebody has played by hand, let the
  goal start from what actuated signals reach alone, so that a plan has to do better than they do.
- **Q41.i9** How often does which kind of line run, where the map does not say it (D9.i10)? Interim: every
  15 minutes in the morning and evening and 20 at midday for a line of the town; 30 and 60 for one from
  further away, which is one with a number from 100 on or a letter as S, X, R; 20 in the morning alone
  for a school's. Ways of one line that share roads take turns. Coaches between cities, night buses
  and those that come when called are left out. At the places of the game that gives 10 to 64 % of the people a
  seat in a bus. At five town centres it was tried on once, it is 48 to 77 %, in 68 to 221 buses in forty
  minutes, on top of as many cars as the signals bear without them (Q6.i1); in Aachen that doubles what
  everybody loses. Recommended: keep the figures, and let the buses count when the traffic of cars is fitted to
  the signals.
- **Q42.i9** Who rides? No map says that either. Interim: some 22 people sit in a town's bus as it comes, 18 in one
  from further away, 35 in a school's; more on the way into town in the morning and out of it in the
  evening, fewer at midday. One in seven gets off at each stop, and about as many get on, more where many
  live and work within 250 m. No bus is ever full. Recommended: keep it; a bus that leaves people behind is
  only worth building once one can change how often buses come.
- **Q43.i9** What does somebody lose who goes by bus? Interim: he counts like everybody else, from when he comes to
  the stop. What he takes over waiting and riding if the bus had the roads for itself is lost: the red
  lights, the queues, and waiting longer because the bus is late. The stops themselves, and the wait
  between two buses that are on time, are nobody's fault and count as nothing. The goal asks that riders do not lose
  more than 5 % more, as it does for drivers and cyclists. Recommended: keep it.
- **Q44.i9** May a plan touch a line's way? Interim: a bus drives through a closed street, for its line goes there,
  and never takes another way, however long the queue; markings that would leave it no way are refused.
  Nobody leaves his car because the bus got faster, so the game says nothing about the best reason to
  give buses room. Recommended: keep both; people who choose how they travel are the larger step of Q5.i1.
- **Q45.i9** Should one be able to build bays, so that a bus stops beside the road? Interim: no. Buses that never
  stop cost drivers at most 4 seconds each less than buses that stop in the lane, at the three places of the game, and
  a bay makes the bus wait to get back in. Recommended: leave them out until a place is found where it matters.
- **Q46.i11** What does a signal do for a bus? Interim: priority belongs to every way of running signals
  and is no fourth way beside them; it costs €5,000 a junction. A bus says that it comes 250 m before the
  line, once its last stop before it is behind it. Fixed times hold the green for it for 12 seconds at most,
  or cut the greens before its own to half, and then catch up with the clock, so that a green wave lasts.
  Actuated signals do the same with their own greens. One bus is served per cycle, so the others get their
  green. Pressure counts the people in the bus instead of one vehicle. Recommended: keep it; count people for the
  other ways too only if the owner finds that an empty bus should wait.
- **Q47.i11** Who may use a bus lane, and where can there be one? Interim: in one direction of a road, only
  where a line goes, at the kerb or beside the bicycles' lane, in spare width or in place of a lane for
  cars. Bicycles without a lane of their own ride in it, as is often allowed;
  cars never do, not even to turn right. It ends where the road's stretch does. Priced like other markings
  (Q27.i5). Recommended: keep it, and let cars that turn right in for the last metres once somebody misses it.
- **Q48.i13** How much of a signal's green do the buses fill when the traffic of cars is fitted to the
  signals (Q41.i9, Q6.i1)? Interim: a bus counts as two cars, at every signal its line passes, and cars and
  bicycles fill what is left of the 45 %; the buses themselves stay as many as they are. That takes 2 to 6 %
  of the trips away at the three places of the game, none in Wiesbaden, 2 to 5 % in Trier and Regensburg,
  9 % in Aachen and 24 % in Lübeck. In Aachen the buses add a fifth to a third to what everybody loses and
  no longer double it. Actuated signals alone then meet the goal on 77 of 96 days and not on 59, so Q40.i8
  weighs more than before. Recommended: keep it; the figure for a bus is the one usual in books on signals.
- **Q49.i14** Who walks, and where to? The owner was asked twice (Q12.i1, Q10.i1) and has not answered; people on
  foot are in the game because the entries here recommended it. No map says how many there are. Interim:
  of those who set out from the houses, three for every ten who go by car or bicycle, and half as many again
  who come into the district or go out of it. They go to other houses, the less likely the farther: few beyond
  a kilometre. At the three places of the game they are 16 to 26 % of all people. They are drawn like the trips, never
  from the plan. The game calls it a guess. Recommended: keep it; in the middle of a town, where more would
  walk, it is rather too few.
- **Q50.i14** What does somebody on foot lose, and how does he cross? Interim: he counts as one, like everybody
  else, and loses what he waits and what he goes round because of the roads, against the same way without
  any. The goal asks that people on foot lose no more than 5 % more, as it does for the others. At signals he waits
  for green; whoever turns lets him go; at a zebra crossing whoever drives stops; elsewhere he waits until the
  whole road is free, or half of it where there is an island, for as long as he needs and three seconds more.
  That is the rule of the Highway Capacity Manual, and beside a road of 800 cars an hour he waits 37 s where the book
  says 32, at 1,400 more than the book. Nobody crosses in the red, and nobody crosses a road of more than 50 km/h
  between two junctions. Recommended: keep it.
- **Q51.i14** How much green do people on foot need? Interim: they walk with the phase that lets nobody drive straight
  over their way, while those who turn give way. No green is shorter than five seconds and the time the slowest needs
  for the road, at one metre a second, less the five seconds between two phases; with an island, for the wider half.
  Every programme keeps to it, those the player sets as well, so a road of four lanes takes a green of some 14 s
  and a short cycle is no longer free. Where the way of running sees who waits, a button calls the green and
  nobody's green is held longer than it has to be. Recommended: keep it.
- **Q52.i14** Does the play itself now punish switching the signals off, so that the rule in Q12.i1 can go? No.
  At the three places of the game, four days each, everybody loses as found, with every signal actuated, and
  with every signal off: Hammer Straße 63, 40, 30 s in the morning and 73, 35, 21 in the evening; Kolde-Ring 48, 27,
  14 and 37, 27, 12; Eberstadt 134, 71, 56 and 252, 221, 228. Off is best in eight of nine hours. Of those on foot
  alone it is best in six; in Eberstadt in the evening they lose 39 s and not 31. What was tried so that the
  play would say it: turning cars that give way, a green long enough for the slowest, gaps as wide as the book's, and one in
  five who do not dare to cross a wide or fast road by a gap and go round. That moves the figures and not the order,
  because a gap in the traffic comes sooner than a green. Interim: the rule stays as it was. Recommended: keep it, and say plainly
  that signals stand there for safety, which the game does not count; it could go once the game counts what one
  dares not do, which is a step of its own and the owner's to want.
- **Q53.i14** Do drivers from a side road take gaps that are too short? Looked at beside the same book: out of a side
  road with one lane 770 get over a main road with 600 cars an hour, where the book says 417; 529 against 320 at
  800, 347 against 245 at 1,000. So junctions without signals bear more than real ones, which is a part of why
  switching off pays. With gaps of four seconds instead of two and a half, seven of the nine hours are still
  best without signals. Interim: left as it is, because it moves every place and every goal. Recommended: a
  step of its own, measured like this one.
- **Q54.i14** What do people on foot not do? They never leave the car because the way on foot got better, and never
  take it because the road got worse; so a plan that makes walking pleasant earns only the seconds of those
  who walk already. Children who are not let out because of a road are not missed by anybody. Interim: the game says so.
  Recommended: with Q5.i1, people who choose how they travel, which is the larger step.
- **Q55.i14** Do people on foot change what a good plan is? Yes. Actuated signals alone meet the goal on 49 of 96 days and no longer
  on 77 (Q40.i8), because in 12 of 16 rush hours those on foot pay more than the 5 % the goal allows. No cheap single measure
  meets it (Q3.i1), and in every hour some plan within the budget does. Interim: the rule for the goal stays and counts those on
  foot as a group like the others; nothing was tuned. Recommended: keep it. It is what Q40.i8 asked for, by another way.
- **Q56.i15** Which tools are there for people on foot? Interim: zebra crossings and islands. Four were built and each was tried
  alone at every place it fits in the three districts, at each hour, on four days. *Green for everybody on foot at once*, so that
  whoever turns finds nobody in his way, made it worse for everybody on the average of every hour, by 1 to 29 s, and for those on
  foot in eight of nine: it costs all the others a phase, and people on foot wait for one green in the cycle. *A signal with a button*
  between two junctions changed less than half a second on the average of any hour, for €25,000: the gap mostly comes before
  the red would. Both were taken out again. Signals with buttons that the map has are there and work. Recommended: leave them out;
  try green for all at once again if there is ever a place where far more people walk than here.
- **Q57.i15** What do a zebra crossing and an island cost, and where may they be? Interim: €6,000 and €9,000. No zebra crossing where
  signals tell people when to go, where a direction has more than one lane for cars, or where more than 50 km/h is driven. No
  island where the lanes, each as narrow as they may be, leave less than two metres. The road is built at night, so the hour begins
  again. Recommended: keep it until somebody has played with them.
- **Q58.i15** Are these tools worth having, if they gain so little? On the average of all places where they fit, in
  the three districts, they change what everybody loses by no more than 0.5 s either way and what those on foot lose by no more
  than 0.2 s. The 41 best places saved everybody 2.3 s on the four days they were picked on and 0.3 s on 24 others. At a few those on
  foot save one second, at two in Eberstadt three, of 15 to 30, and there everybody else pays more than that. In five town centres
  looked at once (Mainz, Bonn, Kassel, Heidelberg, Potsdam) it is the same, but for Mainz in the evening, where a zebra crossing costs
  everybody 2 s on the average of 757 places. An engineer who puts them wherever people wait longest, for all the money, never met the goal
  there and made Bonn 12 to 29 % worse. Interim: they stay, because they are what one would look for, and the lessons show where they
  matter. Recommended: count what a road keeps people from doing (Q54.i14) before more tools of this kind.
- **Q59.i15** Is €30,000 right for every place? In the five town centres, with 14 to 37 signals, the best plan of each hour met the goal on 39
  of 60 days; at the eight places before them on 84 of 96. In Bonn in the evening and Kassel at midday it was one of four. The money
  makes four signals actuated, wherever one plays, and a big place needs more of them before anybody notices. No cheap measure met it anywhere. Interim:
  the same money everywhere. Recommended: let it grow with the number of signals beyond a dozen, measured at places of its own; the
  districts of the game would stay as they are.
- **Q60.i16** When does the game name a place for a tool? The places named before were the best of hundreds on a few days, and many were
  luck. Interim: a place is picked on some days and named only if it held on at least 40 others: more than three standard errors from
  nothing, for all together or for those it is said for, and on day 1 as well, which is the day everybody plays. `--example tools`
  measures like that by default. What it found is in the README. Recommended: keep it; a tool without such a place is said to have none.
- **Q61.i16** What about tools without a place in the three districts? On other days no priority road, no short lane for turning left and no
  limit of 30 km/h saved anybody time anywhere there, and zebra crossings and islands gained only for those on foot, by less than a
  second in most places. Priority roads and lanes for turning left hold in their lessons, and the lanes in Oldenburg. Interim: the lessons say so
  in the game, and the tools stay. Recommended: a fourth district where they are worth something, rather than a change of the tools; that
  is for the owner.
- **Q62.i16** When is a lesson good? One was passed by its own solution on 3 of 40 days, and others by half of what they teach, or by the
  opposite. Interim: whoever does what it teaches passes on day 1 and on at least 11 of 12 other days, whoever does half of it not on
  day 1 and on at most 4 of the 12, whoever does nothing never. Twelve of the fourteen got other traffic, times or goals for that; what they teach is the same.
  Most are longer now, up to 30 minutes of the clock, and a lesson half played before the change begins again.
- **Q63.i17** What does a junction carry, and what should it? Measured at test junctions with an endless queue, beside the American Highway
  Capacity Manual (`--example carries`; the German HBS reckons alike). A signal is right: 1,877 cars go straight on in an hour of green, by the
  book 1,900; those who turn are a quarter too slow. Signs are not. Straight over a main road twice as many get as by the book (840 an hour and
  not 417 across 600), to the left 1.4 to 1.7 times, to the right 1.0 to 1.5 times. Left from the main road too few get: 0.8 to 0.2 times. And at a signal
  where both roads have one lane, a queue that turns left let nobody through who came towards it. For *right before left* the book has no figure.
  Interim: the book is what the rules for giving way are held to, whatever that does to the districts. Recommended: keep it.
- **Q64.i17** Do the districts need their signals at all? Mostly not, by the book as well. There are 31 junctions with signals in the three
  districts. In the busiest quarter of each of the three hours (days 241 to 244, `--example loads`) signs alone would keep everybody waiting less in 77 of
  the 93 cases, for most of these junctions see fewer than 1,000 vehicles an hour. So that switching signals off saves time there (Q12.i1, Q52.i14) is mostly true
  to life; signals stand in such places for safety and for those on foot. In six cases signs could not bear what comes: Karlsruher Straße at Pfungstädter
  Straße at every hour, Weseler Straße at Geiststraße in the morning and evening, and Pfungstädter Straße at B 426 in the evening. In the game five of these six
  signals too are better off, which is the fault of Q63.i17. Interim: the traffic stays as it is (Q13.i1). Recommended: a busier day to choose, as Q13.i1 says
  already; that is for the owner.
- **Q65.i18** Which gap does somebody take who gives way? It follows Q53.i14 and Q63.i17. Interim: one that leaves so many seconds between him
  and the next of those who go first: 2.7 to turn right out of a side road, 4.0 to go straight over, 4.2 to turn left, 1.0 to turn left from the main road.
  Whoever was second in the queue is over the line no sooner than 3.3, 4.0 and 3.8 s after the one before him. These seven figures were
  chosen at test junctions so that as many get through as by the Highway Capacity Manual, and no district had a say. At 200 to 1,400 cars an hour on the main road,
  with one lane or two in a direction, a side road now carries what the book says within 10 % or 40 cars an hour (`tests/capacity.rs`). For
  *right before left* the book has no figure, and the same gaps hold there. Bicycles look as they did. Recommended: keep it.
- **Q66.i18** Why do those who turn stay below the book? Whoever turns left from the main road gets through 0.7 to 0.85 times as often as the book says, and in an hour of
  green 1,300 turn left and not 1,800. It is not the gap: a car here goes round a bend of ten metres at 18 km/h, and the book lets it be faster. Interim: left as it is,
  for how a bend slows is what one of the lessons teaches, and it would move every signal in every place. Recommended: a step of its own, if
  somebody who plays finds that cars turn too slowly.
- **Q67.i18** Do people on foot hold up those who turn right as much as in the book? At a signal hardly: with 300 and 600 of them an hour 590 and 571 cars turn right,
  and 537 and 368 by the book. People here cross in a group when their green begins, and then the way is free. Interim: left as it is.
  Recommended: look at it again if a place comes in where so many walk.
- **Q68.i19** Is switching all signals off still the best plan, now that nobody gets through a gap a driver would not take? Mostly, and mostly that is true to
  life. Without the rule of Q12.i1 it would be the best plan in seven of the nine hours, before it was in eight. In Eberstadt in the evening everybody loses more
  without signals than with them (278 s and 261, before 228 and 252), and on Hammer Straße in the morning as much as with actuated ones, those who drive 76 s and
  not 59. In the other hours the junctions see too little traffic to need signals for the time they save, by the Highway Capacity Manual as well (Q64.i17). With the rule and
  the money there is, *signals off where most stand* still meets the goal on Hammer Straße at midday on 4 of 4 days, in the morning no longer on any (before on 4). Interim: the
  rule stays as it is. Recommended: keep it, for signals stand there for safety and for those on foot. If signals should be worth more, a busier day to choose (Q13.i1), which
  is for the owner.
- **Q69.i19** Which tools have a place now? It follows Q61.i16. A priority road has one: Sperlichstraße at Von-Stauffenberg-Straße, Kolde-Ring in the evening, where everybody
  loses 2.3 ± 0.2 s less, on 40 of 40 days; with the gaps of before it was worth nothing there. The lesson names it. A short lane for turning left and a limit of
  30 km/h still have none in the three districts. The bus lane before Industriestraße in the evening is no longer named: riders lose by it. All other places the
  game names held on 40 days that neither picked nor told them. Interim: the lessons and the README say so. Recommended: as in Q61.i16, a fourth district for the lanes, which is for the owner.
- **Q70.i19** Why does the game do better than the book without signals at Weseler Straße and Geiststraße? In the evening its signals leave everybody there 27 s worse
  off than signs would, though by the Highway Capacity Manual signs cannot bear what comes. Karlsruher Straße at Pfungstädter Straße and B 426 at Pfungstädter Straße, which stood on the same
  list (Q64.i17), agree with the book in the evening now. The reason was not found: it is not those who turn left there, and it is not that slow traffic lets
  in who has waited long (Q14.i1), for without that it is still 24 s. Interim: left as it is, and nothing the game says rests on it.
  Recommended: look at who goes first there one by one, before anything else is changed in the rules for giving way.
- **Q71.i19** Do actuated signals still do most of the work (Q40.i8, Q55.i14)? As much as before. Alone, for €24,000, they meet the goal on 48 of 96 days at the first eight
  places and not on 49, and on 24 of 60 in the five town centres, as before; at the three places of the game on 26 of 36 and not on 24. The gaps of drivers were not
  what made them strong: they are good because most hours have little traffic, and a signal that waits for nobody loses nothing then. In Kassel in the
  morning and at midday no plan within the money meets the goal any more. Interim: as it is. Recommended: a busier day to choose (Q13.i1), and more
  money for places with many signals (Q59.i15); both are for the owner.
