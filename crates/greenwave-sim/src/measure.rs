//! What the hour was like: how long people took against an empty road, who arrived, where they
//! stood.

use serde::{Deserialize, Serialize};

use crate::network::{LinkId, Network};
use crate::vehicle::{Bound, Cause, Kind, TICKS_PER_SECOND, Vehicle};
use crate::world::{Course, World};

/// How those fared who took one kind of vehicle. Of a bus its riders count, not itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fared {
    /// How many wanted to set out by now, and how many have arrived.
    pub due: u32,
    pub arrived: u32,
    /// Seconds all of them have taken, those still on their way or waiting to set out included.
    pub taken: f64,
    /// Seconds the same ways take on empty roads, as far as they have got.
    pub empty: f64,
}

impl Fared {
    /// Seconds lost by each on the average.
    #[must_use]
    pub fn lost(&self) -> f64 {
        (self.taken - self.empty) / f64::from(self.due.max(1))
    }

    #[must_use]
    pub fn arrived_share(&self) -> f64 {
        f64::from(self.arrived) / f64::from(self.due.max(1))
    }

    fn add(&mut self, other: &Self) {
        self.due += other.due;
        self.arrived += other.arrived;
        self.taken += other.taken;
        self.empty += other.empty;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    /// By [`Kind`].
    pub kinds: [Fared; Kind::COUNT],
    /// Those who walk all the way.
    pub on_foot: Fared,
}

impl Report {
    #[must_use]
    pub fn new(world: &World) -> Self {
        let mut report = Self::default();
        let seconds = |ticks: u64| ticks as f64 / TICKS_PER_SECOND as f64;
        for ((trip, course), vehicle) in world
            .demand
            .trips
            .iter()
            .zip(&world.courses)
            .zip(&world.vehicles)
        {
            if trip.due >= world.tick {
                break;
            }
            if trip.run.is_some() {
                continue;
            }
            let fared = &mut report.kinds[trip.kind as usize];
            fared.due += 1;
            fared.taken += seconds(course.ended.unwrap_or(world.tick) - trip.due);
            if course.ended.is_some() {
                fared.arrived += 1;
                fared.empty += trip.empty;
            } else if let Some(me) = vehicle {
                // As much of the way as is done, by its length.
                let network = &world.district.network;
                let whole: f64 = me.route.iter().map(|link| network.link(*link).length).sum();
                let gone = me.done + me.at - me.begun_at;
                let last = me.route[me.route.len() - 1];
                let left = network.link(last).length - me.arrives_at;
                let all = (whole - me.begun_at - left).max(1.0);
                fared.empty += trip.empty * (gone / all).clamp(0.0, 1.0);
            }
        }
        report.kinds[Kind::Bus as usize] = Self::riders(world);
        report.on_foot = world.walkers_fared();
        report
    }

    /// How those fared who go by bus, from when they are at the stop: whoever waits longer than he
    /// would if the bus had the roads for itself loses that time too.
    fn riders(world: &World) -> Fared {
        let seconds = |ticks: u64| ticks as f64 / TICKS_PER_SECOND as f64;
        let network = &world.district.network;
        // How far those have come who sit in a bus, by the length of its links.
        let mut come = vec![0.0; world.demand.riders.len()];
        for me in world.vehicles.iter().flatten() {
            if let Some(run) = world.demand.trips[me.trip].run {
                for rider in &world.errands[run].aboard {
                    come[*rider] = me.done + me.at;
                }
            }
        }
        let places: Vec<Vec<f64>> = (network.plain.lines.iter())
            .map(|line| {
                let stops = line.stops.iter();
                let stops = stops.map(|stop| line.before(network, stop.leg) + stop.at);
                stops
                    .chain([line.before(network, line.way.len())])
                    .collect()
            })
            .collect();
        let mut fared = Fared::default();
        for ((rider, course), at) in world.demand.riders.iter().zip(&world.rides).zip(come) {
            if rider.due >= world.tick {
                continue;
            }
            fared.due += 1;
            fared.taken += seconds(course.ended.unwrap_or(world.tick) - rider.due);
            fared.empty += match course {
                Course { ended: Some(_), .. } => {
                    fared.arrived += 1;
                    rider.waits + rider.rides
                }
                Course { begun: Some(_), .. } => {
                    let places = &places[rider.line];
                    let on = rider.on.map_or(0.0, |stop| places[stop]);
                    let off = places[rider.off.unwrap_or(places.len() - 1)];
                    let share = (at - on) / (off - on).max(1.0);
                    rider.waits + rider.rides * share.clamp(0.0, 1.0)
                }
                _ => rider.waits.min(seconds(world.tick - rider.due)),
            };
        }
        fared
    }

    #[must_use]
    pub fn of(&self, kind: Kind) -> &Fared {
        &self.kinds[kind as usize]
    }

