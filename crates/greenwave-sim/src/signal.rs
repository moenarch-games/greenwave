//! Signal programmes: which movements have green together, for how long, and when the cycle begins
//! against the neighbours'.

use serde::{Deserialize, Serialize};

use crate::count::{BEGINS, Counts, DISCHARGE};
use crate::geometry::{bend, heading};
use crate::network::{JunctionId, Network, Way};

/// Seconds a movement shows amber after its green.
pub const AMBER: u32 = 3;
/// Seconds everything is red after that, so that the junction clears.
pub const CLEAR: u32 = 2;
/// Seconds from one phase's green to the next one's.
pub const CHANGE: u32 = AMBER + CLEAR;
/// The shortest and the longest green of a phase.
pub const GREEN: std::ops::RangeInclusive<u32> = 5..=90;
/// The shortest and the longest cycle.
pub const CYCLE: std::ops::RangeInclusive<u32> = 25..=150;

/// Beyond this a longer cycle only lets the queues grow.
const LONGEST_WORKED_OUT: u32 = 120;
/// What a lane lets through where lorries, bicycles and those who turn are among the cars, against
/// cars alone.
const MIXED: f64 = 0.85;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Phase {
    /// The movements that have green, one bit each.
    pub green: u64,
    pub seconds: u32,
}

/// What decides when a phase ends and which is next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Runs {
    /// The clock: each phase in its turn, as long as it is set.
    #[default]
    Fixed,
    /// Whoever is there: green stays while vehicles come, no longer than it is set where somebody
    /// else waits, and a phase nobody waits for is left out.
    Answers,
    /// The queues: the phase with most vehicles before it and fewest behind it goes next.
    Pressure,
}

impl Runs {
    pub const ALL: [Self; 3] = [Self::Fixed, Self::Answers, Self::Pressure];
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Programme {
    pub phases: Vec<Phase>,
    /// Seconds after the full cycle at which the first phase begins, where the clock decides.
    pub offset: u32,
    #[serde(default)]
    pub runs: Runs,
    /// Whether it knows of the buses that come, and has green for them where it can.
    #[serde(default)]
    pub buses: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Green,
    Amber,
    Red,
}

/// How a junction's movements are put together into phases.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Layout {
    /// Those who face each other go together; whoever turns left waits for a gap.
    Facing,
    /// The same, but turning left has a phase of its own where it has a lane of its own.
    LeftApart,
    /// Each road alone.
    OneByOne,
}

impl Layout {
    pub const ALL: [Self; 3] = [Self::Facing, Self::LeftApart, Self::OneByOne];

    /// The phases' movements at `junction`, the busiest road's first.
    #[must_use]
    pub fn phases(self, network: &Network, junction: JunctionId) -> Vec<u64> {
        let place = &network.junctions[junction];
        let pairs = facing(network, junction);
        let bits = |wanted: &dyn Fn(usize) -> bool| {
            (0..place.movements.len())
                .filter(|index| wanted(*index))
                .fold(0_u64, |bits, index| bits | 1 << index)
        };
        let mut phases = Vec::new();
        for pair in &pairs {
            let of = |index: usize| pair.contains(&place.movements[index].from);
            let left = |index: usize| place.movements[index].left;
            match self {
                Self::Facing => phases.push(bits(&of)),
                Self::LeftApart => {
                    phases.push(bits(&|index| of(index) && !left(index)));
                    phases.push(bits(&|index| of(index) && left(index)));
                }
                Self::OneByOne => {
                    for link in pair {
                        phases.push(bits(&|index| place.movements[index].from == *link));
                    }
                }
            }
        }
        phases.retain(|bits| *bits != 0);
        // Whoever is in nobody's way goes along.
        for phase in &mut phases {
            for index in 0..place.movements.len() {
                let is_free = (0..place.movements.len())
                    .filter(|other| *phase & (1 << other) != 0)
                    .all(|other| !meet(network, junction, index, other));
                if is_free {
                    *phase |= 1 << index;
                }
            }
        }
        // A phase in which nobody goes who does not go in another as well is not needed.
        let mut index = 0;
        while index < phases.len() {
            let within = |other: usize| phases[index] & !phases[other] == 0;
            if (0..phases.len()).any(|other| other != index && within(other)) {
                phases.remove(index);
            } else {
                index += 1;
            }
        }
        phases
    }
}

/// Whether the paths of two movements from different roads meet anywhere.
fn meet(network: &Network, junction: JunctionId, a: usize, b: usize) -> bool {
    let movements = &network.junctions[junction].movements;
    movements[a].from != movements[b].from
        && movements[a].turns.iter().any(|turn| {
            let conflicts = &network.turns[*turn].conflicts;
            conflicts
                .iter()
                .any(|conflict| network.turns[conflict.with].movement == b)
        })
}

