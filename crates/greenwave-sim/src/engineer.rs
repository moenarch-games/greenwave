//! Scripted engineers. They change a district by the commands a person has, within the same
//! budget, and know nothing a person cannot see. They judge the rules: see `examples/engineers`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::demand::Demand;
use crate::foot::{CrossingId, Guard, Help};
use crate::measure::{Report, Strain};
use crate::network::{Class, Control, JunctionId, LinkId, Network, Use};
use crate::plan::{Command, District, Plan, Shut, main_road};
use crate::scenario::{CHEAP, Goal, Standing};
use crate::section::{self, Freed, Marks, Tool};
use crate::signal::{self, Layout, Programme, Runs};
use crate::trial::{Verdict, run};
use crate::vehicle::Cause;
use crate::wave::{Approach, along, approaches, road};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Engineer {
    /// Leaves everything as imported.
    Idle,
    /// Gives every signal this cycle, whatever goes on there.
    Cycle(u32),
    /// Puts this layout at every signal.
    Layout(Layout),
    /// Makes everything but motorways this slow.
    Slow(u32),
    /// Switches every signal off.
    Dark,
    /// Switches signals off where people stand longest, as far as that is allowed and the money goes.
    Darkest,
    /// Looks where people stand, changes one thing there, runs the hour again and keeps what helps.
    Looks { trials: u32 },
    /// Gives the busiest road right of way where nobody has it.
    Signed,
    /// Works the times of every signal out from the traffic of the hour before.
    WorkedOut,
    /// Has the signals run so where people stand longest, as far as the money goes.
    Runs(Runs),
    /// The same with buses first, at the signals that riders come to.
    BusesFirst(Runs),
    /// A lane for buses where riders stand longest, as far as the money goes.
    BusLanes,
    /// Both, the lanes for half of the money.
    ForBuses,
    /// The same everywhere, whatever it costs.
    RunsAll(Runs),
    /// Sets the signals along the main road to each other, for the better of its directions.
    Wave,
    /// Works the times out first and sets them to each other then.
    WorkedWave,
    /// Lanes for those who turn left first, so that they are in nobody's way, and a wave then.
    LanesWave,
    /// A wave first, then looks.
    Both { trials: u32 },
    /// A lane for those who turn left where cars lose most behind them, as far as the money goes.
    TurnLanes,
    /// Lanes for bicycles where cars lose most behind them and the road has room.
    CycleLanes,
    /// Lanes for bicycles along the main road, in place of a lane for cars where need be.
    CycleRoad,
    /// Zebra crossings, islands and signals with a button where people on foot wait longest or go
    /// round, as far as the money goes.
    Crossings,
    /// Green for all on foot at once at every signal, whatever it costs.
    WalksApart,
    /// Closes the small streets to cars and lorries by which most of them come through, as far as
    /// the money goes, and works the signals' times out again if `times` is set.
    Shuts { times: bool },
    /// Whatever answers what people wait for, one thing after the other, kept if it helps those
    /// it is done for.
    Tries { trials: u32, whom: For },
    /// Signals that see who comes for half of the money first, then the same with what is left.
    Whole { trials: u32, whom: For },
}

/// Whom an engineer works for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum For {
    /// All together, whoever pays.
    All,
    Motors,
    Bicycles,
    Riders,
    /// Those who go on foot.
    Walkers,
    /// All together, but nobody who travels one way may pay for the others.
    Fair,
}

impl For {
    fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Motors => "cars",
            Self::Bicycles => "bicycles",
            Self::Riders => "buses",
            Self::Walkers => "people on foot",
            Self::Fair => "both alike",
        }
    }
}

