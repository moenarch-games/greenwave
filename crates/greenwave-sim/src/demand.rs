//! Who wants to go where, and when. The trips of an hour follow from the district, the hour and a
//! seed alone, never from what the engineer does: that is what makes two plans comparable.

use std::collections::BTreeMap;

use glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::bus::{Rider, Run, Timetable};
use crate::foot::{self, Stroll};
use crate::geometry::{bend, heading};
use crate::hash::Scatter;
use crate::network::{Class, LinkId, Network};
use crate::plan::District;
use crate::route::{self, Alone};
use crate::sketch::Sketch;
use crate::vehicle::{Kind, TICKS_PER_SECOND};

/// Seconds in which the trips of a district begin, and after which its hour is judged.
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
    pub(crate) fn tide(self) -> f64 {
        [0.35, 0.0, -0.35][self as usize]
    }

    /// How many of those who live and of those who work somewhere set out in an hour.
    pub(crate) fn leaving(self) -> (f64, f64) {
        [(0.28, 0.04), (0.10, 0.14), (0.10, 0.34)][self as usize]
    }

    /// How strongly homes and work draw people.
    pub(crate) fn drawing(self) -> (f64, f64) {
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
    /// For a bus, which of the hour's it is.
    pub run: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Demand {
    pub hour: Hour,
    pub seed: u64,
    /// Seconds in which trips begin, and after which the hour is judged.
    pub span: u64,
    pub end: u64,
    /// In the order they set out.
    pub trips: Vec<Trip>,
    pub runs: Vec<Run>,
    /// Who rides the buses.
    pub riders: Vec<Rider>,
    /// Who walks, in the order they set out.
    pub strolls: Vec<Stroll>,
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
        Self::with_buses(district, hour, seed, volume, 1.0)
    }

    /// The same with buses that come more or less often.
    #[must_use]
    pub fn with_buses(district: &District, hour: Hour, seed: u64, volume: f64, buses: f64) -> Self {
        let district = district.as_found();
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
            let mut known: BTreeMap<(Kind, LinkId, LinkId), Option<f64>> = BTreeMap::new();
            let cost = empty_roads(network, if bicycles { Kind::Bicycle } else { Kind::Car });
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
                let key = (kind, origin.link, target.link);
                let seconds = known.entry(key).or_insert_with(|| {
                    let way = district.chart.way(kind, origin.link, target.link, &cost);
                    let (way, _) = way?;
                    Some(alone(network, kind, &way, &origin, &target))
                });
                let Some(empty) = *seconds else { continue };
                trips.push(Trip {
                    due: due as u64,
                    kind,
                    from: origin.link,
                    leaves_at: origin.at,
                    to: target.link,
                    arrives_at: target.at,
                    empty: empty.max(1.0),
                    run: None,
                });
            }
        }
        let table = Timetable::new(network, hour, seed, SPAN, buses);
        let strolls = foot::strolls(network, hour, seed, volume);
        Self {
            strolls,
            ..Self::of(network, hour, seed, [SPAN, END], trips, table)
        }
    }

    /// The trips of a place where it is known who goes where: as many as its streams say, one
    /// after the other with chance between them.
    ///
    /// # Panics
    ///
    /// If a stream leads nowhere; a place is opened first, which refuses that.
    #[must_use]
    pub fn streams(
        district: &District,
        place: &Sketch,
        hour: Hour,
        [span, end]: [u64; 2],
        seed: u64,
    ) -> Self {
        let district = district.as_found();
        let network = &district.network;
        let mut trips = Vec::new();
        for (number, stream) in place.streams.iter().enumerate() {
            let (from, to) = place.ends(network, stream).expect("the place was opened");
            for (kind, hourly) in [
                (Kind::Car, stream.cars),
                (Kind::Lorry, stream.lorries),
                (Kind::Bicycle, stream.bicycles),
            ] {
                let count = (hourly * span as f64 / 3600.0).round() as u64;
                if count == 0 {
                    continue;
                }
                let cost = empty_roads(network, kind);
                let way = district.chart.way(kind, from, to, &cost);
                let (way, _) = way.expect("the stream leads somewhere");
                let limit = |link: LinkId| network.link(link).limit;
                let drive = Alone::new(network, kind, &way, limit);
                let speed = limit(from).min(kind.fastest());
                let empty = drive.seconds(kind.length(), drive.long(), speed);
                let label = 100 + 3 * number as u64 + kind as u64;
                let mut scatter = Scatter::new(seed, label);
                // Each somewhere in his own part of the time, so that no hour is much fuller.
                let part = (span * TICKS_PER_SECOND) as f64 / count as f64;
                trips.extend((0..count).map(|index| Trip {
                    due: ((index as f64 + scatter.unit()) * part) as u64,
                    kind,
                    from,
                    leaves_at: 0.0,
                    to,
                    arrives_at: network.link(to).length,
                    empty: empty.max(1.0),
                    run: None,
                }));
            }
        }
        let table = Timetable::new(network, hour, seed, span, 1.0);
        let mut new = Self::of(network, hour, seed, [span, end], trips, table);
        for (number, walkers) in place.walkers.iter().enumerate() {
            let ends = Sketch::corners(network, walkers).expect("the place was opened");
            let count = (walkers.people * span as f64 / 3600.0).round() as u64;
            let metres = network.paths.empty(ends[0], ends[1]);
            let metres = metres.expect("the place was opened");
            let mut scatter = Scatter::new(seed, 10_000 + number as u64);
            let part = (span * TICKS_PER_SECOND) as f64 / count.max(1) as f64;
            for index in 0..count {
                for [from, to] in [ends, [ends[1], ends[0]]] {
                    let due = ((index as f64 + scatter.unit()) * part) as u64;
                    new.strolls
                        .push(Stroll::new(due, [from, to], metres, &mut scatter));
                }
            }
        }
        new.strolls.sort_by_key(|one| (one.due, one.from, one.to));
        new
    }

    /// The same people without the buses and those who ride them.
    #[must_use]
    pub fn without_buses(mut self) -> Self {
        self.trips.retain(|trip| trip.run.is_none());
        self.runs.clear();
        self.riders.clear();
        self
    }

    /// The same people without those who walk.
    #[must_use]
    pub fn without_walkers(mut self) -> Self {
        self.strolls.clear();
        self
    }

    /// The people of an hour in the order they set out, the buses among them.
    fn of(
        network: &Network,
        hour: Hour,
        seed: u64,
        [span, end]: [u64; 2],
        mut trips: Vec<Trip>,
        table: Timetable,
    ) -> Self {
        let buses = table.runs.iter().zip(&table.due).enumerate();
        trips.extend(buses.map(|(index, (run, due))| {
            let way = &network.plain.lines[run.line].way;
            let to = way[way.len() - 1];
            Trip {
                due: *due,
                kind: Kind::Bus,
                from: way[0],
                leaves_at: 0.0,
                to,
                arrives_at: network.link(to).length,
                empty: run.ends,
                run: Some(index),
            }
        }));
        trips.sort_by_key(|trip| (trip.due, trip.kind, trip.from, trip.to));
        Self {
            hour,
            seed,
            span,
            end,
            trips,
            runs: table.runs,
            riders: table.riders,
            strolls: Vec::new(),
        }
    }
}

