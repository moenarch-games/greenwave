//! Buses: the lines a map has, how often they run, and who rides them. A map knows where a line
//! goes and where it stops, seldom how often it comes and never how many ride: both are made up
//! here. Interim: Q41.i9 and Q42.i9 in the decision atlas.

use glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::demand::{Hour, SPAN, town};
use crate::geometry::length;
use crate::hash::Scatter;
use crate::network::{LinkId, Network, Turn};
use crate::route::Alone;
use crate::vehicle::{Kind, TICKS_PER_SECOND};

/// What a line is for, which says how often it comes where the map does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Service {
    /// A line of the town itself.
    City,
    /// From further away, or one that stops seldom.
    Regional,
    /// For the beginning of school.
    School,
}

impl Service {
    /// Seconds between two buses of a line in one direction, if it runs at all in this hour.
    #[must_use]
    pub fn every(self, hour: Hour) -> Option<f64> {
        let minutes = match self {
            Self::City => [15.0, 20.0, 15.0],
            Self::Regional => [30.0, 60.0, 30.0],
            Self::School => [20.0, 0.0, 0.0],
        }[hour as usize];
        (minutes > 0.0).then_some(60.0 * minutes)
    }

    /// How many ride in a bus on the average, as it comes into the district in the morning.
    fn ride(self) -> f64 {
        match self {
            Self::City => 22.0,
            Self::Regional => 18.0,
            Self::School => 35.0,
        }
    }
}

/// Where a line stops.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    pub name: String,
    /// Which link of the line's way, and metres along it to where the bus's front stands.
    pub leg: usize,
    pub at: f64,
}

/// A bus line in one direction, or one of the ways it takes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub name: String,
    pub service: Service,
    pub way: Vec<LinkId>,
    pub stops: Vec<Stop>,
    /// Seconds between two buses, where the map says it.
    pub every: Option<f64>,
    /// The seconds of the day in which it runs, where the map says that.
    pub hours: Option<[u64; 2]>,
    /// One in so many buses of the line goes this way.
    pub share: u32,
    /// How many ride in it as it comes, and how many get on at each stop, where that is known.
    #[serde(default)]
    pub riders: Option<[f64; 2]>,
}

impl Line {
    /// Seconds between two buses that go this way in an hour, if any does.
    #[must_use]
    pub fn every(&self, hour: Hour) -> Option<f64> {
        let begins = hour.begins();
        if let Some([from, to]) = self.hours
            && (to <= begins || from >= begins + SPAN)
        {
            return None;
        }
        let known = self.every.or_else(|| self.service.every(hour))?;
        Some(known * f64::from(self.share.max(1)))
    }

    /// Whether a bus can go all of the line's way with the lanes `network` has.
    #[must_use]
    pub fn is_open(&self, network: &Network) -> bool {
        self.way.windows(2).all(|pair| {
            let turns = network.onward[pair[0]].iter().flatten();
            let mut turns = turns.map(|turn| &network.turns[*turn]);
            turns.any(|turn: &Turn| turn.to == pair[1] && turn.takes(Kind::Bus))
        })
    }

    /// Metres of the links before a leg.
    #[must_use]
    pub fn before(&self, network: &Network, leg: usize) -> f64 {
        let links = self.way[..leg].iter();
        links.map(|link| network.link(*link).length).sum()
    }
}

/// Seconds the doors take at a stop, and those each needs to get on and to get off.
const DOORS: f64 = 6.0;
const ON: f64 = 1.5;
const OFF: f64 = 1.0;

/// Seconds a bus stands at a stop.
#[must_use]
pub fn stands(on: usize, off: usize) -> f64 {
    DOORS + (ON * on as f64).max(OFF * off as f64)
}

