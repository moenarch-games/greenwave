//! The districts that come with the game, the money there is, and what is asked for.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::demand::{Demand, Hour};
use crate::import;
use crate::measure::Report;
use crate::plan::District;

/// A district bundled with the game. The data is © OpenStreetMap contributors (ODbL).
#[derive(Clone, Copy, Debug)]
pub struct Bundled {
    /// What saves call it.
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    file: &'static [u8],
}

pub const DISTRICTS: [Bundled; 3] = [
    Bundled {
        id: "hammer-strasse",
        name: "Münster, Hammer Straße",
        about: "Two roads into town side by side, with signals close together and many bicycles.",
        file: include_bytes!("../districts/hammer-strasse.osm.gz"),
    },
    Bundled {
        id: "kolde-ring",
        name: "Münster, Kolde-Ring",
        about: "Where a ring road crosses a road into town.",
        file: include_bytes!("../districts/kolde-ring.osm.gz"),
    },
    Bundled {
        id: "eberstadt",
        name: "Eberstadt and the A 5",
        about: "A motorway with its slip roads, and the road from them into a small town.",
        file: include_bytes!("../districts/eberstadt.osm.gz"),
    },
];

impl Bundled {
    #[must_use]
    pub fn find(id: &str) -> Option<&'static Self> {
        DISTRICTS.iter().find(|district| district.id == id)
    }

    /// Reads the district by the way a player's own file takes.
    ///
    /// # Panics
    ///
    /// If the bundled file cannot be read, which a test rules out.
    #[must_use]
    pub fn open(&self) -> Arc<District> {
        let plain = import::read(self.name, self.file).expect("bundled districts can be read");
        Arc::new(District::new(plain))
    }

    #[must_use]
    pub fn demand(&self, district: &District, hour: Hour, seed: u64) -> Arc<Demand> {
        Arc::new(Demand::new(district, hour, seed, 1.0))
    }
}

/// What the city asks of its engineer.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    /// Euros the plan may cost.
    pub budget: u32,
    /// By how much of what they lost as imported people are to lose less.
    pub saving: f64,
    /// By how much of it neither those who drive nor those who cycle, go by bus or walk may lose
    /// more.
    pub grace: f64,
}

/// The money and the fairness asked for everywhere. How much is to be saved follows from the
/// district and the hour ([`Goal::set_by`]). Interim: Q3 in the decision atlas.
pub const GOAL: Goal = Goal {
    budget: 30_000,
    saving: 0.25,
    grace: 0.05,
};

/// Whatever costs no more than this part of the budget is a cheap measure.
pub const CHEAP: u32 = 3;
/// How much more than the best cheap measure saves is asked for at least.
pub const MORE: f64 = 0.05;
/// The least that is asked for, and the most.
pub const ASKED: [f64; 2] = [0.1, 0.6];

impl Goal {
    /// The goal where the best cheap single measure saves the first of these parts of what is lost,
    /// and the best one for all the money the second: halfway between them, so that no cheap one
    /// will do and a plan is needed, but one that can be found.
    #[must_use]
    pub fn set_by([cheap, dear]: [f64; 2]) -> Self {
        let cheap = cheap.max(0.0);
        let saving = ((cheap + dear) / 2.0).max(cheap + MORE);
        Self {
            saving: (saving * 100.0).round() / 100.0,
            ..GOAL
        }
        .within(ASKED)
    }

    /// Whether so much is cheap for this budget.
    #[must_use]
    pub fn is_cheap(&self, cost: u32) -> bool {
        cost <= self.budget / CHEAP
    }

    fn within(self, [least, most]: [f64; 2]) -> Self {
        let saving = self.saving.clamp(least, most);
        Self { saving, ..self }
    }
}

/// How a plan stands against the goal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    /// The part of the lost time that is saved.
    pub saved: f64,
    pub is_affordable: bool,
    pub saves_enough: bool,
    /// Whether as many arrive, one in a hundred more or less.
    pub all_arrive: bool,
    pub spares_motors: bool,
    pub spares_bicycles: bool,
    pub spares_riders: bool,
    pub spares_walkers: bool,
}

impl Standing {
    #[must_use]
    pub fn new(goal: &Goal, cost: u32, before: &Report, after: &Report) -> Self {
        let saved = 1.0 - after.all().lost() / before.all().lost().max(1.0);
        let spares = |before: f64, after: f64| after <= before * (1.0 + goal.grace) + 1.0;
        Self {
            saved,
            is_affordable: cost <= goal.budget,
            saves_enough: saved >= goal.saving,
            all_arrive: after.all().arrived_share() >= before.all().arrived_share() - 0.01,
            spares_motors: spares(before.motors().lost(), after.motors().lost()),
            spares_bicycles: spares(before.kinds[2].lost(), after.kinds[2].lost()),
            spares_riders: spares(before.kinds[3].lost(), after.kinds[3].lost()),
            spares_walkers: spares(before.on_foot.lost(), after.on_foot.lost()),
        }
    }

    /// Whether nobody pays for what the others gain.
    #[must_use]
    pub fn spares_everybody(&self) -> bool {
        self.spares_motors && self.spares_bicycles && self.spares_riders && self.spares_walkers
    }

    #[must_use]
    pub fn is_met(&self) -> bool {
        self.is_affordable && self.saves_enough && self.all_arrive && self.spares_everybody()
    }
}
