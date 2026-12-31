//! Test junctions: one crossing drawn for one question, with as many on the roads as the question asks
//! for. What comes out is counted from outside, as somebody with a watch at the kerb would, and is
//! held against [`crate::book`].

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::Arc;

use crate::demand::{Demand, Hour};
use crate::hash::Scatter;
use crate::network::{LinkId, Way};
use crate::plan::{District, Plan};
use crate::signal::Light;
use crate::sketch::Sketch;
use crate::vehicle::{Place, TICKS_PER_SECOND};
use crate::world::World;

/// Seconds until the queue stands and is counted, and until the end.
const WARM: u64 = 300;
const END: u64 = 2_700;
/// Cars an hour from whom a queue is never without somebody.
const MANY: f64 = 1_800.0;
/// The arms: west, east, south and north. Cars that are watched come from the south, or, if they are on
/// the main road, from the west.
const ARMS: [&str; 4] = ["[-600,0]", "[600,0]", "[0,-600]", "[0,600]"];

/// Who goes first at the crossing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    /// The main road, west to east.
    Main,
    /// Whoever comes from the right.
    Right,
    /// Signals with so many seconds of green for each road, five between them.
    Green(u32, u32),
}

/// A crossing at which an endless queue wants to go one way.
#[derive(Clone, Copy, Debug)]
pub struct Yard {
    pub rule: Rule,
    /// Lanes in each direction of the main road.
    pub lanes: usize,
    /// Whether the queue is on the main road, and where it wants to go.
    pub is_main: bool,
    pub way: Way,
    /// Cars an hour in each direction on the main road that go straight on: from the west, where the
    /// queue is not, and from the east.
    pub flow: [f64; 2],
    /// Bicycles an hour in each direction on the main road, on the lane they share.
    pub bicycles: f64,
    /// People an hour who walk along the main road and cross the side road, half of them each way.
    pub walkers: f64,
}

/// What was counted.
#[derive(Clone, Debug, Default)]
pub struct Tally {
    /// Cars of the queue that got over the junction, an hour.
    pub out: f64,
    /// Cars an hour of those who go first, and the seconds each of them lost.
    pub first: f64,
    pub lost: f64,
    /// At signals: seconds from the beginning of green until each of the queue is over the line, on
    /// the average of all greens.
    pub leaves: Vec<f64>,
}

impl Yard {
    /// A queue on the side road before a main road with `flow` cars an hour in both directions together.
    #[must_use]
    pub fn side(way: Way, lanes: usize, flow: f64) -> Self {
        Self {
            rule: Rule::Main,
            lanes,
            is_main: false,
            way,
            flow: [flow / 2.0; 2],
            bicycles: 0.0,
            walkers: 0.0,
        }
    }

    /// A queue on the main road that wants to turn left, against `flow` cars an hour.
    #[must_use]
    pub fn left(lanes: usize, flow: f64) -> Self {
        Self {
            is_main: true,
            flow: [0.0, flow],
            ..Self::side(Way::Left, lanes, 0.0)
        }
    }

    /// Cars an hour in whose way the queue is, as the book counts them.
    #[must_use]
    pub fn against(&self) -> f64 {
        let [west, east] = self.flow;
        let lanes = self.lanes as f64;
        match (self.is_main, self.way) {
            (true, _) => east,
            // From the south, into the lane at the kerb of those who come from the west.
            (_, Way::Right) => west / lanes,
            (_, Way::Through) => west + east,
            _ => west + east / lanes,
        }
    }

    /// From which arm the queue comes, and to which it goes.
    fn ends(&self) -> [usize; 2] {
        match (self.is_main, self.way) {
            (false, Way::Right) => [2, 1],
            (false, Way::Through) => [2, 3],
            (false, _) => [2, 0],
            (true, Way::Right) => [0, 2],
            (true, Way::Through) => [0, 1],
            (true, _) => [0, 3],
        }
    }

