//! What is on the road and how it drives.

use serde::{Deserialize, Serialize};

use crate::network::{LinkId, TurnId};

/// Two ticks are a second.
pub const TICKS_PER_SECOND: u64 = 2;
/// Seconds in a tick.
pub const DT: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Kind {
    Car,
    Lorry,
    Bicycle,
    Bus,
}

/// What a kind of vehicle is and can do.
struct Able {
    length: f64,
    gap: f64,
    fastest: f64,
    pull: f64,
    fades: f64,
    ease: f64,
    need: f64,
    headway: f64,
    sideways: f64,
    wakes: u32,
}

/// As [`Kind`] numbers them. Interim: Q15.i2 in the decision atlas.
const ABLE: [Able; 4] = [
    Able {
        length: 4.6,
        gap: 2.0,
        fastest: 42.0,
        pull: 1.9,
        fades: 48.0,
        ease: 2.0,
        need: 6.0,
        headway: 1.4,
        sideways: 2.6,
        wakes: 1,
    },
    Able {
        length: 11.0,
        gap: 2.5,
        fastest: 23.0,
        pull: 0.9,
        fades: 26.0,
        ease: 1.3,
        need: 4.5,
        headway: 1.5,
        sideways: 1.5,
        wakes: 2,
    },
    Able {
        length: 1.9,
        gap: 0.8,
        fastest: 5.0,
        pull: 1.2,
        fades: 8.0,
        ease: 1.6,
        need: 3.5,
        headway: 0.8,
        sideways: 2.0,
        wakes: 0,
    },
    // People stand in it, so it brakes gently.
    Able {
        length: 12.0,
        gap: 2.5,
        fastest: 23.0,
        pull: 1.0,
        fades: 28.0,
        ease: 1.2,
        need: 4.5,
        headway: 1.5,
        sideways: 1.4,
        wakes: 2,
    },
];

impl Kind {
    /// How many there are.
    pub const COUNT: usize = 4;

    pub const ALL: [Self; Self::COUNT] = [Self::Car, Self::Lorry, Self::Bicycle, Self::Bus];

    fn able(self) -> &'static Able {
        &ABLE[self as usize]
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        ["Cars", "Lorries", "Bicycles", "Buses"][self as usize]
    }

    #[must_use]
    pub fn length(self) -> f64 {
        self.able().length
    }

    /// The gap kept to whoever stands in front.
    #[must_use]
    pub fn gap(self) -> f64 {
        self.able().gap
    }

    /// As fast as it goes, whatever is allowed.
    #[must_use]
    pub fn fastest(self) -> f64 {
        self.able().fastest
    }

    /// Metres a second gained in a second at `speed`: most from standing, less the faster it is.
    #[must_use]
    pub fn pull(self, speed: f64) -> f64 {
        let able = self.able();
        able.pull * (1.0 - speed / able.fades).max(0.04)
    }

    /// Metres a second lost in a second by one who sees what is coming.
    #[must_use]
    pub fn ease(self) -> f64 {
        self.able().ease
    }

    /// The same by one who has to.
    #[must_use]
    pub fn need(self) -> f64 {
        self.able().need
    }

    /// As hard as one brakes for a light that has just turned amber; who would have to brake
    /// harder goes on.
    #[must_use]
    pub fn firm(self) -> f64 {
        (self.ease() + self.need()) / 2.0
    }

    /// Ticks from when the way is free until one who stands moves.
    #[must_use]
    pub fn wakes(self) -> u32 {
        self.able().wakes
    }

    /// The speed at which a bend of this radius pulls no harder sideways than people accept.
    #[must_use]
    pub fn round(self, radius: f64) -> f64 {
        (self.able().sideways * radius).sqrt().max(1.5)
    }

    #[must_use]
    pub fn is_bicycle(self) -> bool {
        self == Self::Bicycle
    }

    /// The speed from which it can still stop in time `gap` metres behind another who goes at
    /// `ahead` and brakes as hard as he can.
    #[must_use]
    pub fn safe(self, gap: f64, other: Self, ahead: f64) -> f64 {
        let able = self.able();
        // Whoever brakes harder than oneself counts for slower than he is.
        let ahead = ahead * (able.need / other.need()).min(1.0).sqrt();
        stops(able.need, able.headway, gap, ahead)
    }

    /// The speed after the next tick of one who goes at `speed` and wants to be down to `then`
    /// after `metres`: he brakes at ease as long as that is enough, and harder if it is not.
    #[must_use]
    pub fn slows(self, speed: f64, metres: f64, then: f64) -> f64 {
        let easy = stops(self.ease(), DT, metres, then).max(then);
        if speed <= easy {
            return easy;
        }
        let hard = (speed * speed - then * then) / (2.0 * metres.max(0.1));
        easy.max(speed - hard.clamp(self.ease(), 3.0 * self.need()) * DT)
    }

    /// The same behind another vehicle that goes on at `ahead`.
    #[must_use]
    pub fn follows(self, speed: f64, gap: f64, other: Self, ahead: f64) -> f64 {
        let nearing = self.slows((speed - ahead).max(0.0), gap, 0.0);
        self.safe(gap, other, ahead).min(ahead + nearing)
    }
}

