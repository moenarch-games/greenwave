//! A session as the commands given, which is what a save is.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::demand::{Demand, Hour};
use crate::lesson::Lesson;
use crate::network::Plain;
use crate::plan::{Command, District, Plan};
use crate::scenario::{Bundled, GOAL, Goal};
use crate::world::World;

/// Raised whenever the same commands no longer give the same session.
pub const VERSION: u32 = 8;

/// The district a session is played in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Whereabouts {
    /// One of the game's own, by its name.
    Bundled(String),
    /// The place of a lesson, by the lesson's name.
    Lesson(String),
    /// A file of the player's, as the import left it: the save goes on without the file.
    Own(Box<Plain>),
}

impl Whereabouts {
    /// Opens the district.
    ///
    /// # Errors
    ///
    /// If the game has no such district.
    pub fn open(&self) -> Result<Arc<District>, String> {
        match self {
            Self::Bundled(id) => {
                let district = Bundled::find(id)
                    .ok_or("the save is from a district the game no longer has")?;
                Ok(district.open())
            }
            Self::Lesson(id) => {
                let lesson = Lesson::find(id).ok_or("the game no longer has this lesson")?;
                Ok(lesson.open())
            }
            Self::Own(plain) => Ok(Arc::new(District::new((**plain).clone()))),
        }
    }

    /// Who drives there in an hour.
    #[must_use]
    pub fn demand(&self, district: &District, hour: Hour, seed: u64) -> Arc<Demand> {
        match self {
            Self::Lesson(id) => match Lesson::find(id) {
                Some(lesson) => lesson.demand(district, seed),
                None => Arc::new(Demand::new(district, hour, seed, 1.0)),
            },
            _ => Arc::new(Demand::new(district, hour, seed, 1.0)),
        }
    }

    /// What is asked for there.
    #[must_use]
    pub fn goal(&self) -> Goal {
        match self {
            Self::Lesson(id) => Lesson::find(id).map_or(GOAL, Lesson::goal),
            _ => GOAL,
        }
    }
}

/// Everything needed to play a session again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub version: u32,
    pub place: Whereabouts,
    /// The hash of the network the session was played on.
    pub network: u64,
    pub hour: Hour,
    pub seed: u64,
    /// The plan the hour began with, and the commands given since, each with its tick.
    pub plan: Plan,
    pub commands: Vec<(u64, Command)>,
    /// The ticks played.
    pub ticks: u64,
}

/// An hour being played, and the record of how it came about.
#[derive(Clone, Debug)]
pub struct Session {
    pub world: World,
    pub place: Whereabouts,
    begun_with: Plan,
    commands: Vec<(u64, Command)>,
}

impl Session {
    /// # Errors
    ///
    /// If there is no such district.
    pub fn new(place: Whereabouts, hour: Hour, seed: u64) -> Result<Self, String> {
        let district = place.open()?;
        let demand = place.demand(&district, hour, seed);
        Ok(Self::of(place, district, demand, Plan::default()))
    }

    #[must_use]
    pub fn of(
        place: Whereabouts,
        district: Arc<District>,
        demand: Arc<Demand>,
        plan: Plan,
    ) -> Self {
        Self {
            world: World::new(district, demand, plan.clone()),
            place,
            begun_with: plan,
            commands: Vec::new(),
        }
    }

    /// Carries out `command` and records it.
    ///
    /// # Errors
    ///
    /// Why it cannot be carried out.
    pub fn apply(&mut self, command: Command) -> Result<(), String> {
        self.world.apply(&command)?;
        if command.is_built() {
            // The hour has begun again.
            self.begun_with = self.world.plan.clone();
            self.commands.clear();
        } else {
            self.commands.push((self.world.tick, command));
        }
        Ok(())
    }

    /// The hour from its beginning, with the plan as it is now.
    pub fn restart(&mut self) {
        let world = &self.world;
        *self = Self::of(
            self.place.clone(),
            Arc::clone(&world.district),
            Arc::clone(&world.demand),
            world.plan.clone(),
        );
    }

    #[must_use]
    pub fn record(&self) -> Record {
        Record {
            version: VERSION,
            place: self.place.clone(),
            network: self.world.district.hash,
            hour: self.world.demand.hour,
            seed: self.world.demand.seed,
            plan: self.begun_with.clone(),
            commands: self.commands.clone(),
            ticks: self.world.tick,
        }
    }

    /// Plays `record` again up to where it was taken.
    ///
    /// # Errors
    ///
    /// Why the record does not belong to this version of the game.
    pub fn resume(record: Record) -> Result<Self, String> {
        if record.version != VERSION {
            return Err("the save is from another version of the game".into());
        }
        let district = record.place.open()?;
        if district.hash != record.network {
            return Err("the save's district is not the one the game has now".into());
        }
        let plan = checked(&district, record.plan)?;
        let demand = record.place.demand(&district, record.hour, record.seed);
        let mut session = Self::of(record.place, district, demand, plan);
        for (tick, command) in record.commands {
            while session.world.tick < tick && !session.world.is_over() {
                session.world.tick();
            }
            session
                .apply(command)
                .map_err(|why| format!("the save is damaged: {why}"))?;
        }
        while session.world.tick < record.ticks && !session.world.is_over() {
            session.world.tick();
        }
        Ok(session)
    }
}

/// The plan if the district can be run by it. A save may have been changed by hand.
fn checked(district: &Arc<District>, plan: Plan) -> Result<Plan, String> {
    let damaged = |why: String| format!("the save is damaged: {why}");
    let lanes = plan.lanes.into_iter();
    let lanes = lanes.map(|(link, lanes)| (link, Some(lanes))).collect();
    let mut whole = Plan::default()
        .with(district, &Command::SetLanes { lanes })
        .map_err(damaged)?;
    for (crossing, help) in plan.helps {
        let help = Some(help);
        whole = whole
            .with(district, &Command::SetHelp { crossing, help })
            .map_err(damaged)?;
    }
    for (junction, control) in plan.controls {
        let control = Some(control);
        whole = whole
            .with(district, &Command::SetControl { junction, control })
            .map_err(damaged)?;
    }
    for (link, shut) in plan.shut {
        let (links, shut) = (vec![link], Some(shut));
        whole = whole
            .with(district, &Command::SetShut { links, shut })
            .map_err(damaged)?;
    }
    for (link, limit) in plan.limits {
        let links = vec![link];
        whole = whole
            .with(district, &Command::SetLimit { links, limit })
            .map_err(damaged)?;
    }
    Ok(whole)
}
