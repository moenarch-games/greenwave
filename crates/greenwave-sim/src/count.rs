//! How many are expected to drive where on an average day, as somebody with a tally sheet would
//! have found: everybody takes the shortest way on empty roads. OpenStreetMap knows neither the
//! traffic nor the signals' programmes; the programmes a district is found with are made for these
//! counts, and the traffic is as much as the busiest signals can bear.

use std::collections::BTreeMap;

use crate::demand::{Hour, ends, suits};
use crate::network::{JunctionId, LinkId, Network, Way};
use crate::route::{Chart, empty};
use crate::signal::{CHANGE, lanes};
use crate::vehicle::Kind;

/// Cars an hour that one lane lets over a junction while it has green.
pub const DISCHARGE: f64 = 1_700.0;
/// Seconds of each green in which nobody goes yet, as the first have to see it and get going.
pub const BEGINS: f64 = 3.0;
/// The part of that the busiest signals get on the average day; at the peak it is half as much
/// again. Who has to get going first and who waits for a gap take the rest.
const USED: f64 = 0.45;
/// How many cars a bus counts for at a signal: it is as long as two and slower to get going.
const BUS: f64 = 2.0;
/// The busiest minutes of an hour against the whole of it.
const PEAK: f64 = 1.2;
/// Traffic against what the size of the roads suggests, at the least and at the most.
const TRAFFIC: std::ops::RangeInclusive<f64> = 0.2..=1.6;
/// Whence trips are followed at the most; of more, every second or third stands for its neighbours.
const ORIGINS: usize = 400;

/// The gap in seconds somebody who turns left needs between those who come towards him, and how
/// long after him the next one goes.
const GAP: f64 = 6.0;
const AFTER: f64 = 2.5;
/// Those who turn left without a gap when the light changes, an hour: one or two each time.
const LAST: f64 = 60.0;

/// Cars an hour into a movement.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Count {
    /// On each lane that leads there, and how many of these turn left.
    pub lane: f64,
    pub left: f64,
    /// On all lanes, those who do not turn left.
    pub others: f64,
}

/// What is expected at each junction, by its movements.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    pub movements: Vec<Vec<Count>>,
    /// The cars an hour from one link to another that these are made of.
    pairs: Pairs,
    /// The buses among them, as so many cars. They come by their timetable, however many drive.
    buses: Pairs,
}

/// Vehicles an hour from one link to another.
type Pairs = BTreeMap<(LinkId, LinkId), f64>;

/// The buses of an average day, as so many cars.
fn buses(network: &Network) -> Pairs {
    let mut pairs = Pairs::new();
    for line in &network.plain.lines {
        let hours = [Hour::Morning, Hour::Evening].into_iter();
        let hourly: f64 = hours
            .filter_map(|hour| line.every(hour))
            .map(|every| 3600.0 / every / 2.0)
            .sum();
        for step in line.way.windows(2) {
            *pairs.entry((step[0], step[1])).or_default() += BUS * hourly;
        }
    }
    pairs
}

impl Counts {
    #[must_use]
    pub fn new(network: &Network, chart: &Chart) -> Self {
        let cost: Vec<f64> = (0..network.links().len())
            .map(|link| empty(network, Kind::Car, link, network.link(link).limit))
            .collect();
        let mut pairs = Pairs::new();
        for hour in [Hour::Morning, Hour::Evening] {
            let (origins, targets) = ends(network, hour, false);
            let step = origins.len().div_ceil(ORIGINS).max(1);
            for (origin, weight) in origins.iter().step_by(step) {
                let drawn: Vec<(LinkId, f64)> = targets
                    .iter()
                    .map(|(target, weight)| (target.link, weight * suits(origin, target)))
                    .collect();
                let all: f64 = drawn.iter().map(|(_, weight)| weight).sum();
                if all <= 0.0 {
                    continue;
                }
                let (order, before) = chart.tree(Kind::Car, origin.link, &cost);
                let mut going = vec![0.0; network.links().len()];
                for (target, drawn) in drawn {
                    going[target] += weight * step as f64 / 2.0 * drawn / all;
                }
                // From the far ends back to where they set out.
                for link in order.into_iter().rev() {
                    let from = before[link];
                    if from != usize::MAX && going[link] > 0.0 {
                        *pairs.entry((from, link)).or_default() += going[link];
                        going[from] += going[link];
                    }
                }
            }
        }
        Self::between(network, pairs, buses(network))
    }