impl Engineer {
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::Idle => "as imported".into(),
            Self::Cycle(cycle) => format!("cycle {cycle} s everywhere"),
            Self::Layout(Layout::Facing) => "two phases everywhere".into(),
            Self::Layout(Layout::LeftApart) => "left turns apart everywhere".into(),
            Self::Layout(Layout::OneByOne) => "each road alone everywhere".into(),
            Self::Slow(limit) => format!("{limit} km/h everywhere"),
            Self::Dark => "all signals off".into(),
            Self::Darkest => "signals off where most stand".into(),
            Self::Looks { trials } => format!("looks at the queues ({trials} trials)"),
            Self::Signed => "a priority road where there was none".into(),
            Self::WorkedOut => "times worked out".into(),
            Self::Runs(runs) => format!("{}, within the budget", way(runs)),
            Self::BusesFirst(runs) => format!("{}, buses first", way(runs)),
            Self::BusLanes => "bus lanes where riders stand".into(),
            Self::ForBuses => "bus lanes, then buses first".into(),
            Self::RunsAll(runs) => format!("{}, everywhere", way(runs)),
            Self::Wave => "green wave".into(),
            Self::WorkedWave => "times worked out, then a wave".into(),
            Self::LanesWave => "lanes for turning left, then a wave".into(),
            Self::Both { trials } => format!("green wave, then looks ({trials})"),
            Self::TurnLanes => "lanes for turning left".into(),
            Self::CycleLanes => "cycle lanes where there is room".into(),
            Self::CycleRoad => "cycle lanes along the main road".into(),
            Self::Crossings => "crossings where people wait or go round".into(),
            Self::WalksApart => "green for all on foot at once, everywhere".into(),
            Self::Shuts { times: false } => "closes the ways through small streets".into(),
            Self::Shuts { times: true } => "closes them, then times worked out".into(),
            Self::Tries { trials, whom } => {
                format!("tries everything for {} ({trials})", whom.name())
            }
            Self::Whole { trials, whom } => {
                format!("actuated, then tries for {} ({trials})", whom.name())
            }
        }
    }

    /// The plan this engineer makes. The careless rules ignore the budget; the table says what
    /// they cost.
    #[must_use]
    pub fn plan(self, district: &Arc<District>, demand: &Arc<Demand>, goal: &Goal) -> Plan {
        let network = &district.network;
        let mut plan = Plan::default();
        let mut give = |command: Command| {
            if let Ok(next) = plan.with(district, &command) {
                plan = next;
            }
        };
        match self {
            Self::Idle => {}
            Self::Cycle(cycle) => {
                for (junction, programme) in signals(district, &Plan::default()) {
                    give(set(junction, programme.stretched(network, junction, cycle)));
                }
            }
            Self::Layout(layout) => {
                for (junction, old) in signals(district, &Plan::default()) {
                    let mut programme = district.programme(junction, layout, old.cycle());
                    programme.offset = old.offset;
                    give(set(junction, programme));
                }
            }
            Self::Slow(limit) => {
                let links = (0..network.links().len())
                    .filter(|link| network.link(*link).class > Class::Trunk)
                    .collect();
                give(Command::SetLimit { links, limit });
            }
            Self::Dark => {
                for (junction, _) in signals(district, &Plan::default()) {
                    give(dark(network, junction));
                }
            }
            Self::Darkest => {
                let strain = run(district, demand, plan).strain;
                return at_the_worst(district, &strain, goal.budget, |junction| {
                    dark(network, junction)
                });
            }
            Self::Signed => {
                let strain = run(district, demand, Plan::default()).strain;
                for junction in 0..network.junctions.len() {
                    if district.controls[junction] == Control::RightFirst
                        && district.is_managed(junction)
                    {
                        let major = busiest(network, junction, &strain.came);
                        let control = Some(Control::Priority { major, halt: false });
                        give(Command::SetControl { junction, control });
                    }
                }
            }
            Self::WorkedOut => return worked_out(district, demand, Plan::default()),
            Self::Shuts { times } => {
                let plan = shuts(district, demand, goal);
                if times {
                    return worked_out(district, demand, plan);
                }
                return plan;
            }
            Self::Runs(_) | Self::RunsAll(_) => {
                let (runs, budget) = match self {
                    Self::RunsAll(runs) => (runs, u32::MAX),
                    Self::Runs(runs) => (runs, goal.budget),
                    _ => unreachable!(),
                };
                let strain = run(district, demand, plan).strain;
                return runs_by(district, &strain, budget, runs);
            }
            Self::BusesFirst(runs) => {
                let strain = run(district, demand, Plan::default()).strain;
                return buses_first(district, &strain, goal.budget, runs, Plan::default());
            }
            Self::Crossings => return crossings(district, demand, goal.budget),
            Self::WalksApart => {
                for (junction, old) in signals(district, &Plan::default()) {
                    give(set(junction, old.with_walk(network, junction, true)));
                }
            }
            Self::BusLanes => return bus_lanes(district, demand, goal.budget),
            Self::ForBuses => {
                let plan = bus_lanes(district, demand, goal.budget / 2);
                let strain = run(district, demand, plan.clone()).strain;
                return buses_first(district, &strain, goal.budget, Runs::Fixed, plan);
            }
            Self::Looks { trials } => return look(district, demand, goal, plan, trials),
            Self::Wave => return wave(district, demand, goal, &plan),
            Self::WorkedWave => {
                let plan = worked_out(district, demand, Plan::default());
                return wave(district, demand, goal, &plan);
            }
            Self::LanesWave => {
                let plan = Self::TurnLanes.plan(district, demand, goal);
                return wave(district, demand, goal, &plan);
            }
            Self::TurnLanes => {
                let causes = [Cause::Left];
                return marks(district, demand, goal, &causes, |network, link| {
                    section::left_lane(network, link)
                        .into_iter()
                        .chain(section::short_left(network, link))
                        .collect()
                });
            }
            Self::CycleLanes => {
                let causes = [Cause::Bicycle];
                return marks(district, demand, goal, &causes, |network, link| {
                    let both = section::both_ways(network, link, section::cycle_lane);
                    both.into_iter()
                        .chain(section::cycle_lane(network, link))
                        .collect()
                });
            }
            Self::CycleRoad => {
                for link in arterial(district, &plan).iter().flat_map(|one| &one.links) {
                    for tool in [Tool::CycleLanes, Tool::CycleForCars] {
                        let there = district.marked(&plan);
                        let marks = tool.marks(&there.network, *link);
                        let next = marks.map(|marks| plan.with(&there, &paint(marks)));
                        if let Some(Ok(next)) = next {
                            plan = next;
                            break;
                        }
                    }
                }
            }
            Self::Tries { trials, whom } => {
                return tries(district, demand, goal, plan, trials, whom);
            }
            Self::Whole { trials, whom } => {
                let half = Goal {
                    budget: goal.budget / 2,
                    ..*goal
                };
                let plan = Self::Runs(Runs::Answers).plan(district, demand, &half);
                return tries(district, demand, goal, plan, trials, whom);
            }
            Self::Both { trials } => {
                let plan = wave(district, demand, goal, &plan);
                return look(district, demand, goal, plan, trials);
            }
        }
        plan
    }
}

