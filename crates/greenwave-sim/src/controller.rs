//! What a junction's signals show, tick by tick. A programme with fixed times follows the clock;
//! the others look at who is there and decide themselves when to go on, and to which phase.

use crate::signal::{AMBER, CHANGE, GREEN, Light, Programme, Runs};
use crate::vehicle::TICKS_PER_SECOND;

const TICK: u32 = TICKS_PER_SECOND as u32;
/// Vehicles by which another phase has to be worse off before the change is worth its red.
const WORTH: f64 = 3.0;

/// Who is there for a movement.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Call {
    /// Somebody stands or comes near the line.
    pub is_wanted: bool,
    /// Somebody will be over the line in a moment if it stays green.
    pub is_coming: bool,
    /// Those on the way to the line, less those already on the roads they want to go to.
    pub pressure: f64,
}

/// Where the signals of a junction are in their programme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub phase: usize,
    /// The phase that is next, while the lights change.
    pub next: Option<usize>,
    /// Ticks since the phase got green, or since the change began.
    pub ticks: u32,
    /// Ticks somebody has waited for another phase during this green.
    pub waited: u32,
}

impl Shown {
    /// What fixed times show at `half_seconds` of the day.
    #[must_use]
    pub fn by_clock(programme: &Programme, half_seconds: u64) -> Self {
        let (phase, into) = programme.at(half_seconds);
        let green = programme
            .phases
            .get(phase)
            .map_or(0, |phase| TICK * phase.seconds);
        let is_green = into < green;
        Self {
            phase,
            next: (!is_green).then_some((phase + 1) % programme.phases.len().max(1)),
            ticks: if is_green { into } else { into - green },
            waited: 0,
        }
    }

    /// Goes on by a tick. `calls` has who is there for each movement.
    pub fn tick(&mut self, programme: &Programme, calls: &[Call]) {
        let count = programme.phases.len();
        if count == 0 || self.phase >= count {
            *self = Self::default();
            return;
        }
        self.ticks += 1;
        if let Some(next) = self.next {
            if self.ticks >= TICK * CHANGE {
                *self = Self {
                    phase: next.min(count - 1),
                    ..Self::default()
                };
            }
            return;
        }
        let green = programme.phases[self.phase].green;
        let has = |phase: usize, movement: usize| programme.phases[phase].green & (1 << movement);
        let of = |phase: usize| {
            let calls = calls.iter().enumerate();
            calls.filter(move |(movement, _)| has(phase, *movement) != 0)
        };
        // Who would get nothing by waiting on.
        let is_wanted = |phase: usize| {
            of(phase).any(|(movement, call)| call.is_wanted && green & (1 << movement) == 0)
        };
        let others = (1..count).map(|step| (self.phase + step) % count);
        let mut wanted = others.filter(|phase| is_wanted(*phase)).peekable();
        let Some(&first) = wanted.peek() else {
            // Nobody else is there: it stays green.
            self.waited = 0;
            return;
        };
        self.waited += 1;
        if self.ticks < TICK * GREEN.start() {
            return;
        }
        let is_long = self.waited >= TICK * programme.phases[self.phase].seconds;
        self.next = match programme.runs {
            Runs::Fixed => None,
            Runs::Answers => {
                let comes = of(self.phase).any(|(_, call)| call.is_coming);
                (!comes || is_long).then_some(first)
            }
            Runs::Pressure => {
                let pressure =
                    |phase: usize| -> f64 { of(phase).map(|(_, call)| call.pressure).sum() };
                let most = wanted.max_by(|a, b| {
                    let by = pressure(*a).total_cmp(&pressure(*b));
                    by.then(b.cmp(a))
                });
                let is_empty = !of(self.phase).any(|(_, call)| call.is_wanted);
                most.filter(|most| {
                    is_empty || is_long || pressure(*most) > pressure(self.phase) + WORTH
                })
            }
        };
        if self.next.is_some() {
            self.ticks = 0;
        }
    }

