//! The same hour again with another plan. Two trials differ by the plan alone: that is how the
//! game says whether a change was worth it.

use std::sync::Arc;

use crate::demand::Demand;
use crate::measure::{Report, Strain};
use crate::plan::{District, Plan};
use crate::world::World;

/// What an hour came to.
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub report: Report,
    pub strain: Strain,
}

/// A trial under way. It is worked off a bit at a time, so that a page goes on meanwhile.
#[derive(Clone, Debug)]
pub struct Trial {
    world: World,
}

impl Trial {
    #[must_use]
    pub fn new(district: &Arc<District>, demand: &Arc<Demand>, plan: Plan) -> Self {
        Self {
            world: World::new(Arc::clone(district), Arc::clone(demand), plan),
        }
    }

    /// Goes on for at most `ticks`; the verdict once the hour is over.
    pub fn go_on(&mut self, ticks: u64) -> Option<Verdict> {
        for _ in 0..ticks {
            if self.world.is_over() {
                break;
            }
            self.world.tick();
        }
        self.world.is_over().then(|| Verdict {
            report: self.world.report(),
            strain: self.world.strain.clone(),
        })
    }

    /// How much of the hour is done.
    #[must_use]
    pub fn done(&self) -> f64 {
        self.world.tick as f64 / (self.world.demand.end * crate::vehicle::TICKS_PER_SECOND) as f64
    }

    /// The district with the plan's lanes.
    #[must_use]
    pub fn district(&self) -> &Arc<District> {
        &self.world.district
    }

    #[must_use]
    pub fn plan(&self) -> &Plan {
        &self.world.plan
    }
}

/// Runs the whole hour.
#[must_use]
pub fn run(district: &Arc<District>, demand: &Arc<Demand>, plan: Plan) -> Verdict {
    let mut trial = Trial::new(district, demand, plan);
    loop {
        if let Some(verdict) = trial.go_on(u64::MAX) {
            return verdict;
        }
    }
}