/// Where a vehicle is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// On a link, in this lane of it.
    Link(LinkId, usize),
    Turn(TurnId),
}

/// What a vehicle's speed is bound by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bound {
    /// Nothing: it is as fast as is allowed.
    #[default]
    Free,
    /// It is still getting up to speed.
    Gaining,
    /// A bend of the road it is on or comes to.
    Bend,
    /// The bend of a turn over a junction.
    Turn,
    /// Looking out for those who may go first where no signal says so.
    Look,
    /// Whoever is before it.
    Behind,
    /// The line it has to stop at.
    Line,
    /// Its own bus stop.
    Stop,
    /// People who cross the road.
    Foot,
}

impl Bound {
    /// What it is about, in the words of whoever watches.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Free => "as fast as is allowed",
            Self::Gaining => "getting up to speed",
            Self::Bend => "a bend",
            Self::Turn => "a turn over a junction",
            Self::Look => "looking who goes first",
            Self::Behind => "others before it",
            Self::Line => "the line to stop at",
            Self::Stop => "its stop",
            Self::Foot => "people on foot",
        }
    }

    /// How many there are.
    pub const COUNT: usize = 9;

    /// All that slow somebody, as [`crate::measure::Strain::held`] numbers them.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Free,
        Self::Gaining,
        Self::Bend,
        Self::Turn,
        Self::Look,
        Self::Behind,
        Self::Line,
        Self::Stop,
        Self::Foot,
    ];
}

/// What a queue waits for, from its first to its last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cause {
    /// Nothing in particular: the queue moves.
    #[default]
    None,
    Red,
    /// Somebody who turns left, right or goes straight on waits for a gap.
    Left,
    Right,
    Through,
    /// The road behind the junction is full.
    Full,
    /// Somebody stands in a lane that does not lead where he goes.
    Lane,
    /// A bicycle rides ahead.
    Bicycle,
    /// A bus stands at its stop.
    Bus,
    /// People cross the road on foot.
    Foot,
}

impl Cause {
    pub const COUNT: usize = 10;