/// Seconds each link takes on empty roads as imported.
fn empty_roads(network: &Network, kind: Kind) -> Vec<f64> {
    (0..network.links().len())
        .map(|link| route::empty(network, kind, link, network.link(link).limit))
        .collect()
}

/// Seconds for a way with nobody else about: through its bends, and from standing where it begins
/// at a house.
fn alone(network: &Network, kind: Kind, way: &[LinkId], origin: &End, target: &End) -> f64 {
    let limit = |link: LinkId| network.link(link).limit;
    let drive = Alone::new(network, kind, way, limit);
    let end = drive.long() - (network.link(target.link).length - target.at);
    let speed = if origin.gate.is_some() {
        limit(origin.link).min(kind.fastest())
    } else {
        0.0
    };
    drive.seconds(origin.at.max(kind.length()), end, speed)
}

/// When in the span somebody sets out: few at first, most in the middle.
pub(crate) fn moment(scatter: &mut Scatter) -> f64 {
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

/// The middle of the district, and where from there town lies: on one side of it, always the same.
pub(crate) fn town(network: &Network) -> (DVec2, DVec2) {
    let gates = &network.plain.gates;
    let places = gates.iter().map(|gate| network.junctions[gate.junction].at);
    let centre = places.sum::<DVec2>() / gates.len().max(1) as f64;
    let mut scatter = Scatter::new(network.hash(), 2);
    let angle = scatter.between(0.0, std::f64::consts::TAU);
    (centre, DVec2::new(libm::cos(angle), libm::sin(angle)))
}

/// Where trips begin and where they end, each with how many an hour.
#[allow(clippy::type_complexity)]
pub(crate) fn ends(
    network: &Network,
    hour: Hour,
    bicycles: bool,
) -> (Vec<(End, f64)>, Vec<(End, f64)>) {
    let (mut origins, mut targets) = (Vec::new(), Vec::new());
    let (centre, town) = town(network);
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