/// The part of those in a bus who get off at a stop.
const LEAVES: f64 = 0.14;
/// Nobody goes to a stop earlier than so many seconds before his bus is due.
const EARLY: f64 = 300.0;
/// How far around a stop its people live and work.
const NEAR: f64 = 250.0;
/// How much later or earlier than on other days a bus comes into the district.
const JITTER: f64 = 45.0;

/// One bus on its way.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// Among the lines of the network.
    pub line: usize,
    /// The seconds after which it is at each stop if nobody else is on the road, and the seconds
    /// it stands there.
    pub calls: Vec<[f64; 2]>,
    /// The same to the end of its way.
    pub ends: f64,
    /// How many ride in it as it comes.
    pub aboard: usize,
}

/// Somebody who rides a bus.
#[derive(Clone, Debug, PartialEq)]
pub struct Rider {
    pub line: usize,
    /// The bus he means to take. He takes one before it that is late.
    pub run: usize,
    /// The stops where he gets on and off; none where he does so outside the district.
    pub on: Option<usize>,
    pub off: Option<usize>,
    /// The tick he is at the stop, or his bus comes to the edge.
    pub due: u64,
    /// Seconds he would wait and then ride if nobody else were on the road.
    pub waits: f64,
    pub rides: f64,
}

/// The buses of an hour, when each sets out, and all who ride them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Timetable {
    pub runs: Vec<Run>,
    pub due: Vec<u64>,
    pub riders: Vec<Rider>,
}

/// Seconds a line takes between its stops on empty roads: to each stop, and from the last one to
/// the end of its way.
fn legs(network: &Network, line: &Line) -> Vec<f64> {
    let limit = |link: LinkId| network.link(link).limit;
    let drive = Alone::new(network, Kind::Bus, &line.way, limit);
    let mut at = Kind::Bus.length();
    let mut speed = limit(line.way[0]).min(Kind::Bus.fastest());
    let mut legs = Vec::new();
    for stop in &line.stops {
        let to = drive.begins(stop.leg) + stop.at;
        legs.push(drive.halts(at, to.max(at), speed));
        (at, speed) = (to.max(at), 0.0);
    }
    legs.push(drive.seconds(at, drive.long(), speed));
    legs
}

/// Those who live and work around each stop, against the average of all stops.
fn around(network: &Network, lines: &[Line]) -> Vec<Vec<f64>> {
    let middles: Vec<(DVec2, f64)> = network
        .links()
        .iter()
        .filter(|link| link.homes + link.jobs > 0.0)
        .map(|link| {
            let middle = link.place(0, link.length / 2.0).0;
            (middle, link.homes + link.jobs)
        })
        .collect();
    let mut all: Vec<Vec<f64>> = lines
        .iter()
        .map(|line| {
            let stops = line.stops.iter();
            stops
                .map(|stop| {
                    let link = network.link(line.way[stop.leg]);
                    let share = stop.at / link.length.max(1.0);
                    let at = crate::geometry::along(&link.path, share * length(&link.path)).0;
                    let near = middles
                        .iter()
                        .filter(|(middle, _)| middle.distance(at) < NEAR);
                    near.map(|(_, people)| people).sum()
                })
                .collect()
        })
        .collect();
    let count = all.iter().map(Vec::len).sum::<usize>().max(1) as f64;
    let mean = (all.iter().flatten().sum::<f64>() / count).max(1.0);
    for people in all.iter_mut().flatten() {
        *people = (*people / mean).clamp(0.4, 2.0);
    }
    all
}

/// A number of people drawn by chance where `mean` come on the average.
fn some(scatter: &mut Scatter, mean: f64) -> usize {
    let (least, mut product, mut count) = (libm::exp(-mean), 1.0, 0);
    loop {
        product *= scatter.unit();
        if product <= least || count > 200 {
            return count;
        }
        count += 1;
    }
}

