//! What two neighbouring signals have to do with each other: when those the one lets go reach the
//! other, and what it shows them then.

use crate::network::{Control, JunctionId, LinkId, Way};
use crate::plan::{District, Plan};
use crate::signal::{CHANGE, Programme};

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
                .filter(|turn| turn.to == first && !turn.cycles && turn.way == Way::Through)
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

impl Approach {
    /// Seconds the way takes at the limit, setting out from standing.
    #[must_use]
    pub fn seconds(&self, district: &District, plan: &Plan) -> f64 {
        let way: f64 = self
            .links
            .iter()
            .map(|link| {
                district.network.link(*link).length * 3.6 / f64::from(plan.limit(district, *link))
            })
            .sum();
        way + 3.0
    }

    /// Seconds from when the first of those let go at `from` arrive until the light before them
    /// turns green: nothing if it has just done so, less than nothing if it did before.
    #[must_use]
    pub fn late(&self, district: &District, plan: &Plan) -> Option<i32> {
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
            old.stretched(cycle)
        };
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
            .filter(|turn| turn.to == self.links[0] && !turn.cycles)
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