fn way(runs: Runs) -> &'static str {
    match runs {
        Runs::Fixed => "fixed times",
        Runs::Answers => "answers to who is there",
        Runs::Pressure => "serves the greatest pressure",
    }
}

/// The programme run another way. Where people are waited for, green may last longer than by the
/// clock.
fn with(old: &Programme, runs: Runs) -> Programme {
    let mut new = old.clone();
    new.runs = runs;
    new
}

/// Signals run so where people stand longest, as far as the money goes.
fn runs_by(district: &Arc<District>, strain: &Strain, budget: u32, runs: Runs) -> Plan {
    at_the_worst(district, strain, budget, |junction| {
        let control = match &district.controls[junction] {
            Control::Signals(old) => Some(Control::Signals(with(old, runs))),
            _ => None,
        };
        Command::SetControl { junction, control }
    })
}

/// Has signals run so and know of the buses, those first before which riders stand longest.
fn buses_first(
    found: &Arc<District>,
    strain: &Strain,
    budget: u32,
    runs: Runs,
    mut plan: Plan,
) -> Plan {
    let district = found.marked(&plan);
    let stand = |junction: JunctionId| -> f64 {
        let arriving = &district.network.junctions[junction].arriving;
        arriving.iter().map(|link| strain.stood[*link][2]).sum()
    };
    let mut all = signals(&district, &plan);
    all.retain(|(junction, _)| stand(*junction) > 60.0);
    all.sort_by(|a, b| stand(b.0).total_cmp(&stand(a.0)).then(a.0.cmp(&b.0)));
    for (junction, old) in all {
        let new = Programme {
            buses: true,
            ..with(&old, runs)
        };
        if let Ok(next) = plan.with(&district, &set(junction, new))
            && next.cost(found) <= budget
        {
            plan = next;
        }
    }
    plan
}

/// Marks lanes for buses where riders stand longest: beside the others where the road has room,
/// and else in place of one.
fn bus_lanes(district: &Arc<District>, demand: &Arc<Demand>, budget: u32) -> Plan {
    let strain = run(district, demand, Plan::default()).strain;
    let stand = |link: &LinkId| strain.stood[*link][2];
    let mut links: Vec<LinkId> = (0..district.network.links().len())
        .filter(|link| stand(link) > 60.0)
        .collect();
    links.sort_by(|a, b| stand(b).total_cmp(&stand(a)).then(a.cmp(b)));
    let mut plan = Plan::default();
    for link in links {
        let there = district.marked(&plan);
        for tool in [Tool::BusLane, Tool::BusForCars] {
            if let Some(marks) = tool.marks(&there.network, link)
                && let Ok(next) = plan.with(&there, &paint(marks))
                && next.cost(district) <= budget
            {
                plan = next;
                break;
            }
        }
    }
    plan
}