    /// The counts if so many an hour go from one link to another, by the shortest way.
    #[must_use]
    pub fn expected(network: &Network, chart: &Chart, trips: &Pairs) -> Self {
        let cost: Vec<f64> = (0..network.links().len())
            .map(|link| empty(network, Kind::Car, link, network.link(link).limit))
            .collect();
        let mut pairs = Pairs::new();
        for ((from, to), hourly) in trips {
            if let Some((way, _)) = chart.way(Kind::Car, *from, *to, &cost) {
                for step in way.windows(2) {
                    *pairs.entry((step[0], step[1])).or_default() += hourly;
                }
            }
        }
        Self::between(network, pairs, buses(network))
    }

    /// The counts of an hour that was played: who came to each junction, and which way they wanted
    /// to go. `came` is by turn, as [`crate::measure::Strain::came`].
    #[must_use]
    pub fn seen(network: &Network, came: &[u32], span: u64) -> Self {
        let mut pairs = Pairs::new();
        for (turn, came) in network.turns.iter().zip(came) {
            let hourly = f64::from(*came) * 3600.0 / span as f64 * PEAK;
            *pairs.entry((turn.from, turn.to)).or_default() += hourly;
        }
        // Whoever counted at the line counted the buses too.
        Self::between(network, pairs, Pairs::new())
    }

    /// The counts by movement of those who go from one link to another.
    fn between(network: &Network, pairs: Pairs, buses: Pairs) -> Self {
        let movements = (0..network.junctions.len())
            .map(|junction| {
                let place = &network.junctions[junction];
                (0..place.movements.len())
                    .map(|index| {
                        let movement = &place.movements[index];
                        let mut to: Vec<(LinkId, bool)> = movement
                            .turns
                            .iter()
                            .map(|turn| &network.turns[*turn])
                            .filter(|turn| turn.for_cars())
                            .map(|turn| (turn.to, turn.way >= Way::Left))
                            .collect();
                        to.sort_unstable();
                        to.dedup();
                        // In a lane of their own buses take no green from the cars.
                        let has_own = network.link(movement.from).bus_lanes().next().is_some();
                        let of = |lefts: bool| -> f64 {
                            to.iter()
                                .filter(|(_, is_left)| *is_left == lefts)
                                .map(|(to, _)| {
                                    let cars = pairs.get(&(movement.from, *to));
                                    let buses = buses.get(&(movement.from, *to));
                                    let buses = buses.filter(|_| !has_own);
                                    cars.unwrap_or(&0.0) + buses.unwrap_or(&0.0)
                                })
                                .sum()
                        };
                        let lanes = lanes(network, junction, index).max(1) as f64;
                        Count {
                            lane: (of(true) + of(false)) / lanes,
                            left: of(true) / lanes,
                            others: of(false),
                        }
                    })
                    .collect()
            })
            .collect();
        Self {
            movements,
            pairs,
            buses,
        }
    }

    /// The same traffic where the roads are marked in another way.
    #[must_use]
    pub fn on(&self, network: &Network) -> Self {
        Self::between(network, self.pairs.clone(), self.buses.clone())
    }