    /// All of them, as [`crate::measure::Strain::behind`] numbers them.
    pub const ALL: [Self; Self::COUNT] = [
        Self::None,
        Self::Red,
        Self::Left,
        Self::Right,
        Self::Through,
        Self::Full,
        Self::Lane,
        Self::Bicycle,
        Self::Bus,
        Self::Foot,
    ];
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vehicle {
    /// Its number among the trips of the hour.
    pub trip: usize,
    pub kind: Kind,
    /// Of what is allowed, how much it drives.
    pub haste: f64,
    pub route: Vec<LinkId>,
    /// The link of the route it is on, or was on before the turn.
    pub leg: usize,
    pub place: Place,
    /// Metres from the beginning of the link or turn to its front.
    pub at: f64,
    /// Where on its first link it set out, and where on the last it wants to be.
    pub begun_at: f64,
    pub arrives_at: f64,
    pub speed: f64,
    /// It has just lost speed, by its brakes.
    pub brakes: bool,
    /// The turns it has been given the way for, the next one first.
    pub granted: Vec<TurnId>,
    /// Ticks it has stood.
    pub stood: u32,
    /// Ticks since it could have moved off.
    pub woken: u32,
    /// Metres along the turn it has the way for, or is on, at which it waits for a gap.
    pub waits_at: Option<f64>,
    /// The turn it came by, which its rear may still be on.
    pub came_by: Option<TurnId>,
    /// What keeps it from being as fast as the road allows here.
    pub bound: Bound,
    /// What it waits for, or those before it.
    pub cause: Cause,
    /// The lanes from which its route goes on, one bit each.
    pub lanes: u32,
    /// Ticks until it may change lanes again.
    pub settled: u32,
    /// It has let somebody into its lane on this link; one is enough.
    pub has_let: bool,
    /// Overtaking a bicycle through the other lane.
    pub passing: bool,
    /// Metres of the route behind it, for how much of the way is done.
    pub done: f64,
}

impl Vehicle {
    #[must_use]
    pub fn rear(&self) -> f64 {
        self.at - self.kind.length()
    }
}

/// The speed from which braking by `brake`, begun after `wait` seconds, brings one down to `then`
/// within `metres`.
fn stops(brake: f64, wait: f64, metres: f64, then: f64) -> f64 {
    if metres <= 0.0 {
        return 0.0;
    }
    let slack = brake * wait;
    (slack * slack + then * then + 2.0 * brake * metres).sqrt() - slack
}

/// Seconds until one who goes at `speed` has gone `metres`, if he speeds up to `most`.
#[must_use]
pub fn arrives(kind: Kind, metres: f64, speed: f64, most: f64) -> f64 {
    if metres <= 0.0 {
        return 0.0;
    }
    let most = most.max(speed).max(0.5);
    // As if he gained speed all the while as he does half way.
    let pull = kind.pull((speed + most) / 2.0);
    let gaining = (most - speed) / pull;
    let far = (speed + most) / 2.0 * gaining;
    if metres <= far {
        ((speed * speed + 2.0 * pull * metres).sqrt() - speed) / pull
    } else {
        gaining + (metres - far) / most
    }
}

/// The same where a turn begins after `ahead` metres that lets nobody be faster than `most`.
#[must_use]
pub fn turns(kind: Kind, ahead: f64, metres: f64, speed: f64, most: f64) -> f64 {
    if speed <= most {
        return arrives(kind, ahead + metres, speed, most);
    }
    let brakes = (speed - most) / kind.ease();
    let far = (speed + most) / 2.0 * brakes;
    let there = if ahead > far {
        (ahead - far) / speed + brakes
    } else {
        ahead.max(0.0) / ((speed + most) / 2.0)
    };
    there + metres / most.max(0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Seconds `kind` needs from standing to `wanted`.
    fn gets_going(kind: Kind, wanted: f64) -> f64 {
        let (mut speed, mut ticks) = (0.0, 0);
        while speed < wanted {
            speed += kind.pull(speed) * DT;
            ticks += 1;
        }
        f64::from(ticks) * DT
    }

    #[test]
    fn whoever_keeps_the_safe_speed_never_hits_what_stands() {
        for kind in Kind::ALL {
            let (mut gap, mut speed) = (180.0, 0.0_f64);
            let mut hardest: f64 = 0.0;
            for _ in 0..400 {
                let next = (speed + kind.pull(speed) * DT)
                    .min(kind.fastest().min(14.0))
                    .min(kind.follows(speed, gap, Kind::Car, 0.0));
                hardest = hardest.max((speed - next) / DT);
                speed = next;
                gap -= speed * DT;
                assert!(gap >= 0.0, "{kind:?} drove into it");
            }
            assert!(gap < 1.0, "{kind:?} stopped {gap} m short");
            assert!(hardest < 1.3 * kind.ease(), "{kind:?} braked by {hardest}");
        }
    }

    #[test]
    fn one_who_sees_it_late_brakes_harder_and_stops_all_the_same() {
        let (mut gap, mut speed) = (22.0, 13.9_f64);
        while speed > 0.1 {
            speed = Kind::Car.slows(speed, gap, 0.0);
            gap -= speed * DT;
        }
        assert!((0.0..1.0).contains(&gap), "{gap} m left");
    }

    #[test]
    fn a_lorry_takes_far_longer_to_get_going_and_a_bicycle_is_quick_at_first() {
        let town = 50.0 / 3.6;
        let (car, lorry) = (gets_going(Kind::Car, town), gets_going(Kind::Lorry, town));
        assert!((8.0..10.0).contains(&car), "{car}");
        assert!((20.0..26.0).contains(&lorry), "{lorry}");
        assert!(gets_going(Kind::Bicycle, 2.0) < gets_going(Kind::Lorry, 2.0));
        assert!(gets_going(Kind::Bicycle, 4.8) > 1.5 * gets_going(Kind::Car, 4.8));
    }

    #[test]
    fn a_tighter_bend_is_taken_slower_and_slowest_by_lorries() {
        assert!(Kind::Car.round(12.0) < 6.0 && Kind::Car.round(300.0) > 25.0);
        assert!(Kind::Lorry.round(30.0) < 0.8 * Kind::Car.round(30.0));
    }

    #[test]
    fn arrival_agrees_with_driving_there() {
        assert!((arrives(Kind::Car, 100.0, 10.0, 10.0) - 10.0).abs() < 1e-9);
        let (mut speed, mut gone, mut ticks) = (0.0, 0.0, 0);
        while gone < 120.0 {
            speed = f64::min(speed + Kind::Car.pull(speed) * DT, 13.9);
            gone += speed * DT;
            ticks += 1;
        }
        let expected = arrives(Kind::Car, 120.0, 0.0, 13.9);
        assert!((expected - f64::from(ticks) * DT).abs() < 1.0, "{expected}");
        assert!(turns(Kind::Car, 60.0, 5.0, 13.9, 5.0) > 65.0 / 13.9 + 1.0);
    }
}