    fn sketch(&self) -> Sketch {
        let [from, to] = self.ends();
        let mut streams = format!(r#"{{"from":{},"to":{},"cars":{MANY}}}"#, from + 1, to + 1);
        let ways = [[1, 2], [2, 1]];
        for (index, ([from, to], cars)) in ways.iter().zip(self.flow).enumerate() {
            if (cars > 0.0 || self.bicycles > 0.0) && !(self.is_main && index == 0) {
                let bicycles = self.bicycles;
                write!(
                    streams,
                    r#",{{"from":{from},"to":{to},"cars":{cars},"bicycles":{bicycles}}}"#
                )
                .expect("a text takes everything");
            }
        }
        let rule = match self.rule {
            Rule::Main => r#""signs":[{"at":0,"first":["Main"]}],"#.to_owned(),
            Rule::Right => String::new(),
            Rule::Green(main, side) => {
                format!(r#""signals":[{{"at":0,"layout":"Facing","greens":[{main},{side}]}}],"#)
            }
        };
        let walkers = if self.walkers > 0.0 {
            let people = self.walkers / 2.0;
            format!(r#""walkers":[{{"from":1,"to":2,"people":{people}}}],"#)
        } else {
            String::new()
        };
        let (arms, lanes) = (ARMS.join(","), self.lanes);
        let text = format!(
            r#"{{"name":"yard","junctions":[[0,0],{arms}],{rule}{walkers}
            "roads":[
            {{"name":"Main","class":"Primary","limit":50,"lanes":[{lanes},{lanes}],"walking":true,"along":[1,0,2]}},
            {{"name":"Side","class":"Tertiary","limit":50,"lanes":[1,1],"walking":true,"along":[3,0,4]}}],
            "streams":[{streams}]}}"#
        );
        serde_json::from_str(&text).expect("a sketch")
    }

    /// Plays three quarters of an hour and counts.
    ///
    /// # Panics
    ///
    /// If the crossing cannot be drawn like this.
    #[must_use]
    pub fn watch(&self, seed: u64) -> Tally {
        let place = self.sketch();
        let district: Arc<District> = Arc::new(place.open().expect("a crossing"));
        let network = &district.network;
        let mut demand = Demand::streams(&district, &place, Hour::Midday, [END, END], seed);
        let gate = |arm: usize| {
            let gates = &network.plain.gates;
            gates.iter().find(|gate| gate.junction == arm + 1)
        };
        let [from, to] = self.ends();
        let from: LinkId = gate(from).and_then(|gate| gate.into).expect("an arm");
        let to: LinkId = gate(to).and_then(|gate| gate.out).expect("an arm");
        let is_queue = |trip: usize, demand: &Demand| {
            let trip = &demand.trips[trip];
            (trip.from, trip.to) == (from, to) && !trip.kind.is_bicycle()
        };
        // The others come by chance alone, whenever the one before came: that is what the book reckons with.
        let mut scatter = Scatter::new(seed, 77);
        for index in 0..demand.trips.len() {
            if !is_queue(index, &demand) {
                let due = scatter.unit() * (END * TICKS_PER_SECOND) as f64;
                demand.trips[index].due = due as u64;
            }
        }
        demand
            .trips
            .sort_by_key(|trip| (trip.due, trip.kind, trip.from, trip.to));
        let demand = Arc::new(demand);
        let turn = network
            .turns
            .iter()
            .position(|turn| turn.from == from && turn.to == to && turn.for_cars())
            .expect("a turn");
        let mut world = World::new(Arc::clone(&district), Arc::clone(&demand), Plan::default());
        let mut tally = Tally::default();
        // By signal: when the green began and who has left since.
        let (mut since, mut left) = (None, 0);
        let mut on_road: BTreeMap<usize, ()> = BTreeMap::new();
        let mut sums: Vec<[f64; 2]> = Vec::new();
        let (mut out, warm) = (0_u32, WARM * TICKS_PER_SECOND);
        while !world.is_over() {
            let was = world.light(turn);
            world.tick();
            let is = world.light(turn);
            if is == Some(Light::Green) && was != is && world.tick > warm {
                (since, left) = (Some(world.tick - 1), 0);
            }
            if is == Some(Light::Red) {
                since = None;
            }
            for me in world.vehicles.iter().flatten() {
                if !is_queue(me.trip, &demand) {
                    continue;
                }
                let is_before = me.leg == 0 && matches!(me.place, Place::Link(..));
                if is_before {
                    on_road.insert(me.trip, ());
                } else if on_road.remove(&me.trip).is_some() && world.tick > warm {
                    out += 1;
                    if let Some(since) = since {
                        if sums.len() <= left {
                            sums.push([0.0; 2]);
                        }
                        // It went over the line some time within the tick.
                        let gone = match me.place {
                            Place::Turn(_) => me.at / me.speed.max(0.1),
                            Place::Link(..) => 0.0,
                        };
                        let ticks = (world.tick - since) as f64 / TICKS_PER_SECOND as f64;
                        sums[left][0] += ticks - gone;
                        sums[left][1] += 1.0;
                        left += 1;
                    }
                }
            }
        }
        let hours = (END - WARM) as f64 / 3600.0;
        tally.out = f64::from(out) / hours;
        let most = sums.first().map_or(0.0, |first| first[1]);
        // As far as nearly every green got.
        let often = sums.iter().take_while(|sum| sum[1] > 0.8 * most);
        tally.leaves = often.map(|[sum, count]| sum / count).collect();
        let (mut first, mut lost) = (0.0_f64, 0.0);
        for (index, trip) in demand.trips.iter().enumerate() {
            if is_queue(index, &demand) || trip.kind.is_bicycle() || trip.due < warm {
                continue;
            }
            if let Some(ended) = world.courses[index].ended {
                first += 1.0;
                lost += (ended - trip.due) as f64 / TICKS_PER_SECOND as f64 - trip.empty;
            }
        }
        tally.first = first / hours;
        tally.lost = lost / first.max(1.0);
        tally
    }

    /// Cars of the queue an hour, on the average of so many days.
    #[must_use]
    pub fn carries(&self, days: u64) -> f64 {
        (1..=days).map(|seed| self.watch(seed).out).sum::<f64>() / days as f64
    }
}

impl Tally {
    /// Cars an hour of green that follow each other once the queue is moving, from the fifth on, and the
    /// seconds the four before them lost.
    #[must_use]
    pub fn saturation(&self) -> Option<[f64; 2]> {
        let last = self.leaves.len();
        if last < 8 {
            return None;
        }
        let headway = (self.leaves[last - 1] - self.leaves[3]) / (last - 4) as f64;
        Some([3600.0 / headway, self.leaves[3] - 4.0 * headway])
    }
}