    /// Cars an hour that one lane would let through in the time each phase needs for those who
    /// have green in it.
    #[must_use]
    pub fn needs(&self, network: &Network, junction: JunctionId, phases: &[u64]) -> Vec<f64> {
        let place = &network.junctions[junction];
        let counts = &self.movements[junction];
        let in_phase = |phase: u64, index: usize| phase & (1 << index) != 0;
        let need = |phase: u64, index: usize| {
            let count = counts[index];
            // Those who come towards the ones who turn left, while they have green.
            let turns = &place.movements[index].turns;
            let lefts = turns.iter().map(|turn| &network.turns[*turn]);
            let mut towards: Vec<usize> = lefts
                .filter(|turn| turn.way >= Way::Left && turn.for_cars())
                .flat_map(|turn| &turn.conflicts)
                .map(|conflict| network.turns[conflict.with].movement)
                .filter(|other| {
                    in_phase(phase, *other)
                        && place.movements[*other].from != place.movements[index].from
                })
                .collect();
            towards.sort_unstable();
            towards.dedup();
            let come: f64 = towards.iter().map(|other| counts[*other].others).sum();
            let come = come * phases.len() as f64 / 3600.0;
            if come <= 0.0 {
                return count.lane;
            }
            let through = 3600.0 * come * libm::exp(-come * GAP) / (1.0 - libm::exp(-come * AFTER));
            let wait = (count.left - LAST).max(0.0);
            count.lane + wait * (DISCHARGE / through.max(20.0) - 1.0).max(0.0)
        };
        let where_from = |index: usize| {
            (0..phases.len())
                .filter(|phase| in_phase(phases[*phase], index))
                .collect::<Vec<_>>()
        };
        let mut needs = vec![0.0_f64; phases.len()];
        for index in 0..counts.len() {
            if let [phase] = where_from(index)[..] {
                needs[phase] = needs[phase].max(need(phases[phase], index));
            }
        }
        // Whoever goes in several phases needs only what these leave open.
        for index in 0..counts.len() {
            let among = where_from(index);
            if among.len() > 1 {
                let least = among
                    .iter()
                    .map(|phase| need(phases[*phase], index))
                    .fold(f64::MAX, f64::min);
                let given: f64 = among.iter().map(|phase| needs[*phase]).sum();
                needs[among[0]] += (least - given).max(0.0);
            }
        }
        needs
    }

    /// What part of what signals with these phases can let through is expected to come.
    #[must_use]
    pub fn load(&self, network: &Network, junction: JunctionId, phases: &[u64], cycle: u32) -> f64 {
        let cycle = f64::from(cycle.max(1));
        let open = cycle - f64::from(CHANGE) * phases.len() as f64;
        let needs = self.needs(network, junction, phases);
        needs.iter().sum::<f64>() / DISCHARGE * cycle / open.max(1.0)
    }

    /// The counts if `traffic` times as many drive; the buses are the same.
    #[must_use]
    pub fn scaled(&self, network: &Network, traffic: f64) -> Self {
        let mut pairs = self.pairs.clone();
        pairs.values_mut().for_each(|cars| *cars *= traffic);
        Self::between(network, pairs, self.buses.clone())
    }

    /// Traffic against what the size of the roads suggests, so that the busiest signals can just
    /// bear it with the buses that come. For each junction with signals `choices` has the phases these might have.
    #[must_use]
    pub fn traffic(
        &self,
        network: &Network,
        choices: &[(JunctionId, Vec<Vec<u64>>)],
        cycle: u32,
    ) -> f64 {
        if choices.is_empty() {
            return 1.0;
        }
        let is_borne = |traffic: f64| {
            let counts = self.scaled(network, traffic);
            choices.iter().all(|(junction, layouts)| {
                layouts
                    .iter()
                    .any(|phases| counts.load(network, *junction, phases, cycle) <= USED)
            })
        };
        let (mut low, mut high) = (*TRAFFIC.start(), *TRAFFIC.end());
        if is_borne(high) {
            return high;
        }
        for _ in 0..12 {
            let middle = (low + high) / 2.0;
            if is_borne(middle) {
                low = middle;
            } else {
                high = middle;
            }
        }
        low
    }
}