    /// Cars and lorries together.
    #[must_use]
    pub fn motors(&self) -> Fared {
        let mut both = self.kinds[0];
        both.add(&self.kinds[1]);
        both
    }

    #[must_use]
    pub fn all(&self) -> Fared {
        let mut all = self.motors();
        all.add(&self.kinds[2]);
        all.add(&self.kinds[3]);
        all.add(&self.on_foot);
        all
    }
}

/// Where the network strains, summed over the hour.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Strain {
    /// Seconds people stood on each link: in cars and lorries, on bicycles, and in buses. A bus counts
    /// by those who ride in it, and not while it is at its stop.
    pub stood: Vec<[f64; 3]>,
    /// The same by movement of the junction it leads to.
    pub movements: Vec<Vec<f64>>,
    /// The same by lane, all kinds together, as [`Network::lane`] numbers them.
    pub lanes: Vec<f64>,
    /// How much of the link's length its queue has reached at most.
    pub longest: Vec<f64>,
    /// Seconds its queue reached back to the junction before it.
    pub full: Vec<f64>,
    /// How many cars and lorries came to a junction and wanted to take each turn. Where several
    /// lanes lead the same way, the first of these turns has them all.
    pub came: Vec<u32>,
    /// Metres driven on each link in cars and lorries, and the seconds these took.
    pub driven: Vec<[f64; 2]>,
    /// Seconds they lost there against the limit, by what held them ([`Bound::ALL`]); the turn at
    /// its end counts as well.
    pub held: Vec<[f64; Bound::COUNT]>,
    /// Seconds they lost behind others, by what these waited for ([`Cause::ALL`]).
    pub behind: Vec<[f64; Cause::COUNT]>,
    /// Seconds people waited on foot at each crossing, and how many went over it.
    pub crossings: Vec<[f64; 2]>,
    /// Seconds those go round who would cross there if it were not too wide or too fast for them,
    /// and how many.
    pub shunned: Vec<[f64; 2]>,
}

impl Strain {
    #[must_use]
    pub fn new(network: &Network) -> Self {
        let links = network.links().len();
        Self {
            stood: vec![[0.0; 3]; links],
            movements: network
                .junctions
                .iter()
                .map(|junction| vec![0.0; junction.movements.len()])
                .collect(),
            lanes: vec![0.0; network.lanes],
            longest: vec![0.0; links],
            full: vec![0.0; links],
            came: vec![0; network.turns.len()],
            driven: vec![[0.0; 2]; links],
            held: vec![[0.0; Bound::COUNT]; links],
            behind: vec![[0.0; Cause::COUNT]; links],
            crossings: vec![[0.0; 2]; network.paths.crossings.len()],
            shunned: vec![[0.0; 2]; network.paths.crossings.len()],
        }
    }

    /// Notes somebody who stands on `link`. The caller knows the movement's junction by the link.
    pub fn stands(
        &mut self,
        link: LinkId,
        movement: Option<(usize, usize)>,
        kind: Kind,
        seconds: f64,
    ) {
        let whose = match kind {
            Kind::Car | Kind::Lorry => 0,
            Kind::Bicycle => 1,
            Kind::Bus => 2,
        };
        self.stood[link][whose] += seconds;
        if let Some((junction, movement)) = movement {
            self.movements[junction][movement] += seconds;
        }
    }

    /// Notes `me` in a car or lorry, driving for `seconds` where `allowed` would do.
    pub fn drives(&mut self, link: LinkId, me: &Vehicle, allowed: f64, seconds: f64) {
        let lost = seconds * (1.0 - me.speed / allowed).max(0.0);
        self.held[link][me.bound as usize] += lost;
        if me.bound == Bound::Behind {
            self.behind[link][me.cause as usize] += lost;
        }
    }

    /// Metres a second people drive at on a link on the average, the time they stand included.
    #[must_use]
    pub fn speed(&self, link: LinkId) -> Option<f64> {
        let [metres, seconds] = self.driven[link];
        (seconds > 0.0).then_some(metres / seconds)
    }

    /// What costs most time on a link, and which part of all that is lost there.
    #[must_use]
    pub fn worst(&self, link: LinkId) -> Option<(Bound, f64)> {
        let held = &self.held[link];
        let all: f64 = held.iter().sum();
        let worst = Bound::ALL
            .into_iter()
            .max_by(|a, b| held[*a as usize].total_cmp(&held[*b as usize]))?;
        (all > 1.0).then(|| (worst, held[worst as usize] / all))
    }

    pub fn reaches(&mut self, link: LinkId, share: f64, seconds: f64) {
        self.longest[link] = self.longest[link].max(share);
        if share > 0.9 {
            self.full[link] += seconds;
        }
    }
}