    /// What `movement` is shown.
    #[must_use]
    pub fn light(&self, programme: &Programme, movement: usize) -> Light {
        let has = |phase: usize| {
            let phase = programme.phases.get(phase);
            phase.is_some_and(|phase| phase.green & (1 << movement) != 0)
        };
        match self.next {
            _ if !has(self.phase) => Light::Red,
            None => Light::Green,
            Some(next) if has(next) => Light::Green,
            Some(_) if self.ticks < TICK * AMBER => Light::Amber,
            Some(_) => Light::Red,
        }
    }

    /// Whether `movement` has just lost its green and nobody else has got it yet: whoever is still
    /// on the junction clears it.
    #[must_use]
    pub fn is_clearing(&self, programme: &Programme, movement: usize) -> bool {
        self.next.is_some()
            && self.light(programme, movement) == Light::Red
            && programme
                .phases
                .get(self.phase)
                .is_some_and(|phase| phase.green & (1 << movement) != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::Phase;

    fn programme(runs: Runs) -> Programme {
        let phase = |green, seconds| Phase { green, seconds };
        Programme {
            phases: vec![phase(0b001, 20), phase(0b010, 10), phase(0b100, 10)],
            offset: 7,
            runs,
        }
    }

    fn call(is_coming: bool, pressure: f64) -> Call {
        Call {
            is_wanted: is_coming || pressure > 0.0,
            is_coming,
            pressure,
        }
    }

    /// Ticks until the lights begin to change, and the phase that is next.
    fn changes(programme: &Programme, calls: &[Call]) -> Option<(u32, usize)> {
        let mut shown = Shown::default();
        (1..400).find_map(|tick| {
            shown.tick(programme, calls);
            shown.next.map(|next| (tick, next))
        })
    }

    #[test]
    fn fixed_times_show_the_same_by_the_clock_as_the_programme_says() {
        let programme = programme(Runs::Fixed);
        for now in 0..400 {
            let shown = Shown::by_clock(&programme, now);
            for movement in 0..3 {
                assert_eq!(
                    shown.light(&programme, movement),
                    programme.light(movement, now),
                    "movement {movement} at {now}"
                );
            }
        }
    }

    #[test]
    fn one_that_answers_stays_green_while_somebody_comes_and_skips_whoever_is_not_there() {
        let programme = programme(Runs::Answers);
        let nobody = Call::default();
        assert_eq!(changes(&programme, &[nobody; 3]), None);
        // The third road waits, the second does not.
        let waits = call(false, 1.0);
        assert_eq!(changes(&programme, &[nobody, nobody, waits]), Some((10, 2)));
        let comes = call(true, 1.0);
        assert_eq!(changes(&programme, &[comes, nobody, waits]), Some((40, 2)));
    }

    #[test]
    fn the_greatest_pressure_goes_next_once_the_change_is_worth_it() {
        let programme = programme(Runs::Pressure);
        let calls = |pressures: [f64; 3]| pressures.map(|pressure| call(false, pressure));
        assert_eq!(changes(&programme, &calls([4.0, 5.0, 9.0])), Some((10, 2)));
        // Not worth it yet, but nobody waits for ever.
        assert_eq!(changes(&programme, &calls([4.0, 5.0, 6.0])), Some((40, 2)));
        // Nobody is left who could go.
        assert_eq!(changes(&programme, &calls([0.0, 1.0, 0.5])), Some((10, 1)));
    }

    #[test]
    fn a_change_takes_amber_and_red_and_then_the_next_has_green() {
        let programme = programme(Runs::Answers);
        let calls = [Call::default(), call(false, 1.0), Call::default()];
        let mut shown = Shown::default();
        let mut lights = Vec::new();
        for _ in 0..24 {
            shown.tick(&programme, &calls);
            lights.push((shown.light(&programme, 0), shown.light(&programme, 1)));
        }
        let count = |light| lights.iter().filter(|(first, _)| *first == light).count();
        assert_eq!(count(Light::Green), 9);
        assert_eq!(count(Light::Amber), 6);
        let second = lights
            .iter()
            .position(|(_, second)| *second == Light::Green);
        assert_eq!(second, Some(9 + 2 * CHANGE as usize));
    }
}