/// The roads that lead to a junction, in pairs of those that face each other; the busiest first.
fn facing(network: &Network, junction: JunctionId) -> Vec<Vec<usize>> {
    let place = &network.junctions[junction];
    let mut left: Vec<usize> = place
        .arriving
        .iter()
        .copied()
        .filter(|link| {
            place
                .movements
                .iter()
                .any(|movement| movement.from == *link)
        })
        .collect();
    left.sort_by_key(|link| (network.link(*link).class, *link));
    let mut pairs = Vec::new();
    while !left.is_empty() {
        let first = left.remove(0);
        let out = heading(&network.link(first).path, true);
        let mut pair = vec![first];
        // Whoever comes from nearly the same side goes along: a cycle path beside its road.
        let angle = |link: &usize| bend(out, heading(&network.link(*link).path, true)).abs();
        left.retain(|link| {
            let goes = angle(link) < 0.5 || angle(link) > 2.45;
            if goes {
                pair.push(*link);
            }
            !goes
        });
        pairs.push(pair);
    }
    pairs
}

/// The lanes for cars that lead into a movement.
pub(crate) fn lanes(network: &Network, junction: JunctionId, movement: usize) -> usize {
    let place = &network.junctions[junction];
    let mut lanes: Vec<usize> = place.movements[movement]
        .turns
        .iter()
        .filter(|turn| network.turns[**turn].for_cars())
        .map(|turn| network.turns[*turn].from_lane)
        .collect();
    lanes.sort_unstable();
    lanes.dedup();
    lanes.len()
}

impl Programme {
    /// A programme of this layout that shares `cycle` out among its phases by what is expected
    /// to come.
    #[must_use]
    pub fn plain(
        network: &Network,
        counts: &Counts,
        junction: JunctionId,
        layout: Layout,
        cycle: u32,
    ) -> Self {
        let phases = layout.phases(network, junction);
        // Even where nobody is counted somebody may come.
        let weights: Vec<f64> = counts
            .needs(network, junction, &phases)
            .iter()
            .map(|most| most + 20.0)
            .collect();
        let greens = cycle.saturating_sub(CHANGE * phases.len() as u32);
        let mut programme = Self {
            phases: phases
                .iter()
                .map(|green| Phase {
                    green: *green,
                    seconds: *GREEN.start(),
                })
                .collect(),
            offset: 0,
            runs: Runs::Fixed,
            buses: false,
        };
        programme.share(&weights, greens, &least(network, junction, &phases));
        programme
    }

    /// Times worked out from the traffic that was counted (Webster's rule): the cycle is as long as
    /// the junction is busy, and each phase gets its part of it by those who need it most.
    #[must_use]
    pub fn worked_out(
        network: &Network,
        counts: &Counts,
        junction: JunctionId,
        phases: &[u64],
    ) -> Self {
        let needs = counts.needs(network, junction, phases);
        let busy = (needs.iter().sum::<f64>() / (DISCHARGE * MIXED)).min(0.95);
        let changes = (f64::from(CHANGE) + BEGINS) * phases.len() as f64;
        let cycle = ((1.5 * changes + 5.0) / (1.0 - busy)).round() as u32;
        let shortest = least(network, junction, phases);
        let least = shortest.iter().map(|green| green + CHANGE).sum::<u32>();
        let cycle = cycle.clamp(least.max(*CYCLE.start()), LONGEST_WORKED_OUT.max(least));
        let mut programme = Self {
            phases: phases
                .iter()
                .map(|green| Phase {
                    green: *green,
                    seconds: *GREEN.start(),
                })
                .collect(),
            offset: 0,
            runs: Runs::Fixed,
            buses: false,
        };
        let weights: Vec<f64> = needs.iter().map(|need| need + 20.0).collect();
        let greens = cycle.saturating_sub(CHANGE * phases.len() as u32);
        programme.share(&weights, greens, &shortest);
        programme
    }