/// What might help people over a road, the cheapest first.
const HELPS: [Help; 4] = [
    Help {
        guard: Guard::Zebra,
        island: false,
    },
    Help {
        guard: Guard::Gap,
        island: true,
    },
    Help {
        guard: Guard::Zebra,
        island: true,
    },
    Help {
        guard: Guard::Button,
        island: false,
    },
];

/// The crossings at which people on foot lose more than a minute in the hour, by waiting or by
/// going round, and how much; the worst first.
fn missed(strain: &Strain) -> Vec<(CrossingId, f64)> {
    let lost = strain.crossings.iter().zip(&strain.shunned);
    let mut all: Vec<(CrossingId, f64)> = lost
        .map(|(waits, round)| waits[0] + round[0])
        .enumerate()
        .filter(|(_, lost)| *lost > 60.0)
        .collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    all
}

/// The first help each of these crossings can have that has none, the worst first.
fn crossings(district: &Arc<District>, demand: &Arc<Demand>, budget: u32) -> Plan {
    let strain = run(district, demand, Plan::default()).strain;
    let mut plan = Plan::default();
    for (crossing, _) in missed(&strain) {
        if district.network.paths.crossings[crossing].guard != Guard::Gap {
            continue;
        }
        for help in HELPS {
            let help = Some(help);
            if let Ok(next) = plan.with(district, &Command::SetHelp { crossing, help })
                && next.cost(district) <= budget
            {
                plan = next;
                break;
            }
        }
    }
    plan
}

/// What anybody would do without looking twice: single measures, for little money and for all there
/// is. A district's goal is set by what the best of them save ([`Goal::set_by`]). `strain` is that
/// of the hour as found, in which people set out for `span` seconds.
#[must_use]
pub fn yardsticks(district: &Arc<District>, strain: &Strain, span: u64, budget: u32) -> Vec<Plan> {
    let all = [
        timed(district, Plan::default(), strain, span),
        runs_by(district, strain, budget / CHEAP, Runs::Answers),
        // Where most go by bus this saves as much as dearer measures.
        buses_first(
            district,
            strain,
            budget / CHEAP,
            Runs::Fixed,
            Plan::default(),
        ),
        runs_by(district, strain, budget, Runs::Answers),
        runs_by(district, strain, budget, Runs::Pressure),
    ];
    let mut plans: Vec<Plan> = Vec::new();
    for plan in all {
        let is_new = plan != Plan::default() && !plans.contains(&plan);
        if is_new && plan.cost(district) <= budget {
            plans.push(plan);
        }
    }
    plans
}

/// Gives a command to one junction with signals after the other, those first where people stand
/// longest in the hour as found, as far as the money goes.
fn at_the_worst(
    district: &Arc<District>,
    strain: &Strain,
    budget: u32,
    command: impl Fn(JunctionId) -> Command,
) -> Plan {
    let mut plan = Plan::default();
    let stood = |junction: usize| strain.movements[junction].iter().sum::<f64>();
    let mut all: Vec<JunctionId> = signals(district, &plan)
        .into_iter()
        .map(|(junction, _)| junction)
        .collect();
    all.sort_by(|a, b| stood(*b).total_cmp(&stood(*a)).then(a.cmp(b)));
    for junction in all {
        if let Ok(next) = plan.with(district, &command(junction))
            && next.cost(district) <= budget
        {
            plan = next;
        }
    }
    plan
}

/// Closes the streets below the main roads that most drive through, one after the other.
fn shuts(district: &Arc<District>, demand: &Arc<Demand>, goal: &Goal) -> Plan {
    let network = &district.network;
    let mut plan = Plan::default();
    let strain = run(district, demand, plan.clone()).strain;
    let through = |link: LinkId| through(network, &strain.came, link);
    let mut links: Vec<LinkId> = (0..network.links().len())
        .filter(|link| network.link(*link).class >= Class::Street && through(*link) >= 20)
        .collect();
    links.sort_by_key(|link| (std::cmp::Reverse(through(*link)), *link));
    for link in links {
        if plan.shut.contains_key(&link) {
            continue;
        }
        let command = Command::SetShut {
            links: network.street(link),
            shut: Some(Shut::Motors),
        };
        if let Ok(next) = plan.with(district, &command)
            && next.cost(district) <= goal.budget
        {
            plan = next;
        }
    }
    plan
}

/// How many cars and lorries drove along a link and on into another road.
fn through(network: &Network, came: &[u32], link: LinkId) -> u32 {
    let turns = network.onward[link].iter().flatten();
    turns
        .filter(|turn| network.turns[**turn].for_cars())
        .map(|turn| came[*turn])
        .sum()
}