impl Timetable {
    /// The buses that come into the district in `span` seconds; `more` makes them come more often.
    pub fn new(network: &Network, hour: Hour, seed: u64, span: u64, more: f64) -> Self {
        let mut table = Self::default();
        let lines = &network.plain.lines;
        if lines.is_empty() || more <= 0.0 {
            return table;
        }
        let around = around(network, lines);
        let (_, town) = town(network);
        let hash = network.hash();
        for (index, line) in lines.iter().enumerate() {
            let Some(every) = line.every(hour) else {
                continue;
            };
            let every = every / more;
            // The timetable is the same every day, the bus is not always as punctual.
            let mut fixed = Scatter::new(hash ^ (index as u64) << 20, 4);
            let phase = fixed.unit() * every;
            let mut scatter = Scatter::new(seed ^ (hour as u64) << 40 ^ (index as u64) << 20, 13);
            let legs = legs(network, line);
            let (from, to) = (line.way[0], line.way[line.way.len() - 1]);
            let ahead = network.link(to).place(0, 0.0).0 - network.link(from).place(0, 0.0).0;
            let inward = ahead.normalize_or_zero().dot(town);
            // Into town in the morning, out of it in the evening.
            let tide = 1.0 + 2.0 * inward * hour.tide();
            let busy = [1.0, 0.6, 1.0][hour as usize];
            let ride = line.service.ride() * tide * busy;
            let mut count = 0;
            loop {
                let due = phase + f64::from(count) * every + scatter.between(-JITTER, JITTER);
                count += 1;
                if phase + f64::from(count - 1) * every >= span as f64 {
                    break;
                }
                let due = due.clamp(0.0, span as f64 - 1.0);
                table.run(
                    &mut scatter,
                    index,
                    line,
                    &legs,
                    &around[index],
                    due,
                    every,
                    ride,
                );
            }
        }
        table
    }

    #[allow(clippy::too_many_arguments)]
    fn run(
        &mut self,
        scatter: &mut Scatter,
        index: usize,
        line: &Line,
        legs: &[f64],
        around: &[f64],
        due: f64,
        every: f64,
        ride: f64,
    ) {
        let run = self.runs.len();
        let first = self.riders.len();
        let ticks = |seconds: f64| (seconds.max(0.0) * TICKS_PER_SECOND as f64) as u64;
        let come = line.riders.map_or(ride, |[aboard, _]| aboard);
        let aboard = some(scatter, come);
        let rider = |on, due| Rider {
            line: index,
            run,
            on,
            off: None,
            due: ticks(due),
            waits: 0.0,
            rides: 0.0,
        };
        self.riders.extend((0..aboard).map(|_| rider(None, due)));
        let mut inside: Vec<usize> = (first..self.riders.len()).collect();
        let mut calls = Vec::new();
        let mut at = 0.0;
        for (stop, around) in around.iter().enumerate() {
            at += legs[stop];
            let before = inside.len();
            let riders = &mut self.riders;
            inside.retain(|one| {
                let stays = scatter.unit() >= LEAVES;
                if !stays {
                    riders[*one].off = Some(stop);
                }
                stays
            });
            let mean = line.riders.map_or(LEAVES * ride * around, |[_, on]| on);
            let on = some(scatter, mean);
            for _ in 0..on {
                let early = scatter.unit() * every.min(EARLY);
                inside.push(self.riders.len());
                self.riders.push(rider(Some(stop), due + at - early));
            }
            let stands = stands(on, before + on - inside.len());
            calls.push([at, stands]);
            at += stands;
        }
        at += legs[legs.len() - 1];
        for rider in &mut self.riders[first..] {
            let on = rider.on.map_or(0.0, |stop| calls[stop][0]);
            let off = rider.off.map_or(at, |stop| calls[stop][0]);
            rider.waits = (due + on - rider.due as f64 / TICKS_PER_SECOND as f64).max(0.0);
            rider.rides = off - on;
        }
        self.due.push(ticks(due));
        self.runs.push(Run {
            line: index,
            calls,
            ends: at,
            aboard,
        });
    }
}