    /// Shares `greens` seconds out among the phases by `weights`, none shorter than its `least`
    /// ([`least`]). Whoever would get less than that by his weight gets just that, and the others
    /// share the rest.
    pub fn share(&mut self, weights: &[f64], greens: u32, least: &[u32]) {
        let shortest = *GREEN.start();
        let count = self.phases.len();
        // What a phase gets beside its weighted part: the shortest green, or its own least.
        let mut is_bound = vec![false; count];
        loop {
            let bound = (0..count).filter(|phase| is_bound[*phase]);
            let taken: u32 = bound.map(|phase| least[phase]).sum();
            let free: Vec<usize> = (0..count).filter(|phase| !is_bound[*phase]).collect();
            let spare = greens.saturating_sub(taken + shortest * free.len() as u32);
            let all: f64 = free
                .iter()
                .map(|phase| weights[*phase])
                .sum::<f64>()
                .max(1e-9);
            let mut given = 0;
            for phase in &free {
                let more = (f64::from(spare) * weights[*phase] / all) as u32;
                self.phases[*phase].seconds = (shortest + more).min(*GREEN.end());
                given += more;
            }
            if let Some(first) = free.first() {
                let first = &mut self.phases[*first];
                first.seconds = (first.seconds + spare.saturating_sub(given)).min(*GREEN.end());
            }
            let short = free
                .iter()
                .filter(|phase| self.phases[**phase].seconds < least[**phase]);
            let short: Vec<usize> = short.copied().collect();
            if short.is_empty() {
                break;
            }
            for phase in short {
                is_bound[phase] = true;
                self.phases[phase].seconds = least[phase].min(*GREEN.end());
            }
        }
    }

    /// The movements that have green in each phase.
    #[must_use]
    pub fn greens(&self) -> Vec<u64> {
        self.phases.iter().map(|phase| phase.green).collect()
    }

    /// The programme for the same junction after its roads were marked anew: whoever had green has
    /// it still, and those who have got a lane of their own have it with the ones they stood among.
    #[must_use]
    pub fn carried(&self, old: &Network, new: &Network, junction: JunctionId) -> Self {
        let before = &old.junctions[junction].movements;
        let after = &new.junctions[junction].movements;
        let was = |from, left| {
            before
                .iter()
                .position(|movement| (movement.from, movement.left) == (from, left))
        };
        let mut programme = self.clone();
        // One for people on foot alone stays one.
        for phase in programme.phases.iter_mut().filter(|phase| phase.green != 0) {
            let mut green = 0;
            for (index, movement) in after.iter().enumerate() {
                let same = was(movement.from, movement.left)
                    .or_else(|| was(movement.from, !movement.left));
                if same.is_some_and(|same| phase.green & (1 << same) != 0) {
                    green |= 1 << index;
                }
            }
            phase.green = green;
            phase.seconds *= u32::from(green != 0);
        }
        programme.phases.retain(|phase| phase.seconds != 0);
        programme.offset %= programme.cycle().max(1);
        programme
    }

    /// The programme of a junction with another cycle, its greens in the same proportion.
    #[must_use]
    pub fn stretched(&self, network: &Network, junction: JunctionId, cycle: u32) -> Self {
        let mut new = self.clone();
        let weights: Vec<f64> = self
            .phases
            .iter()
            .map(|phase| f64::from(phase.seconds))
            .collect();
        let cycle = cycle.clamp(*CYCLE.start(), *CYCLE.end());
        new.share(
            &weights,
            cycle.saturating_sub(CHANGE * self.phases.len() as u32),
            &least(network, junction, &self.greens()),
        );
        new.offset = self.offset % new.cycle().max(1);
        new
    }

    /// Whether people on foot have a phase in which nobody drives.
    #[must_use]
    pub fn walks_apart(&self) -> bool {
        self.phases.iter().any(|phase| phase.green == 0)
    }

    /// The programme with such a phase or without, its cycle no other if that can be.
    #[must_use]
    pub fn with_walk(&self, network: &Network, junction: JunctionId, apart: bool) -> Self {
        let mut new = self.clone();
        let cycle = self.cycle();
        new.phases.retain(|phase| phase.green != 0);
        if apart {
            // As a weight against the others' greens: no more than it needs.
            new.phases.push(Phase {
                green: 0,
                seconds: 0,
            });
        }
        new.stretched(network, junction, cycle)
    }

    /// Seconds from one beginning to the next.
    #[must_use]
    pub fn cycle(&self) -> u32 {
        self.phases.iter().map(|phase| phase.seconds + CHANGE).sum()
    }

    /// The phase at `half_seconds` of the day and the half seconds since it began.
    #[must_use]
    pub fn at(&self, half_seconds: u64) -> (usize, u32) {
        let cycle = 2 * u64::from(self.cycle().max(1));
        let begun = 2 * u64::from(self.offset) % cycle;
        let mut into = ((half_seconds + cycle - begun) % cycle) as u32;
        for (index, phase) in self.phases.iter().enumerate() {
            let long = 2 * (phase.seconds + CHANGE);
            if into < long {
                return (index, into);
            }
            into -= long;
        }
        (0, 0)
    }

