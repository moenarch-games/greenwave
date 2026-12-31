//! What two neighbouring signals have to do with each other: when those the one lets go reach the
//! other, and what it shows them then.

use std::sync::Arc;

use crate::network::{Control, JunctionId, LinkId, Way};
use crate::plan::{Command, District, Plan};
use crate::route::Alone;
use crate::signal::{CHANGE, Programme, Runs};
use crate::vehicle::Kind;

/// A junction with signals and the road that leads from it to another one.
#[derive(Clone, Debug, PartialEq)]
pub struct Approach {
    pub from: JunctionId,
    pub to: JunctionId,
    /// The links between the two, in the direction of travel.
    pub links: Vec<LinkId>,
    pub metres: f64,
}

/// How far back a neighbour still matters: beyond, a platoon has come apart.
const REACH: f64 = 700.0;

/// The junctions with signals whose traffic comes straight on to `to`.
#[must_use]
pub fn approaches(district: &District, plan: &Plan, to: JunctionId) -> Vec<Approach> {
    let network = &district.network;
    let has_signals = |junction| matches!(plan.control(district, junction), Control::Signals(_));
    let mut found: Vec<Approach> = Vec::new();
    for last in &network.junctions[to].arriving {
        if !network.link(*last).for_cars() {
            continue;
        }
        let mut links = vec![*last];
        let mut metres = network.link(*last).length;
        while metres < REACH && links.len() < 40 {
            let first = links[links.len() - 1];
            let from = network.link(first).from;
            if has_signals(from) {
                links.reverse();
                if from != to {
                    found.push(Approach {
                        from,
                        to,
                        links,
                        metres,
                    });
                }
                break;
            }
            // Back along whatever comes straight on, the largest road first.
            let before = network.junctions[from]
                .turns
                .iter()
                .map(|turn| &network.turns[*turn])
                .filter(|turn| turn.to == first && turn.for_cars() && turn.way == Way::Through)
                .map(|turn| turn.from)
                .min_by_key(|link| (network.link(*link).class, *link));
            let Some(before) = before.filter(|link| !links.contains(link)) else {
                break;
            };
            links.push(before);
            metres += network.link(before).length;
        }
    }
    found
}

/// The road a neighbour's traffic comes along, from the first signals on it to the last, each
/// coming straight on from the one before.
#[must_use]
pub fn road(district: &District, plan: &Plan, over: &Approach) -> Vec<Approach> {
    let network = &district.network;
    let straight = |one: &Approach, next: &Approach| {
        let from = one.links[one.links.len() - 1];
        network.onward[from].iter().flatten().any(|turn| {
            let turn = &network.turns[*turn];
            turn.to == next.links[0] && turn.way == Way::Through && turn.for_cars()
        })
    };
    let class = |one: &Approach| {
        let classes = one.links.iter().map(|link| network.link(*link).class);
        (classes.max(), one.to, one.from)
    };
    let all: Vec<Approach> = (0..network.junctions.len())
        .filter(|junction| matches!(plan.control(district, *junction), Control::Signals(_)))
        .flat_map(|junction| approaches(district, plan, junction))
        .collect();
    let mut road = vec![over.clone()];
    let is_new = |road: &[Approach], junction: JunctionId| {
        road.iter()
            .all(|one| one.from != junction && one.to != junction)
    };
    while let Some(next) = all
        .iter()
        .filter(|next| next.from == road[road.len() - 1].to && is_new(&road, next.to))
        .filter(|next| straight(&road[road.len() - 1], next))
        .min_by_key(|next| class(next))
    {
        road.push(next.clone());
    }
    while let Some(before) = all
        .iter()
        .filter(|before| before.to == road[0].from && is_new(&road, before.from))
        .filter(|before| straight(before, &road[0]))
        .min_by_key(|before| class(before))
    {
        road.insert(0, before.clone());
    }
    road
}

/// What makes a green wave of a road: one cycle for all its signals, the longest there is among
/// them, and each turns green as those the one before has let go arrive.
#[must_use]
pub fn along(district: &Arc<District>, plan: &Plan, road: &[Approach]) -> Vec<Command> {
    let programme = |plan: &Plan, junction| match plan.control(district, junction) {
        Control::Signals(programme) => Some(programme.clone()),
        _ => None,
    };
    let Some(first) = road.first() else {
        return Vec::new();
    };
    let all = road
        .iter()
        .map(|one| one.to)
        .chain([first.from])
        .collect::<Vec<_>>();
    let cycle = all
        .iter()
        .filter_map(|junction| programme(plan, *junction))
        .map(|programme| programme.cycle())
        .max()
        .unwrap_or(0);
    let mut plan = plan.clone();
    let mut commands = Vec::new();
    let mut give = |plan: &mut Plan, junction, programme: Programme| {
        let command = Command::SetControl {
            junction,
            control: Some(Control::Signals(programme)),
        };
        if let Ok(next) = plan.with(district, &command)
            && next != *plan
        {
            *plan = next;
            commands.push(command);
        }
    };
    if let Some(old) = programme(&plan, first.from) {
        let mut new = if old.cycle() == cycle {
            old
        } else {
            old.stretched(&district.network, first.from, cycle)
        };
        new.runs = Runs::Fixed;
        give(&mut plan, first.from, new);
    }
    for approach in road {
        if let Some(new) = approach.matched(district, &plan) {
            give(&mut plan, approach.to, new);
        }
    }
    commands
}

