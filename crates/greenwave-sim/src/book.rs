//! What a junction carries by the textbook: the base figures and formulas of the American Highway
//! Capacity Manual (HCM 2010), with its chapters on signals and on junctions where the side road gives
//! way. The German HBS reckons in the same way. Nothing here decides anything in the game: tools and
//! tests hold the simulation against it.

use std::collections::{BTreeMap, BTreeSet};

use crate::network::{JunctionId, LinkId, Network, Way};
use crate::plan::yields;

/// Cars an hour of green that one lane lets go straight on, and the seconds the first of them lose.
pub const SATURATION: f64 = 1_900.0;
pub const LOST: f64 = 2.0;
/// The gap in seconds one who turns left at a signal accepts before him who comes towards him, and
/// how long after him the next one goes.
const LEFT_AT_GREEN: Gap = Gap {
    critical: 4.5,
    follow: 2.5,
};
/// Those who still turn left as the light changes, each time.
const LAST: f64 = 2.0;
/// Seconds each loses at signs by slowing down, however few come.
const SLOWS: f64 = 5.0;
/// The part of an hour the busiest traffic lasts for.
const PEAK: f64 = 0.25;

/// The headway between two who go first in which one who gives way goes between them, and that at which
/// the next one follows him in a long gap; both in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    pub critical: f64,
    pub follow: f64,
}

/// The base figures for cars that go `way`: from the main road itself, where only turning left
/// gives way, or from the side road over a main road with so many lanes in a direction.
#[must_use]
pub fn gap(is_main: bool, way: Way, lanes: usize) -> Gap {
    let is_wide = lanes > 1;
    let (critical, follow) = match (is_main, way) {
        (true, _) => (4.1, 2.2),
        (_, Way::Right) => (if is_wide { 6.9 } else { 6.2 }, 3.3),
        (_, Way::Through) => (6.5, 4.0),
        _ => (if is_wide { 7.5 } else { 7.1 }, 3.5),
    };
    Gap { critical, follow }
}

impl Gap {
    /// Cars an hour that get through gaps in `flow` vehicles an hour, if there is always one waiting.
    #[must_use]
    pub fn carries(self, flow: f64) -> f64 {
        if flow < 1.0 {
            return 3600.0 / self.follow;
        }
        let a_second = flow / 3600.0;
        flow * libm::exp(-a_second * self.critical) / (1.0 - libm::exp(-a_second * self.follow))
    }
}

/// Cars an hour that turn left from a lane of their own while `towards` cars an hour come the other way
/// in each of `lanes`, with `green` of `cycle` seconds for both.
#[must_use]
pub fn left_at_green(towards: f64, lanes: usize, green: f64, cycle: f64) -> f64 {
    let a_lane = towards / lanes as f64;
    // First those have to go who queued in the red.
    let queue = a_lane * (cycle - green + LOST) / (SATURATION - a_lane).max(1.0);
    let open = (green - LOST - queue).max(0.0);
    (open * LEFT_AT_GREEN.carries(towards) / 3600.0 + LAST) * 3600.0 / cycle
}

/// What part of [`SATURATION`] a lane of cars that turn right lets go while `walkers` an hour cross the
/// road they turn into, with the same green.
#[must_use]
pub fn right_past_walkers(walkers: f64, green: f64, cycle: f64) -> f64 {
    let in_green = (walkers * cycle / green).min(5_000.0);
    let taken = if in_green <= 1_000.0 {
        in_green / 2_000.0
    } else {
        0.4 + in_green / 10_000.0
    };
    0.85 * (1.0 - taken)
}

/// Seconds each of `cars` an hour waits at a sign that lets `most` through.
#[must_use]
pub fn waits_at_sign(cars: f64, most: f64) -> f64 {
    let most = most.max(1.0);
    3600.0 / most + overflow(cars / most, 8.0 / (most * PEAK)) + SLOWS
}

/// The same at a signal with fixed times, whose neighbours are not timed to it.
#[must_use]
pub fn waits_at_signal(cars: f64, saturation: f64, green: f64, cycle: f64) -> f64 {
    let share = green / cycle;
    let most = (saturation * share).max(1.0);
    let load = cars / most;
    let red = 0.5 * cycle * (1.0 - share) * (1.0 - share) / (1.0 - load.min(1.0) * share);
    red + overflow(load, 4.0 / (most * PEAK))
}

/// Seconds waited because more come at some moments than at others, and for all that are too many.
fn overflow(load: f64, noise: f64) -> f64 {
    let over = load - 1.0;
    900.0 * PEAK * (over + (over * over + noise * load).sqrt())
}

/// Vehicles an hour from one link to another.
pub type Flows = BTreeMap<(LinkId, LinkId), f64>;

/// What a junction would do with only signs, by the book.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Signed {
    /// Vehicles an hour that come to it.
    pub cars: f64,
    /// What part of what it can let through comes to the fullest lane that gives way; more than one is
    /// more than it can bear.
    pub load: f64,
    /// Seconds each of all waits there.
    pub waits: f64,
}

