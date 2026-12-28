//! How many are expected to drive where on an average day, as somebody with a tally sheet would
//! have found: everybody takes the shortest way on empty roads. OpenStreetMap knows neither the
//! traffic nor the signals' programmes; the programmes a district is found with are made for these
//! counts, and the traffic is as much as the busiest signals can bear.

use std::collections::BTreeMap;

use crate::demand::{Hour, ends, suits};
use crate::network::{Control, JunctionId, LinkId, Network};
use crate::route::{Chart, empty};
use crate::signal::{CHANGE, Programme, lanes};
use crate::vehicle::Kind;

/// Cars an hour that one lane lets over a junction while it has green.
const DISCHARGE: f64 = 1_700.0;
/// The part of that the busiest signals get on the average day; at the peak it is half as much again.
const USED: f64 = 0.6;
/// Traffic against what the size of the roads suggests, at the least and at the most.
const TRAFFIC: std::ops::RangeInclusive<f64> = 0.2..=1.6;
/// Whence trips are followed at the most; of more, every second or third stands for its neighbours.
const ORIGINS: usize = 400;

/// Cars an hour on each lane into each movement of each junction.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    pub movements: Vec<Vec<f64>>,
}

impl Counts {
    #[must_use]
    pub fn new(network: &Network, chart: &Chart) -> Self {
        let cost: Vec<f64> = (0..network.links().len())
            .map(|link| empty(network, Kind::Car, link, network.link(link).limit))
            .collect();
        let mut pairs: BTreeMap<(LinkId, LinkId), f64> = BTreeMap::new();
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
        let movements = (0..network.junctions.len())
            .map(|junction| {
                let place = &network.junctions[junction];
                (0..place.movements.len())
                    .map(|index| {
                        let movement = &place.movements[index];
                        let mut to: Vec<LinkId> = movement
                            .turns
                            .iter()
                            .map(|turn| &network.turns[*turn])
                            .filter(|turn| !turn.cycles)
                            .map(|turn| turn.to)
                            .collect();
                        to.sort_unstable();
                        to.dedup();
                        let all: f64 = to
                            .iter()
                            .filter_map(|to| pairs.get(&(movement.from, *to)))
                            .sum();
                        all / lanes(network, junction, index).max(1) as f64
                    })
                    .collect()
            })
            .collect();
        Self { movements }
    }

    /// The most cars an hour on a lane that has green in each of the phases.
    #[must_use]
    pub fn phases(&self, junction: JunctionId, phases: &[u64]) -> Vec<f64> {
        let counts = &self.movements[junction];
        phases
            .iter()
            .map(|green| {
                (0..counts.len())
                    .filter(|index| green & (1 << index) != 0)
                    .fold(0.0, |most: f64, index| most.max(counts[index]))
            })
            .collect()
    }

    /// What part of what its signals can let through a junction is expected to get.
    #[must_use]
    pub fn load(&self, junction: JunctionId, programme: &Programme) -> f64 {
        let greens: Vec<u64> = programme.phases.iter().map(|phase| phase.green).collect();
        let cycle = f64::from(programme.cycle().max(1));
        let open = cycle - f64::from(CHANGE) * greens.len() as f64;
        self.phases(junction, &greens).iter().sum::<f64>() / DISCHARGE * cycle / open.max(1.0)
    }

    /// Traffic against what the size of the roads suggests, so that the busiest of these signals
    /// can just bear it.
    #[must_use]
    pub fn traffic(&self, controls: &[Control]) -> f64 {
        let loads = controls
            .iter()
            .enumerate()
            .filter_map(|(junction, control)| match control {
                Control::Signals(programme) => Some(self.load(junction, programme)),
                _ => None,
            });
        let most = loads.fold(0.0, f64::max);
        if most <= 0.0 {
            return 1.0;
        }
        (USED / most).clamp(*TRAFFIC.start(), *TRAFFIC.end())
    }
}