    /// What `movement` is shown at `half_seconds` of the day.
    #[must_use]
    pub fn light(&self, movement: usize, half_seconds: u64) -> Light {
        let (index, into) = self.at(half_seconds);
        let has =
            |index: usize| self.phases[index % self.phases.len()].green & (1 << movement) != 0;
        if self.phases.is_empty() || !has(index) {
            Light::Red
        } else if into < 2 * self.phases[index].seconds || has(index + 1) {
            Light::Green
        } else if into < 2 * (self.phases[index].seconds + AMBER) {
            Light::Amber
        } else {
            Light::Red
        }
    }

    /// Why the programme cannot run at `junction`, if it cannot.
    ///
    /// # Errors
    ///
    /// The reason in words for the player.
    pub fn check(&self, network: &Network, junction: JunctionId) -> Result<(), String> {
        let place = &network.junctions[junction];
        if self
            .phases
            .iter()
            .any(|phase| !GREEN.contains(&phase.seconds))
        {
            return Err(format!(
                "a green lasts {} to {} seconds",
                GREEN.start(),
                GREEN.end()
            ));
        }
        if !CYCLE.contains(&self.cycle()) {
            return Err(format!(
                "a cycle lasts {} to {} seconds",
                CYCLE.start(),
                CYCLE.end()
            ));
        }
        let all = self.phases.iter().fold(0, |bits, phase| bits | phase.green);
        if all != (1 << place.movements.len()) - 1 {
            return Err("somebody would never have green".into());
        }
        for (phase, least) in self
            .phases
            .iter()
            .zip(least(network, junction, &self.greens()))
        {
            if phase.seconds < least {
                return Err(format!(
                    "people on foot need {least} seconds of green to get across"
                ));
            }
            for (index, movement) in place.movements.iter().enumerate() {
                if phase.green & (1 << index) == 0 {
                    continue;
                }
                for turn in &movement.turns {
                    let one = &network.turns[*turn];
                    for conflict in &one.conflicts {
                        let other = &network.turns[conflict.with];
                        let together = phase.green & (1 << other.movement) != 0;
                        if together && !may_share(network, one.from, one.way, other.from, other.way)
                        {
                            return Err("roads that cross cannot have green together".into());
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

/// Seconds of green each of these phases has at least, so that people get over the roads in it.
#[must_use]
pub fn least(network: &Network, junction: JunctionId, phases: &[u64]) -> Vec<u32> {
    let mut least = network.paths.least(network, junction, phases);
    for seconds in &mut least {
        *seconds = (*seconds).clamp(*GREEN.start(), *GREEN.end());
    }
    least
}

/// Whether two turns whose paths meet may have green together: one of them can wait for a gap.
fn may_share(network: &Network, a: usize, way_a: Way, b: usize, way_b: Way) -> bool {
    if a == b {
        return true;
    }
    let angle = bend(
        heading(&network.link(a).path, true),
        heading(&network.link(b).path, true),
    )
    .abs();
    // Roads that face each other, or lie beside each other; or both only turn.
    !(0.8..=2.1).contains(&angle) || (way_a != Way::Through && way_b != Way::Through)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two() -> Programme {
        Programme {
            phases: vec![
                Phase {
                    green: 0b01,
                    seconds: 20,
                },
                Phase {
                    green: 0b10,
                    seconds: 10,
                },
            ],
            offset: 7,
            runs: Runs::Fixed,
            buses: false,
        }
    }

    #[test]
    fn a_cycle_goes_green_amber_red() {
        let programme = two();
        assert_eq!(programme.cycle(), 40);
        let light = |movement, seconds: u64| programme.light(movement, 2 * seconds);
        assert_eq!(light(0, 7), Light::Green);
        assert_eq!(light(0, 26), Light::Green);
        assert_eq!(light(0, 27), Light::Amber);
        assert_eq!(light(0, 30), Light::Red);
        assert_eq!(light(1, 31), Light::Red);
        assert_eq!(light(1, 32), Light::Green);
        assert_eq!(light(0, 47), Light::Green);
        // Before its first beginning the last phase of the cycle before runs.
        assert_eq!(light(1, 0), Light::Green);
    }

    #[test]
    fn greens_are_shared_to_the_second() {
        let mut programme = two();
        programme.share(&[3.0, 1.0], 71, &[5, 5]);
        assert_eq!(
            programme.phases[0].seconds + programme.phases[1].seconds,
            71
        );
        assert!(programme.phases[0].seconds > 2 * programme.phases[1].seconds);
        // Who needs more than his part gets it, and no second is lost.
        programme.share(&[3.0, 1.0], 41, &[5, 18]);
        let seconds = programme.phases.iter().map(|phase| phase.seconds);
        assert_eq!(seconds.collect::<Vec<_>>(), [23, 18]);
    }
}