/// Every signal's times worked out from those who came in the hour as `plan` has it.
fn worked_out(found: &Arc<District>, demand: &Arc<Demand>, plan: Plan) -> Plan {
    let strain = run(found, demand, plan.clone()).strain;
    timed(&found.marked(&plan), plan, &strain, demand.span)
}

/// The same from an hour that was played already.
fn timed(district: &Arc<District>, mut plan: Plan, strain: &Strain, span: u64) -> Plan {
    for (junction, old) in signals(district, &plan) {
        let mut programme = district.worked_out(junction, &old, &strain.came, span);
        programme.offset = old.offset % programme.cycle();
        if let Ok(next) = plan.with(district, &set(junction, programme)) {
            plan = next;
        }
    }
    plan
}

fn paint(marks: Marks) -> Command {
    let lanes = marks.into_iter();
    Command::SetLanes {
        lanes: lanes.map(|(link, lanes)| (link, Some(lanes))).collect(),
    }
}

/// Marks lanes where cars lose most behind those who wait for `causes`, the first of the markings
/// that fits, as far as the money goes.
fn marks(
    district: &Arc<District>,
    demand: &Arc<Demand>,
    goal: &Goal,
    causes: &[Cause],
    markings: impl Fn(&Network, LinkId) -> Vec<Marks>,
) -> Plan {
    let mut plan = Plan::default();
    let strain = run(district, demand, plan.clone()).strain;
    let lost = |link: &LinkId| -> f64 {
        let behind = &strain.behind[*link];
        causes.iter().map(|cause| behind[*cause as usize]).sum()
    };
    let mut links: Vec<LinkId> = (0..district.network.links().len())
        .filter(|link| lost(link) > 60.0)
        .collect();
    links.sort_by(|a, b| lost(b).total_cmp(&lost(a)).then(a.cmp(b)));
    for link in links {
        let there = district.marked(&plan);
        for marks in markings(&there.network, link) {
            if let Ok(next) = plan.with(&there, &paint(marks))
                && next.cost(district) <= goal.budget
            {
                plan = next;
                break;
            }
        }
    }
    plan
}

/// Something to try, how much time is lost where it would help, and where that is.
struct Idea {
    commands: Vec<Command>,
    worth: f64,
    place: (bool, usize),
}

/// What might help given what people wait for, everywhere at once.
fn everything(district: &Arc<District>, plan: &Plan, verdict: &Verdict, span: u64) -> Vec<Idea> {
    let network = &district.network;
    let strain = &verdict.strain;
    let mut all = Vec::new();
    for (junction, movements) in strain.movements.iter().enumerate() {
        let stood = movements.iter().sum::<f64>();
        if stood < 60.0 {
            continue;
        }
        for (rank, control) in ideas(district, plan, verdict, junction, span)
            .into_iter()
            .enumerate()
        {
            let control = Some(control);
            all.push(Idea {
                commands: vec![Command::SetControl { junction, control }],
                worth: stood / (2 + rank) as f64,
                place: (false, junction),
            });
        }
    }
    for (crossing, lost) in missed(strain) {
        let at = &network.paths.crossings[crossing];
        let place = (true, at.halves[0].link);
        for (rank, help) in HELPS.into_iter().enumerate() {
            if at.guard == Guard::Gap {
                let help = Some(help);
                all.push(Idea {
                    commands: vec![Command::SetHelp { crossing, help }],
                    worth: lost / (1 + rank) as f64,
                    place,
                });
            }
        }
        if let Some(junction) = at.junction
            && let Control::Signals(old) = plan.control(district, junction)
            && !old.walks_apart()
        {
            all.push(Idea {
                commands: vec![set(junction, old.with_walk(network, junction, true))],
                worth: lost,
                place,
            });
        }
    }
    for (link, road) in network.links().iter().enumerate() {
        let behind = &strain.behind[link];
        let lefts = behind[Cause::Left as usize] + 0.3 * behind[Cause::Red as usize];
        let turning = [section::left_lane, section::short_left];
        for marks in turning.iter().filter_map(|marking| marking(network, link)) {
            // The same, and a green of their own.
            let mut commands = vec![paint(marks)];
            if lefts > 60.0 {
                all.push(Idea {
                    commands: commands.clone(),
                    worth: lefts,
                    place: (true, link),
                });
            }
            let there = plan.with(district, &commands[0]);
            if let (true, Ok(there)) = (lefts > 60.0, there) {
                let marked = district.marked(&there);
                if let Control::Signals(old) = there.control(&marked, road.to) {
                    let mut apart = marked.programme(road.to, Layout::LeftApart, old.cycle());
                    apart.offset = old.offset;
                    commands.push(set(road.to, apart));
                    all.push(Idea {
                        commands,
                        worth: 0.8 * lefts,
                        place: (true, link),
                    });
                }
            }
        }
        let bicycles = behind[Cause::Bicycle as usize] + strain.stood[link][1];
        if bicycles > 60.0
            && road
                .cycle_lane()
                .is_some_and(|lane| road.lanes[lane].of == Use::Traffic)
        {
            let along = network.course(link);
            for (rank, marking) in [section::cycle_lane, section::cycle_lane_for_cars]
                .into_iter()
                .enumerate()
            {
                let one = if rank == 0 {
                    section::both_ways(network, link, marking)
                } else {
                    section::cycle_lanes_for_cars(network, link)
                };
                let there: Marks = along
                    .iter()
                    .filter_map(|link| marking(network, *link))
                    .flatten()
                    .collect();
                let there = (there.len() > 1).then_some(there);
                for (more, marks) in [one, there].into_iter().enumerate() {
                    all.extend(marks.map(|marks| Idea {
                        commands: vec![paint(marks)],
                        worth: bicycles / (1 + rank + more) as f64,
                        place: (true, link),
                    }));
                }
            }
        }
        let riders = strain.stood[link][2];
        if riders > 60.0 {
            let along = network.course(link);
            let tools = [Tool::BusLane, Tool::BusForCars];
            for (rank, tool) in tools.into_iter().enumerate() {
                let marks = |link: &LinkId| tool.marks(network, *link);
                let there: Marks = along.iter().filter_map(marks).flatten().collect();
                let there = (there.len() > 1).then_some(there);
                for (more, marks) in [marks(&link), there].into_iter().enumerate() {
                    all.extend(marks.map(|marks| Idea {
                        commands: vec![paint(marks)],
                        worth: riders / (1 + rank + more) as f64,
                        place: (true, link),
                    }));
                }
            }
        }
        all.extend(ways(network, strain, link));
    }
    all
}