impl Approach {
    /// Seconds a car takes that sets out from standing: it has to get going, and bends slow it.
    #[must_use]
    pub fn seconds(&self, district: &District, plan: &Plan) -> f64 {
        let limit = |link| plan.goes(district, link);
        let drive = Alone::new(&district.network, Kind::Car, &self.links, limit);
        drive.seconds(0.0, drive.long(), 0.0)
    }

    /// Seconds from when the first of those let go at `from` arrive until the light before them
    /// turns green: nothing if it has just done so, less than nothing if it did before.
    #[must_use]
    pub fn late(&self, district: &District, plan: &Plan) -> Option<i32> {
        for junction in [self.from, self.to] {
            if let Control::Signals(programme) = plan.control(district, junction)
                && programme.runs != Runs::Fixed
            {
                return None;
            }
        }
        let (sends, begins) = (self.sends(district, plan)?, self.begins(district, plan)?);
        let whole = begins.1 as i32;
        if sends.1 != begins.1 {
            return None;
        }
        let arrives = f64::from(sends.0) + self.seconds(district, plan);
        let late = (begins.0 as i32 - arrives.round() as i32).rem_euclid(whole);
        Some(if late > whole / 2 { late - whole } else { late })
    }

    /// The offset at `to` that turns the light green as they arrive, and the cycle it needs.
    #[must_use]
    pub fn matched(&self, district: &District, plan: &Plan) -> Option<Programme> {
        let (starts, cycle) = self.sends(district, plan)?;
        let Control::Signals(old) = plan.control(district, self.to) else {
            return None;
        };
        let mut programme = if old.cycle() == cycle {
            old.clone()
        } else {
            old.stretched(&district.network, self.to, cycle)
        };
        // Only the clock keeps signals together.
        programme.runs = Runs::Fixed;
        let whole = programme.cycle();
        let before = before(&programme, self.phase_to(district, &programme)?);
        // Two seconds early, so that the first need not brake.
        let arrives = f64::from(starts) + self.seconds(district, plan) - 2.0;
        programme.offset = (arrives.round() as u32 + whole - before % whole) % whole;
        Some(programme)
    }

    /// When the light at `from` lets them go, within the cycle, and the cycle.
    fn sends(&self, district: &District, plan: &Plan) -> Option<(u32, u32)> {
        let Control::Signals(programme) = plan.control(district, self.from) else {
            return None;
        };
        let network = &district.network;
        let place = &network.junctions[self.from];
        // Of the movements that lead here, the one that comes straight on along the largest road.
        let movement = place
            .turns
            .iter()
            .map(|turn| &network.turns[*turn])
            .filter(|turn| turn.to == self.links[0] && turn.for_cars())
            .min_by_key(|turn| {
                (
                    turn.way != Way::Through,
                    network.link(turn.from).class,
                    turn.from,
                )
            })?
            .movement;
        let phase = first_green(programme, movement)?;
        Some((
            (programme.offset + before(programme, phase)) % programme.cycle(),
            programme.cycle(),
        ))
    }

    fn begins(&self, district: &District, plan: &Plan) -> Option<(u32, u32)> {
        let Control::Signals(programme) = plan.control(district, self.to) else {
            return None;
        };
        let phase = self.phase_to(district, programme)?;
        Some((
            (programme.offset + before(programme, phase)) % programme.cycle(),
            programme.cycle(),
        ))
    }

    fn phase_to(&self, district: &District, programme: &Programme) -> Option<usize> {
        let last = self.links[self.links.len() - 1];
        let movement = district.network.junctions[self.to]
            .movements
            .iter()
            .position(|movement| movement.from == last && !movement.left)?;
        first_green(programme, movement)
    }
}

fn first_green(programme: &Programme, movement: usize) -> Option<usize> {
    programme
        .phases
        .iter()
        .position(|phase| phase.green & (1 << movement) != 0)
}

/// Seconds from the programme's beginning to a phase's.
fn before(programme: &Programme, phase: usize) -> u32 {
    programme.phases[..phase]
        .iter()
        .map(|phase| phase.seconds + CHANGE)
        .sum()
}