/// What `flows` do at a junction where `major` goes first and all others give way: the manual's
/// procedure, movement by movement. Who has to give way himself takes gaps from those who wait for him.
#[must_use]
pub fn signed(
    network: &Network,
    junction: JunctionId,
    major: &BTreeSet<LinkId>,
    flows: &Flows,
) -> Signed {
    let control = crate::network::Control::Priority {
        major: major.clone(),
        halt: false,
    };
    let place = &network.junctions[junction];
    let turns: Vec<usize> = place
        .turns
        .iter()
        .copied()
        .filter(|turn| network.turns[*turn].for_cars())
        .collect();
    // Each lane that leads there takes its part.
    let mut flow: BTreeMap<usize, f64> = BTreeMap::new();
    for turn in &turns {
        let one = &network.turns[*turn];
        let same = turns.iter().map(|other| &network.turns[*other]);
        let same = same.filter(|other| (other.from, other.to) == (one.from, one.to));
        let all = flows.get(&(one.from, one.to)).unwrap_or(&0.0);
        flow.insert(*turn, all / same.count().max(1) as f64);
    }
    let waits_for = |turn: usize| -> BTreeSet<usize> {
        let one = &network.turns[turn];
        let conflicts = one.conflicts.iter().map(|conflict| conflict.with);
        conflicts
            .filter(|other| {
                let other = &network.turns[*other];
                other.for_cars() && other.from != one.from && yields(network, &control, one, other)
            })
            .collect()
    };
    let before: BTreeMap<usize, BTreeSet<usize>> =
        turns.iter().map(|turn| (*turn, waits_for(*turn))).collect();
    let mut most: BTreeMap<usize, f64> = BTreeMap::new();
    // By rank: whoever waits for nobody, then those who wait for these, and so on.
    for _ in 0..4 {
        for turn in &turns {
            let one = &network.turns[*turn];
            let others = &before[turn];
            if others.is_empty() {
                most.insert(*turn, SATURATION);
                continue;
            }
            let is_main = major.contains(&one.from);
            let lanes = major
                .iter()
                .map(|link| network.link(*link).car_lanes().count())
                .max()
                .unwrap_or(1);
            let (mut against, mut free) = (0.0, 1.0);
            for other in others {
                let cars = flow[other];
                let gives_way = !before[other].is_empty();
                // One who turns left from the main road keeps the side road waiting twice.
                let weighs = if gives_way && major.contains(&network.turns[*other].from) {
                    2.0
                } else {
                    1.0
                };
                against += weighs * cars;
                if gives_way {
                    let own = most.get(other).copied().unwrap_or(SATURATION);
                    free *= (1.0 - cars / own.max(1.0)).max(0.0);
                }
            }
            most.insert(
                *turn,
                (gap(is_main, one.way, lanes).carries(against) * free).max(1.0),
            );
        }
    }
    let mut lanes: BTreeMap<(LinkId, usize), [f64; 2]> = BTreeMap::new();
    for turn in &turns {
        let one = &network.turns[*turn];
        let lane = lanes.entry((one.from, one.from_lane)).or_default();
        lane[0] += flow[turn];
        lane[1] += flow[turn] / most[turn];
    }
    let mut all = Signed::default();
    let mut waited = 0.0;
    for ((from, lane), [cars, load]) in lanes {
        all.cars += cars;
        let gives_way = turns.iter().any(|turn| {
            let one = &network.turns[*turn];
            (one.from, one.from_lane) == (from, lane)
                && !before[turn].is_empty()
                && flow[turn] > 0.0
        });
        if gives_way && cars > 0.0 {
            all.load = all.load.max(load);
            waited += cars * waits_at_sign(cars, cars / load.max(1e-6));
        }
    }
    all.waits = waited / all.cars.max(1.0);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_formulas_give_the_figures_of_the_manual() {
        let through = gap(false, Way::Through, 1);
        // On an empty main road the side road goes as quickly as one follows the other.
        assert!((through.carries(0.0) - 900.0).abs() < 1e-9);
        assert!((through.carries(0.5) - through.carries(1.0)).abs() < 5.0);
        assert!((through.carries(600.0) - 417.0).abs() < 1.0);
        assert!(gap(true, Way::Left, 1).carries(600.0) > 2.0 * through.carries(600.0));
        // Nobody comes: green less what the first lose, and two more as it ends.
        let left = left_at_green(0.0, 1, 42.0, 80.0);
        assert!((left - (40.0 / 2.5 + 2.0) * 45.0).abs() < 1e-6, "{left}");
        assert!(left_at_green(900.0, 1, 40.0, 80.0) < 200.0);
    }

    #[test]
    fn whoever_waits_for_more_than_there_is_room_for_waits_long() {
        assert!(waits_at_sign(10.0, 900.0) < 10.0);
        assert!(waits_at_sign(500.0, 400.0) > 100.0);
        let signal = waits_at_signal(200.0, SATURATION, 40.0, 80.0);
        assert!((10.0..14.0).contains(&signal), "{signal}");
    }
}
