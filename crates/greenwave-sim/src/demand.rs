//! Who wants to go where, and when. The trips of an hour follow from the district, the hour and a
//! seed alone, never from what the engineer does: that is what makes two plans comparable.

use std::collections::BTreeMap;

use glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::geometry::{bend, heading};
use crate::hash::Scatter;
use crate::network::{Class, LinkId, Network};
use crate::plan::District;
use crate::route::{self, empty};
use crate::vehicle::{Kind, TICKS_PER_SECOND};

/// Seconds in which trips begin, and after which the hour is judged.
pub const SPAN: u64 = 2_400;
pub const END: u64 = 3_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Hour {
    Morning,
    Midday,
    Evening,
}

impl Hour {
    pub const ALL: [Self; 3] = [Self::Morning, Self::Midday, Self::Evening];

    #[must_use]
    pub fn name(self) -> &'static str {
        ["Morning", "Midday", "Evening"][self as usize]
    }

    /// When it begins, in seconds of the day.
    #[must_use]
    pub fn begins(self) -> u64 {
        [7 * 3600 + 900, 12 * 3600, 16 * 3600 + 1800][self as usize]
    }

    /// How much traffic there is against the morning's.
    fn volume(self) -> f64 {
        [1.0, 0.72, 1.05][self as usize]
    }

    /// How much more leads into town than out of it.
    fn tide(self) -> f64 {
        [0.35, 0.0, -0.35][self as usize]
    }

    /// How many of those who live and of those who work somewhere set out in an hour.
    fn leaving(self) -> (f64, f64) {
        [(0.28, 0.04), (0.10, 0.14), (0.10, 0.34)][self as usize]
    }

    /// How strongly homes and work draw people.
    fn drawing(self) -> (f64, f64) {
        [(0.05, 0.35), (0.12, 0.14), (0.28, 0.10)][self as usize]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trip {
    /// The tick it wants to set out at.
    pub due: u64,
    pub kind: Kind,
    pub from: LinkId,
    /// Metres along the first link, and along the last.
    pub leaves_at: f64,
    pub to: LinkId,
    pub arrives_at: f64,
    /// Seconds the way takes on empty roads as imported, without a signal or anybody to wait for.
    pub empty: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Demand {
    pub hour: Hour,
    pub seed: u64,
    /// In the order they set out.
    pub trips: Vec<Trip>,
}

/// A place where trips begin or end.
#[derive(Clone, Copy)]
pub(crate) struct End {
    pub(crate) link: LinkId,
    at: f64,
    place: DVec2,
    gate: Option<Way>,
}

/// The road that leads in or out where a trip begins or ends at the edge.
#[derive(Clone, Copy)]
struct Way {
    class: Class,
    heads: DVec2,
}

/// Cars an hour in the morning on each lane that leads in, by the road's class.
fn flow(class: Class) -> f64 {
    [950.0, 620.0, 430.0, 330.0, 190.0, 60.0, 20.0, 0.0][class as usize]
}

/// Bicycles an hour on a road that leads in.
fn cycling(class: Class) -> f64 {
    [0.0, 20.0, 110.0, 150.0, 130.0, 60.0, 20.0, 40.0][class as usize]
}

/// Trips are not all in a car: this many of those who live or work here ride a bicycle.
const CYCLISTS: f64 = 0.34;

impl Demand {
    /// The trips of `hour` in `district`; `volume` makes them more or fewer than usual.
    #[must_use]
    pub fn new(district: &District, hour: Hour, seed: u64, volume: f64) -> Self {
        let network = &district.network;
        let mut trips = Vec::new();
        for (bicycles, label) in [(false, 11), (true, 12)] {
            let mut scatter = Scatter::new(seed ^ (hour as u64) << 40, label);
            let (origins, targets) = ends(network, hour, bicycles);
            if origins.is_empty() || targets.is_empty() {
                continue;
            }
            let totals = |ends: &[(End, f64)]| -> Vec<f64> {
                ends.iter()
                    .scan(0.0, |sum, (_, weight)| {
                        *sum += weight;
                        Some(*sum)
                    })
                    .collect()
            };
            let from = totals(&origins);
            let hourly = from[from.len() - 1] * volume * district.traffic;
            let count = (hourly * SPAN as f64 / 3600.0).round() as usize;
            let mut known: BTreeMap<(LinkId, LinkId), Option<f64>> = BTreeMap::new();
            let cost: Vec<f64> = (0..network.links().len())
                .map(|link| {
                    empty(
                        network,
                        if bicycles { Kind::Bicycle } else { Kind::Car },
                        link,
                        network.link(link).limit,
                    )
                })
                .collect();
            for _ in 0..count {
                let origin = origins[scatter.by(&from)].0;
                // Where to depends on where from.
                let weights: Vec<(End, f64)> = targets
                    .iter()
                    .map(|(target, weight)| (*target, weight * suits(&origin, target)))
                    .collect();
                let to = totals(&weights);
                let due = moment(&mut scatter) * TICKS_PER_SECOND as f64;
                let lorry = scatter.unit();
                if to[to.len() - 1] <= 0.0 {
                    continue;
                }
                let target = weights[scatter.by(&to)].0;
                let kind = if bicycles {
                    Kind::Bicycle
                } else if lorry
                    < if origin.gate.is_some_and(|way| way.class == Class::Motorway) {
                        0.12
                    } else {
                        0.04
                    }
                {
                    Kind::Lorry
                } else {
                    Kind::Car
                };
                let way = known.entry((origin.link, target.link)).or_insert_with(|| {
                    district
                        .chart
                        .way(kind, origin.link, target.link, &cost)
                        .map(|(way, _)| alone(network, kind, &way, &cost))
                });
                let Some(whole) = *way else { continue };
                let share =
                    |link: LinkId, metres: f64| cost[link] * metres / network.link(link).length;
                let empty = whole
                    - share(origin.link, origin.at)
                    - share(target.link, network.link(target.link).length - target.at);
                trips.push(Trip {
                    due: due as u64,
                    kind,
                    from: origin.link,
                    leaves_at: origin.at,
                    to: target.link,
                    arrives_at: target.at,
                    empty: empty.max(1.0),
                });
            }
        }
        trips.sort_by_key(|trip| (trip.due, trip.kind, trip.from, trip.to));
        Self { hour, seed, trips }
    }
}

/// Seconds for a way with nobody else about: its links, and its bends.
fn alone(network: &Network, kind: Kind, way: &[LinkId], cost: &[f64]) -> f64 {
    let mut seconds = cost[way[0]];
    for pair in way.windows(2) {
        let turn = network.onward[pair[0]]
            .iter()
            .flatten()
            .map(|turn| &network.turns[*turn])
            .find(|turn| turn.to == pair[1] && turn.cycles == kind.is_bicycle());
        if let Some(turn) = turn {
            let limit = network.link(pair[1]).limit.min(kind.fastest());
            seconds += turn.length / turn.speed.min(limit);
        }
        seconds += cost[pair[1]];
    }
    seconds + route::START
}

/// When in the span somebody sets out: few at first, most in the middle.
fn moment(scatter: &mut Scatter) -> f64 {
    let span = SPAN as f64;
    let at = scatter.unit();
    if at < 0.15 {
        at / 0.15 * 0.25 * span
    } else if at < 0.80 {
        (0.25 + (at - 0.15) / 0.65 * 0.5) * span
    } else {
        (0.75 + (at - 0.80) / 0.20 * 0.25) * span
    }
}

/// How much rather than elsewhere somebody from `origin` goes to `target`.
pub(crate) fn suits(origin: &End, target: &End) -> f64 {
    let apart = origin.place.distance(target.place);
    if apart < 200.0 {
        return 0.0;
    }
    let (Some(from), Some(to)) = (&origin.gate, &target.gate) else {
        return 1.0;
    };
    // Most who only pass through stay on their road; nobody comes to go back beside it.
    let ahead = match bend(from.heads, to.heads).abs() {
        angle if angle < 0.6 => 4.0,
        angle if angle < 1.2 => 2.0,
        angle if angle < 2.2 => 0.8,
        _ => 0.1,
    };
    let same = if from.class == to.class { 1.5 } else { 1.0 };
    ahead * same
}

/// Where trips begin and where they end, each with how many an hour.
#[allow(clippy::type_complexity)]
pub(crate) fn ends(
    network: &Network,
    hour: Hour,
    bicycles: bool,
) -> (Vec<(End, f64)>, Vec<(End, f64)>) {
    let (mut origins, mut targets) = (Vec::new(), Vec::new());
    let centre = {
        let gates = &network.plain.gates;
        gates
            .iter()
            .map(|gate| network.junctions[gate.junction].at)
            .sum::<DVec2>()
            / gates.len().max(1) as f64
    };
    // Town lies on one side of the district, always the same one.
    let mut scatter = Scatter::new(network.hash(), 2);
    let angle = scatter.between(0.0, std::f64::consts::TAU);
    let town = DVec2::new(libm::cos(angle), libm::sin(angle));
    for gate in &network.plain.gates {
        let place = network.junctions[gate.junction].at;
        let side = libm::cos(bend(town, place - centre));
        // From the far side of town, more come in the morning than go.
        let tide = 1.0 - side * hour.tide();
        let volume = |link: LinkId| {
            let link = network.link(link);
            if bicycles {
                if link.cycle_lane().is_some() {
                    cycling(link.class)
                } else {
                    0.0
                }
            } else {
                flow(link.class) * link.car_lanes().count() as f64
            }
        };
        let end = |link: LinkId, at: f64| End {
            link,
            at,
            place,
            gate: Some(Way {
                class: network.link(link).class,
                heads: heading(&network.link(link).path, at > 0.0),
            }),
        };
        if let Some(link) = gate.into {
            origins.push((end(link, 0.0), volume(link) * tide * hour.volume()));
        }
        if let Some(link) = gate.out {
            let end = end(link, network.link(link).length);
            targets.push((end, volume(link) * (2.0 - tide) * hour.volume()));
        }
    }
    let share = if bicycles { CYCLISTS } else { 1.0 - CYCLISTS };
    for (id, link) in network.links().iter().enumerate() {
        if link.homes + link.jobs < 1.0 || (bicycles && link.cycle_lane().is_none()) {
            continue;
        }
        let at = link.length / 2.0;
        let end = End {
            link: id,
            at,
            place: link.place(0, at).0,
            gate: None,
        };
        let (live, work) = hour.leaving();
        origins.push((end, (link.homes * live + link.jobs * work) * share));
        let (live, work) = hour.drawing();
        targets.push((end, (link.homes * live + link.jobs * work) * share));
    }
    origins.retain(|(_, weight)| *weight > 0.0);
    targets.retain(|(_, weight)| *weight > 0.0);
    (origins, targets)
}