/// What one might try with a road itself: one-way, the lanes freed for one or the other, or closed
/// to those who only come through.
fn ways(network: &Network, strain: &Strain, link: LinkId) -> Vec<Idea> {
    let road = network.link(link);
    let comes = through(network, &strain.came, link);
    let stood = |junction: JunctionId| strain.movements[junction].iter().sum::<f64>();
    let place = &network.junctions[road.to];
    let all: u32 = place
        .arriving
        .iter()
        .map(|link| through(network, &strain.came, *link))
        .sum();
    if comes < 10 || stood(road.to) < 120.0 {
        return Vec::new();
    }
    // Without them the others at the junction it leads to would wait less.
    let part = f64::from(comes) / f64::from(all.max(1));
    let worth = stood(road.to) * part;
    let mut ideas = Vec::new();
    if road.class >= Class::Tertiary {
        let both = [Some(link), road.opposite].into_iter().flatten().collect();
        let street = network.street(link);
        for (links, rank) in [(both, 2.0), (street, 3.0)] {
            let shut = Some(Shut::Motors);
            ideas.push(Idea {
                commands: vec![Command::SetShut { links, shut }],
                worth: worth / rank,
                place: (true, link),
            });
        }
    }
    // The other direction stays: nobody comes to that junction by this road any more.
    if let Some(back) = road.opposite.filter(|_| part < 0.3) {
        for (freed, rank) in [
            (Freed::Bicycles, 2.5),
            (Freed::Cars, 3.5),
            (Freed::Nobody, 4.0),
        ] {
            ideas.extend(section::one_way(network, back, freed).map(|marks| Idea {
                commands: vec![paint(marks)],
                worth: worth / rank,
                place: (true, link),
            }));
        }
    }
    ideas
}

