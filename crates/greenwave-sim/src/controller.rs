//! What a junction's signals show, tick by tick. A programme with fixed times follows the clock;
//! the others look at who is there and decide themselves when to go on, and to which phase.

use crate::signal::{AMBER, CHANGE, GREEN, Light, Programme, Runs};
use crate::vehicle::TICKS_PER_SECOND;

const TICK: u32 = TICKS_PER_SECOND as u32;
/// Vehicles by which another phase has to be worse off before the change is worth its red.
const WORTH: f64 = 3.0;

/// Seconds a green lasts longer at most for a bus that comes. Interim, as all about buses here:
/// Q46.i11 in the decision atlas.
const HOLD: f64 = 12.0;
/// A bus that is nearer than this many seconds may shorten the green of the others.
const CALLS: f64 = 25.0;

/// Who is there for a movement.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Call {
    /// Somebody stands or comes near the line.
    pub is_wanted: bool,
    /// Somebody will be over the line in a moment if it stays green.
    pub is_coming: bool,
    /// Those on the way to the line, less those already on the roads they want to go to.
    pub pressure: f64,
    /// Seconds until a bus is at the line, if one has said that it comes.
    pub bus: Option<f64>,
}

/// The people on foot at a junction.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Afoot {
    /// How many have pressed the button and wait for each phase.
    pub waiting: Vec<u32>,
    /// Ticks this green has to last so that those who have begun to cross are over in time.
    pub holds: u32,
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
    /// The phase that greens were shortened for, until the clock has got there too.
    pub early: Option<usize>,
    /// Ticks this green has lasted longer for a bus.
    pub held: u32,
    /// Ticks until another bus may have its way: the others come first for a cycle.
    pub rest: u32,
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
            ..Self::default()
        }
    }

    /// The next phase, after its change; what buses were given stays known.
    fn turn(&mut self, count: usize, next: usize) {
        *self = Self {
            phase: next.min(count - 1),
            early: self.early,
            rest: self.rest,
            ..Self::default()
        };
    }

    /// Ends the green, and `next` follows.
    fn ends(&mut self, next: usize) {
        self.next = Some(next);
        self.ticks = 0;
        self.held = 0;
    }

    /// Whether the green has lasted for half of what it is set to.
    fn is_half(&self, programme: &Programme) -> bool {
        let seconds = programme.phases[self.phase].seconds;
        self.ticks >= TICK * GREEN.start().max(&(seconds / 2))
    }

    /// Fixed times that know of buses: a green lasts a little longer for one that comes, or those
    /// before its own are cut to half. After that the clock is caught up with, so that signals set
    /// to each other are so again.
    fn follow(&mut self, programme: &Programme, calls: &[Call], afoot: &Afoot, half_seconds: u64) {
        let count = programme.phases.len();
        let clock = Self::by_clock(programme, half_seconds);
        self.ticks += 1;
        self.rest = self.rest.saturating_sub(1);
        if let Some(next) = self.next {
            if self.ticks >= TICK * CHANGE {
                self.turn(count, next);
            }
            return;
        }
        let bus = |phase: usize| soonest(programme, calls, phase);
        let next = (self.phase + 1) % count;
        let cycle = TICK * programme.cycle();
        let is_in_step = clock.phase == self.phase && clock.next.is_none();
        if let Some(wanted) = self.early {
            if wanted != self.phase {
                if self.is_half(programme) && afoot.holds == 0 {
                    self.ends(next);
                }
                return;
            }
            if is_in_step {
                self.early = None;
            }
            return;
        }
        if self.rest == 0 && bus(self.phase).is_none() {
            let mut others = (1..count).map(|step| (self.phase + step) % count);
            let wanted = others.find(|phase| bus(*phase).is_some_and(|after| after < CALLS));
            if wanted.is_some() && self.is_half(programme) && afoot.holds == 0 {
                self.early = wanted;
                self.rest = cycle;
                self.ends(next);
                return;
            }
        }
        if is_in_step {
            return;
        }
        // The clock has gone on.
        let left = HOLD - f64::from(self.held) / f64::from(TICK);
        let may_hold = self.held > 0 || self.rest == 0;
        if may_hold && bus(self.phase).is_some_and(|after| after <= left) {
            self.held += 1;
            self.rest = cycle;
        } else if self.ticks >= TICK * GREEN.start() && afoot.holds == 0 {
            self.ends(next);
        }
    }

    /// Goes on by a tick, to `half_seconds` of the day. `calls` has who is there for each movement.
    pub fn tick(
        &mut self,
        programme: &Programme,
        calls: &[Call],
        afoot: &Afoot,
        half_seconds: u64,
    ) {
        let count = programme.phases.len();
        if count == 0 || self.phase >= count {
            *self = Self::default();
            return;
        }
        if programme.runs == Runs::Fixed {
            self.follow(programme, calls, afoot, half_seconds);
            return;
        }
        self.ticks += 1;
        self.rest = self.rest.saturating_sub(1);
        if let Some(next) = self.next {
            if self.ticks >= TICK * CHANGE {
                self.turn(count, next);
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
        let presses = |phase: usize| afoot.waiting.get(phase).copied().unwrap_or(0);
        let is_wanted = |phase: usize| {
            presses(phase) > 0
                || of(phase).any(|(movement, call)| call.is_wanted && green & (1 << movement) == 0)
        };
        let others = (1..count).map(|step| (self.phase + step) % count);
        let mut wanted = others.filter(|phase| is_wanted(*phase)).peekable();
        let Some(&first) = wanted.peek() else {
            // Nobody else is there: it stays green.
            self.waited = 0;
            return;
        };
        self.waited += 1;
        if self.ticks < TICK * GREEN.start() || afoot.holds > 0 {
            return;
        }
        let bus = |phase: usize| soonest(programme, calls, phase);
        let here = bus(self.phase).is_some_and(|after| after <= HOLD);
        let mut long = TICK * programme.phases[self.phase].seconds;
        if programme.runs == Runs::Answers && here && self.rest == 0 {
            long += TICK * HOLD as u32;
        }
        let is_long = self.waited >= long;
        self.next = match programme.runs {
            Runs::Fixed => None,
            Runs::Answers => {
                let comes = here || of(self.phase).any(|(_, call)| call.is_coming);
                let mut others = (1..count).map(|step| (self.phase + step) % count);
                let called = others.find(|phase| bus(*phase).is_some_and(|after| after < CALLS));
                if let Some(called) = called.filter(|_| {
                    self.rest == 0 && bus(self.phase).is_none() && self.is_half(programme)
                }) {
                    self.rest = TICK * programme.cycle();
                    Some(called)
                } else {
                    if is_long && here {
                        self.rest = TICK * programme.cycle();
                    }
                    (!comes || is_long).then_some(first)
                }
            }
            Runs::Pressure => {
                let pressure =
                    |phase: usize| -> f64 { of(phase).map(|(_, call)| call.pressure).sum() };
                // Whoever is on foot counts as much as whoever drives.
                let there = |phase: usize| pressure(phase) + f64::from(presses(phase));
                let most = wanted.max_by(|a, b| {
                    let by = there(*a).total_cmp(&there(*b));
                    by.then(b.cmp(a))
                });
                let is_empty = !of(self.phase).any(|(_, call)| call.is_wanted);
                most.filter(|most| {
                    is_empty || is_long || there(*most) > pressure(self.phase) + WORTH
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

/// Seconds until the first bus is at the line that has green in a phase.
fn soonest(programme: &Programme, calls: &[Call], phase: usize) -> Option<f64> {
    let green = programme.phases[phase].green;
    let of = calls.iter().enumerate();
    of.filter(|(movement, _)| green & (1 << movement) != 0)
        .filter_map(|(_, call)| call.bus)
        .min_by(f64::total_cmp)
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
            buses: false,
        }
    }

    fn call(is_coming: bool, pressure: f64) -> Call {
        Call {
            is_wanted: is_coming || pressure > 0.0,
            is_coming,
            pressure,
            bus: None,
        }
    }

    /// Ticks until the lights begin to change, and the phase that is next.
    fn changes(programme: &Programme, calls: &[Call]) -> Option<(u32, usize)> {
        let mut shown = Shown::default();
        (1..400).find_map(|tick| {
            shown.tick(programme, calls, &Afoot::default(), 0);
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

    /// The phases that have green at each half second of `ticks`, with a bus for `movement` that
    /// says at `from` that it comes in `after` seconds, and is past the line that long after it has
    /// green.
    fn with_a_bus(movement: usize, from: u64, after: f64, ticks: u64) -> Vec<Option<usize>> {
        let programme = Programme {
            buses: true,
            ..programme(Runs::Fixed)
        };
        let mut shown = Shown::by_clock(&programme, 0);
        let mut left = after;
        (1..ticks)
            .map(|now| {
                let mut calls = [Call::default(); 3];
                if now >= from && left > 0.0 {
                    calls[movement].bus = Some(left);
                    if left > 0.5 || shown.light(&programme, movement) == Light::Green {
                        left -= 0.5;
                    }
                }
                shown.tick(&programme, &calls, &Afoot::default(), now);
                shown.next.is_none().then_some(shown.phase)
            })
            .collect()
    }

    fn by_the_clock(ticks: u64) -> Vec<Option<usize>> {
        let programme = programme(Runs::Fixed);
        let shown = (1..ticks).map(|now| Shown::by_clock(&programme, now));
        shown
            .map(|shown| shown.next.is_none().then_some(shown.phase))
            .collect()
    }

    #[test]
    fn without_a_bus_the_clock_decides() {
        assert_eq!(with_a_bus(0, 1_000, 1.0, 600), by_the_clock(600));
    }

    #[test]
    fn a_green_waits_for_a_bus_and_the_clock_is_caught_up_with() {
        let clock = by_the_clock(1_000);
        // The first green after the start, and when it ends.
        let begins = clock
            .iter()
            .skip(60)
            .position(|one| *one == Some(0))
            .unwrap()
            + 60;
        let ends = clock[begins..]
            .iter()
            .position(|one| *one != Some(0))
            .unwrap()
            + begins;
        let held = with_a_bus(0, ends as u64 - 8, 10.0, 1_000);
        let count = |list: &[Option<usize>], phase| {
            let near = &list[begins..begins + 110];
            near.iter().filter(|one| **one == Some(phase)).count()
        };
        assert!(
            (8..=24).contains(&(count(&held, 0) - count(&clock, 0))),
            "{held:?}"
        );
        assert!(count(&held, 1) >= 10, "the next still goes");
        assert_eq!(held[ends + 220..], clock[ends + 220..], "in step again");
    }

    #[test]
    fn the_others_are_cut_short_for_a_bus_but_have_half_their_green() {
        let clock = by_the_clock(1_000);
        let begins = clock
            .iter()
            .skip(60)
            .position(|one| *one == Some(0))
            .unwrap()
            + 60;
        // One for the second road as the first one's green begins.
        let early = with_a_bus(1, begins as u64, 14.0, 1_000);
        let first = |list: &[Option<usize>]| {
            list[begins..]
                .iter()
                .position(|one| *one == Some(1))
                .unwrap()
        };
        assert_eq!(first(&clock), 50);
        assert_eq!(first(&early), 30, "half of twenty seconds, and the change");
        assert_eq!(
            early[begins + 220..],
            clock[begins + 220..],
            "in step again"
        );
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
            shown.tick(&programme, &calls, &Afoot::default(), 0);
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
