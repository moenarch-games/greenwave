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
}

impl Kind {
    pub const ALL: [Self; 3] = [Self::Car, Self::Lorry, Self::Bicycle];

    #[must_use]
    pub fn name(self) -> &'static str {
        ["Cars", "Lorries", "Bicycles"][self as usize]
    }

    #[must_use]
    pub fn length(self) -> f64 {
        [4.6, 11.0, 1.9][self as usize]
    }

    /// The gap kept to whoever stands in front.
    #[must_use]
    pub fn gap(self) -> f64 {
        [2.0, 2.5, 0.8][self as usize]
    }

    /// As fast as it goes, whatever is allowed.
    #[must_use]
    pub fn fastest(self) -> f64 {
        [42.0, 23.0, 5.0][self as usize]
    }

    /// Metres a second gained in a second.
    #[must_use]
    pub fn pull(self) -> f64 {
        [2.0, 0.9, 1.0][self as usize]
    }

    /// Metres a second lost in a second without alarm.
    #[must_use]
    pub fn brake(self) -> f64 {
        [3.5, 3.0, 2.5][self as usize]
    }

    /// Seconds from one's bumper to the bumper in front, beyond the gap.
    #[must_use]
    pub fn headway(self) -> f64 {
        [1.1, 1.4, 0.8][self as usize]
    }

    #[must_use]
    pub fn is_bicycle(self) -> bool {
        self == Self::Bicycle
    }
}

/// Where a vehicle is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// On a link, in this lane of it.
    Link(LinkId, usize),
    Turn(TurnId),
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
    pub speed: f64,
    /// The turns it has been given the way for, the next one first.
    pub granted: Vec<TurnId>,
    /// Ticks it has stood.
    pub stood: u32,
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

/// The speed at which `kind` can still stop behind someone `gap` metres ahead who goes at `ahead`
/// and brakes as hard as it does.
#[must_use]
pub fn safe(kind: Kind, gap: f64, ahead: f64) -> f64 {
    if gap <= 0.0 {
        return 0.0;
    }
    let (brake, wait) = (kind.brake(), kind.headway());
    let slack = brake * wait;
    (slack * slack + ahead * ahead + 2.0 * brake * gap).sqrt() - slack
}

/// Seconds until something at `speed` has gone `metres`, if it speeds up by `pull` to `most`.
#[must_use]
pub fn arrives(metres: f64, speed: f64, pull: f64, most: f64) -> f64 {
    if metres <= 0.0 {
        return 0.0;
    }
    let most = most.max(speed).max(0.5);
    let gaining = (most - speed) / pull;
    let far = (speed + most) / 2.0 * gaining;
    if metres <= far {
        ((speed * speed + 2.0 * pull * metres).sqrt() - speed) / pull
    } else {
        gaining + (metres - far) / most
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_keeps_the_safe_speed_never_hits_what_stands() {
        for kind in Kind::ALL {
            let (mut gap, mut speed) = (80.0, 0.0_f64);
            for _ in 0..200 {
                speed = (speed + kind.pull() * DT)
                    .min(kind.fastest())
                    .min(safe(kind, gap, 0.0));
                gap -= speed * DT;
                assert!(gap >= 0.0, "{kind:?} drove into it");
            }
            assert!(gap < 1.0, "{kind:?} stopped {gap} m short");
        }
    }

    #[test]
    fn arrival_agrees_with_driving_there() {
        assert!((arrives(100.0, 10.0, 2.0, 10.0) - 10.0).abs() < 1e-9);
        assert!((arrives(25.0, 0.0, 2.0, 10.0) - 5.0).abs() < 1e-9);
        assert!((arrives(75.0, 0.0, 2.0, 10.0) - 10.0).abs() < 1e-9);
    }
}