/// Tries one thing after the other where most time is lost, and keeps what helps `whom`.
fn tries(
    found: &Arc<District>,
    demand: &Arc<Demand>,
    goal: &Goal,
    start: Plan,
    trials: u32,
    whom: For,
) -> Plan {
    let mut plan = start;
    let first = run(found, demand, Plan::default()).report;
    let mut verdict = run(found, demand, plan.clone());
    let score = |report: &Report| match whom {
        For::All | For::Fair => report.all().lost(),
        For::Motors => report.motors().lost(),
        For::Bicycles => report.kinds[2].lost(),
        For::Riders => report.kinds[3].lost(),
        For::Walkers => report.on_foot.lost(),
    };
    let mut tried: Vec<Vec<Command>> = Vec::new();
    let mut visits: BTreeMap<(bool, usize), u32> = BTreeMap::new();
    let mut left = trials.saturating_sub(1);
    while left > 0 {
        let district = found.marked(&plan);
        let worth = |idea: &Idea| idea.worth / f64::from(1 + visits.get(&idea.place).unwrap_or(&0));
        let best = everything(&district, &plan, &verdict, demand.span)
            .into_iter()
            .filter(|idea| !tried.contains(&idea.commands))
            .max_by(|a, b| worth(a).total_cmp(&worth(b)));
        let Some(idea) = best else { break };
        tried.push(idea.commands.clone());
        let mut next = Ok(plan.clone());
        for command in &idea.commands {
            next = next.and_then(|plan| plan.with(&district, command));
        }
        let Ok(next) = next else { continue };
        if next == plan || next.cost(&district) > goal.budget {
            continue;
        }
        left -= 1;
        *visits.entry(idea.place).or_default() += 1;
        let after = run(found, demand, next.clone());
        let standing = Standing::new(goal, 0, &first, &after.report);
        let spares = standing.spares_everybody();
        let pays = whom == For::Fair && !spares;
        if !pays && score(&after.report) < score(&verdict.report) - 0.05 {
            (plan, verdict) = (next, after);
        }
    }
    plan
}

/// The two roads to a junction from which most come.
fn busiest(network: &Network, junction: JunctionId, came: &[u32]) -> BTreeSet<LinkId> {
    let mut roads: Vec<(u32, LinkId)> = network.junctions[junction]
        .arriving
        .iter()
        .map(|link| {
            let turns = network.onward[*link].iter().flatten();
            (turns.map(|turn| came[*turn]).sum(), *link)
        })
        .collect();
    roads.sort_unstable();
    roads
        .into_iter()
        .rev()
        .take(2)
        .map(|(_, link)| link)
        .collect()
}

fn dark(network: &Network, junction: JunctionId) -> Command {
    Command::SetControl {
        junction,
        control: Some(Control::Priority {
            major: main_road(network, junction),
            halt: false,
        }),
    }
}

fn set(junction: JunctionId, programme: Programme) -> Command {
    Command::SetControl {
        junction,
        control: Some(Control::Signals(programme)),
    }
}

/// The junctions with signals and what these run by.
#[must_use]
pub fn signals(district: &District, plan: &Plan) -> Vec<(JunctionId, Programme)> {
    (0..district.network.junctions.len())
        .filter_map(|junction| match plan.control(district, junction) {
            Control::Signals(programme) => Some((junction, programme.clone())),
            _ => None,
        })
        .collect()
}

/// Seconds people lose on the average, those who have not arrived counted by what they have lost.
fn lost(report: &Report) -> f64 {
    report.all().lost()
}

/// Goes to the junctions where most time is stood, tries what a person would, and keeps it if the
/// same hour goes better by it.
fn look(
    district: &Arc<District>,
    demand: &Arc<Demand>,
    goal: &Goal,
    start: Plan,
    trials: u32,
) -> Plan {
    let network = &district.network;
    let mut plan = start;
    let mut verdict = run(district, demand, plan.clone());
    let mut left = trials.saturating_sub(1);
    // What has been tried at a junction since it last changed.
    let mut tried: Vec<usize> = vec![0; network.junctions.len()];
    while left > 0 {
        let stood = |junction: usize| verdict.strain.movements[junction].iter().sum::<f64>();
        let worst = (0..network.junctions.len())
            .filter(|junction| {
                tried[*junction] < ideas(district, &plan, &verdict, *junction, demand.span).len()
            })
            .max_by(|a, b| {
                let worth = |junction: usize| stood(junction) / (1 + tried[junction]) as f64;
                worth(*a).total_cmp(&worth(*b)).then(b.cmp(a))
            });
        let Some(junction) = worst.filter(|junction| stood(*junction) > 0.0) else {
            break;
        };
        let idea = ideas(district, &plan, &verdict, junction, demand.span)[tried[junction]].clone();
        tried[junction] += 1;
        let Ok(next) = plan.with(
            district,
            &Command::SetControl {
                junction,
                control: Some(idea),
            },
        ) else {
            continue;
        };
        if next == plan || next.cost(district) > goal.budget {
            continue;
        }
        left -= 1;
        let after = run(district, demand, next.clone());
        if lost(&after.report) < lost(&verdict.report) - 0.05 {
            plan = next;
            verdict = after;
            tried[junction] = 0;
        }
    }
    plan
}

/// What one might try at a junction, given where people stand: the likeliest first.
fn ideas(
    district: &District,
    plan: &Plan,
    verdict: &Verdict,
    junction: JunctionId,
    span: u64,
) -> Vec<Control> {
    let network = &district.network;
    let stood = &verdict.strain.movements[junction];
    let mut ideas = Vec::new();
    match plan.control(district, junction) {
        Control::Signals(programme) => {
            let phases: Vec<f64> = programme
                .phases
                .iter()
                .map(|phase| {
                    (0..stood.len())
                        .filter(|index| phase.green & (1 << index) != 0)
                        .map(|index| stood[index])
                        .sum()
                })
                .collect();
            let most = (0..phases.len()).max_by(|a, b| phases[*a].total_cmp(&phases[*b]));
            let least = (0..phases.len()).min_by(|a, b| phases[*a].total_cmp(&phases[*b]));
            if let (Some(most), Some(least)) = (most, least) {
                let shortest = signal::least(network, junction, &programme.greens())[least];
                for step in [8, 4] {
                    // From those who hardly wait to those who do.
                    let mut moved = programme.clone();
                    let give = step.min(moved.phases[least].seconds.saturating_sub(shortest));
                    if most != least && give > 0 {
                        moved.phases[least].seconds -= give;
                        moved.phases[most].seconds += give;
                        ideas.push(Control::Signals(moved));
                    }
                }
                let mut longer = programme.clone();
                longer.phases[most].seconds += 6;
                ideas.push(Control::Signals(longer));
            }
            let worked_out = district.worked_out(junction, programme, &verdict.strain.came, span);
            ideas.push(Control::Signals(worked_out));
            for runs in Runs::ALL {
                ideas.push(Control::Signals(with(programme, runs)));
            }
            let arriving = &network.junctions[junction].arriving;
            if arriving
                .iter()
                .any(|link| verdict.strain.stood[*link][2] > 60.0)
            {
                ideas.insert(
                    0,
                    Control::Signals(Programme {
                        buses: !programme.buses,
                        ..programme.clone()
                    }),
                );
            }
            let cycle = programme.cycle();
            ideas.push(Control::Signals(programme.stretched(
                network,
                junction,
                cycle * 3 / 4,
            )));
            for shift in [cycle / 4, cycle / 2, cycle * 3 / 4] {
                let mut later = programme.clone();
                later.offset = (later.offset + shift) % cycle;
                ideas.push(Control::Signals(later));
            }
            for layout in Layout::ALL {
                let mut other = district.programme(junction, layout, cycle);
                other.offset = programme.offset;
                other.buses = programme.buses;
                ideas.push(Control::Signals(other));
            }
        }
        Control::RightFirst => ideas.push(Control::Priority {
            major: main_road(network, junction),
            halt: false,
        }),
        Control::Priority { .. } => ideas.push(Control::RightFirst),
    }
    ideas
}

/// The main road: the longest row of signals in which each comes straight on from the one before,
/// along the largest roads.
#[must_use]
pub fn arterial(district: &District, plan: &Plan) -> Vec<Approach> {
    let network = &district.network;
    let class = |road: &[Approach]| {
        let links = road.iter().flat_map(|one| &one.links);
        links.map(|link| network.link(*link).class).max()
    };
    signals(district, plan)
        .into_iter()
        .flat_map(|(junction, _)| approaches(district, plan, junction))
        .map(|approach| road(district, plan, &approach))
        .max_by_key(|road| (road.len(), std::cmp::Reverse(class(road))))
        .unwrap_or_default()
}

/// The main road set to a green wave, in one direction and in the other; the better one is kept,
/// if any is better than `start`.
fn wave(district: &Arc<District>, demand: &Arc<Demand>, goal: &Goal, start: &Plan) -> Plan {
    let there = arterial(district, start);
    let back = there.last().and_then(|last| {
        let all = approaches(district, start, last.from);
        let back = all.into_iter().find(|one| one.from == last.to)?;
        Some(road(district, start, &back))
    });
    let lost = |plan: &Plan| lost(&run(district, demand, plan.clone()).report);
    let mut best = (start.clone(), lost(start));
    for road in [Some(there), back].into_iter().flatten() {
        let mut plan = start.clone();
        for command in along(district, start, &road) {
            if let Ok(next) = plan.with(district, &command)
                && next.cost(district) <= goal.budget
            {
                plan = next;
            }
        }
        let after = lost(&plan);
        if after < best.1 {
            best = (plan, after);
        }
    }
    best.0
}
