//! The traffic of an hour. [`World::tick`] is the only way time passes, [`World::apply`] the only
//! way the engineer reaches in.
//!
//! Every vehicle follows the one before it at a speed from which it can still stop (Krauss's rule,
//! without his random dawdling), changes lanes where its way asks for it or another lane is freer,
//! and goes over a junction only when the light, those with the right of way and the room behind
//! the junction let it. A queue that has filled a road therefore holds up the junction before it.

mod feet;

use std::cell::Cell;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use glam::DVec2;

use crate::bus;
use crate::controller::{Call, Shown};
use crate::demand::Demand;
use crate::foot::CrossingId;
use crate::geometry::along;
use crate::hash::{Hasher, Scatter};
use crate::measure::{Report, Strain};
use crate::network::{Conflict, Control, JunctionId, LinkId, Turn, TurnId, Use, Way};
use crate::plan::{Command, District, Plan, yields};
use crate::route::{HALTS, empty, unease};
use crate::signal::{Light, Programme, Runs};
pub use feet::{Button, Feet, Shows, Walker};

use crate::vehicle::{Bound, Cause, DT, Kind, Place, TICKS_PER_SECOND, Vehicle, arrives, turns};

/// Ticks between two looks at how long each road takes.
const LOOK: u64 = 120;
/// Seconds a road feels longer to those it is closed to: they take it only if there is no other
/// way to where they go.
const BARRED: f64 = 3_600.0;
/// How far ahead somebody plans his lane.
const FORESIGHT: f64 = 350.0;
/// Slower than this nobody goes: he stands.
const CREEPS: f64 = 0.1;
/// Slower than this, one counts as standing.
const STANDS: f64 = 0.5;
/// Ticks after which whoever stands at the front and may not go is no longer waited for.
const PATIENCE: u32 = 4;
/// Ticks after which slow traffic lets in whoever has waited so long, whatever the signs say.
const COURTESY: u32 = 30;
/// Metres a second below which traffic is so slow.
const SLOW: f64 = 4.0;
/// The speed at which one comes to a crossing where others may go first: 25 km/h. Interim: Q22 in
/// the decision atlas.
const LOOKS: f64 = 7.0;
/// Ticks somebody waits at the end of the wrong lane before he takes the way it leads.
const RESIGNS: u32 = 10;
/// Ticks after which he turns out of the wrong lane, where no other way leads there.
const CUTS: u32 = 30;
/// Seconds another way may take longer for somebody in the wrong lane to take it.
const DETOUR: f64 = 60.0;
/// Ticks somebody waits for room behind the junction before he looks for another way.
const TURNS_OFF: u32 = 90;
/// Ticks after which whoever stands gives back the way he was given and could not take.
const GIVES_BACK: u32 = 6;
/// Metres before the others' way at which one who turns left waits on the junction, and how far
/// his rear has to be on it for others to go past.
const BEFORE: f64 = 2.2;
const PAST: f64 = 2.0;
/// Ticks after which one who is stuck in the middle of a junction is driven round.
const STEERS: u32 = 60;
/// Seconds kept between oneself and whoever has the right of way.
const MARGIN: f64 = 1.0;
/// The same where one has to give way: nobody dares into a gap that only just fits.
const WARY: f64 = 2.5;
/// How somebody goes through a gap between those who go first, by where he comes from and goes to.
/// These hold the test junctions ([`crate::yard`]) to the book ([`crate::book`]); no district had a say.
const ONCOMING: Care = Care::new(1.0, 0.0);
const RIGHT: Care = Care::new(2.5, 3.3);
const THROUGH: Care = Care::new(3.8, 4.0);
const LEFT: Care = Care::new(3.8, 3.5);
/// Metres of the other lane that must be free to overtake a bicycle.
const FREE_AHEAD: f64 = 110.0;
/// Metres before the line within which vehicles are counted, and within which loops see them.
const COUNTED: f64 = 150.0;
const LOOPS: f64 = 45.0;
/// Metres before the line at which a bus says that it comes, and those it goes in a second on the
/// average until it is there.
const SAYS: f64 = 250.0;
const NEARS: f64 = 9.0;
/// Seconds a green waits for whoever comes next.
const STAYS: f64 = 2.5;
/// The ticks between two counts of who stands where.
const COUNT: u64 = 4;

/// When a trip began and ended, in ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Course {
    pub begun: Option<u64>,
    pub ended: Option<u64>,
}

/// What a bus is about.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Errand {
    /// The stop of its line it comes to next.
    pub next: usize,
    /// The tick until which it stands there.
    pub until: Option<u64>,
    /// Those who ride in it.
    pub aboard: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct World {
    pub district: Arc<District>,
    pub demand: Arc<Demand>,
    pub plan: Plan,
    pub tick: u64,
    /// By trip.
    pub vehicles: Vec<Option<Vehicle>>,
    pub courses: Vec<Course>,
    /// By the bus among those of the hour.
    pub errands: Vec<Errand>,
    /// Which trips are buses.
    buses: Vec<usize>,
    /// By rider: when he got on and off.
    pub rides: Vec<Course>,
    /// Who comes to each stop of a line and has not got on, in the order they come.
    queues: BTreeMap<(usize, usize), VecDeque<usize>>,
    /// The vehicles on every lane and turn, the foremost first.
    pub on_lane: Vec<Vec<usize>>,
    pub on_turn: Vec<Vec<usize>>,
    /// Those who have the way for a turn and are not on it yet.
    claims: Vec<Vec<usize>>,
    /// Metres of vehicles that have the way into a lane and are not in it yet, those of cars and
    /// lorries and those of bicycles, which keep to the kerb.
    inbound: [Vec<f64>; 2],
    /// Those who want to set out and find no room, by link and whether they ride.
    waiting: BTreeMap<(LinkId, bool), VecDeque<usize>>,
    next_trip: usize,
    /// The limits in metres a second.
    limits: Vec<f64>,
    /// Whether the turn has to let the other of each of its conflicts go.
    yielding: Vec<Vec<bool>>,
    /// Whether one comes to the turn slowly to look, since others may go first and no signal says
    /// whether they come.
    looks: Vec<bool>,
    /// Whether one on the turn has to let somebody go who may go at the same time. Whoever has red then
    /// does not count.
    defers: Vec<bool>,
    /// How those with an engine give way on the turn to those from other roads.
    cares: Vec<Care>,
    /// By lane, the tick at which the last with an engine went over its line.
    gone: Vec<u64>,
    /// Seconds a link has taken lately; what people know when they choose their way.
    taken: Vec<f64>,
    /// The same with what is only said to some, by [`Kind`].
    cost: [Vec<f64>; Kind::COUNT],
    /// When each vehicle entered the link it is on.
    entered: Vec<u64>,
    /// What the signals of each junction show, where there are any.
    shown: Vec<Shown>,
    /// The speed somebody is asked to keep to let another in, this tick.
    asked: Vec<(usize, f64)>,
    pub feet: Feet,
    pub strain: Strain,
}

/// What one who gives way to others leaves between himself and them.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Care {
    /// Seconds from when he is over their way until the next of them is there.
    spare: f64,
    /// Seconds after the one before him at which he is over the line at the soonest: he has to come
    /// up to it and look for himself.
    after: f64,
}

impl Care {
    const fn new(spare: f64, after: f64) -> Self {
        Self { spare, after }
    }
}

/// Why somebody at a junction has to wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Somebody before him in the lane, or on the way over the junction.
    Behind,
    /// His lane does not lead where he wants to go.
    Lane,
    Light,
    /// The stop sign.
    Halt,
    /// This trip's vehicle crosses his way.
    Crossing(usize),
    /// The road behind the junction is full.
    Room(LinkId),
    /// People who cross on foot.
    Foot(CrossingId),
}

impl Hold {
    /// What a queue behind him waits for, if he wants to go `way`.
    fn cause(self, way: Way) -> Cause {
        match self {
            Self::Behind => Cause::None,
            Self::Lane => Cause::Lane,
            Self::Light => Cause::Red,
            Self::Room(_) => Cause::Full,
            Self::Foot(_) => Cause::Foot,
            Self::Halt | Self::Crossing(_) => match way {
                Way::Right => Cause::Right,
                Way::Through => Cause::Through,
                Way::Left | Way::Back => Cause::Left,
            },
        }
    }
}

/// How somebody goes on in a tick.
struct Pace {
    speed: f64,
    bound: Bound,
    passing: bool,
}

/// The most somebody may go at, and what says so.
struct Most {
    speed: f64,
    bound: Bound,
}

impl Most {
    fn bind(&mut self, speed: f64, bound: Bound) {
        if speed < self.speed {
            *self = Self { speed, bound };
        }
    }
}

/// Somebody who comes to a junction and wants the way.
struct Ask {
    trip: usize,
    turn: TurnId,
    /// Metres to where the turn begins.
    ahead: f64,
    waits: bool,
    stood: u32,
    /// Slow traffic lets him in.
    is_let: bool,
}

impl World {
    #[must_use]
    pub fn new(district: Arc<District>, demand: Arc<Demand>, plan: Plan) -> Self {
        let district = district.marked(&plan);
        let network = &district.network;
        let (links, turns, trips) = (
            network.links().len(),
            network.turns.len(),
            demand.trips.len(),
        );
        let mut errands = vec![Errand::default(); demand.runs.len()];
        let mut queues: BTreeMap<(usize, usize), VecDeque<usize>> = BTreeMap::new();
        for (number, rider) in demand.riders.iter().enumerate() {
            match rider.on {
                None => errands[rider.run].aboard.push(number),
                Some(stop) => {
                    let queue = queues.entry((rider.line, stop)).or_default();
                    queue.push_back(number);
                }
            }
        }
        for queue in queues.values_mut() {
            let queue = queue.make_contiguous();
            queue.sort_by_key(|rider| (demand.riders[*rider].due, *rider));
        }
        let mut world = Self {
            tick: 0,
            buses: (0..trips)
                .filter(|trip| demand.trips[*trip].run.is_some())
                .collect(),
            errands,
            rides: vec![Course::default(); demand.riders.len()],
            queues,
            vehicles: vec![None; trips],
            courses: vec![Course::default(); trips],
            on_lane: vec![Vec::new(); network.lanes],
            on_turn: vec![Vec::new(); turns],
            claims: vec![Vec::new(); turns],
            inbound: [vec![0.0; network.lanes], vec![0.0; network.lanes]],
            waiting: BTreeMap::new(),
            next_trip: 0,
            limits: vec![0.0; links],
            yielding: vec![Vec::new(); turns],
            looks: vec![false; turns],
            defers: vec![false; turns],
            cares: vec![Care::new(WARY, 0.0); turns],
            gone: vec![0; network.lanes],
            taken: vec![0.0; links],
            cost: [(); Kind::COUNT].map(|()| vec![0.0; links]),
            entered: vec![0; trips],
            shown: vec![Shown::default(); network.junctions.len()],
            asked: Vec::new(),
            feet: Feet::default(),
            strain: Strain::new(network),
            district,
            demand,
            plan,
        };
        world.feet = Feet::new(&world);
        world.set_limits();
        for link in 0..links {
            world.taken[link] = empty(&world.district.network, Kind::Car, link, world.limits[link]);
        }
        for junction in 0..world.district.network.junctions.len() {
            world.set_right_of_way(junction);
        }
        world.learn();
        world.run_signals();
        world
    }

    /// Whether the hour is over and can be judged.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.tick >= self.demand.end * TICKS_PER_SECOND
    }

    /// The half second of the day, which signals run by.
    #[must_use]
    pub fn clock(&self) -> u64 {
        self.demand.hour.begins() * TICKS_PER_SECOND + self.tick
    }

    #[must_use]
    pub fn report(&self) -> Report {
        Report::new(self)
    }

    /// Carries out `command` at once; if it changes a road, the hour begins again.
    ///
    /// # Errors
    ///
    /// Why it cannot be.
    pub fn apply(&mut self, command: &Command) -> Result<(), String> {
        self.plan = self.plan.with(&self.district, command)?;
        match command {
            Command::SetControl { junction, .. } => {
                self.set_right_of_way(*junction);
                self.shown[*junction] = Shown::default();
                self.show_by_clock(*junction);
            }
            Command::SetLimit { .. } => {
                self.set_limits();
                self.learn();
            }
            // Whoever is on the way already goes on as he meant to.
            Command::SetShut { .. } => self.learn(),
            Command::SetLanes { .. } | Command::SetHelp { .. } => {
                let (district, demand) = (Arc::clone(&self.district), Arc::clone(&self.demand));
                *self = Self::new(district, demand, self.plan.clone());
            }
        }
        Ok(())
    }

    fn set_limits(&mut self) {
        for link in 0..self.limits.len() {
            self.limits[link] = self.plan.goes(&self.district, link);
        }
    }

    fn set_right_of_way(&mut self, junction: JunctionId) {
        self.set_walks(junction);
        let network = &self.district.network;
        let control = self.plan.control(&self.district, junction);
        for turn in &network.junctions[junction].turns {
            let one = &network.turns[*turn];
            self.yielding[*turn] = one
                .conflicts
                .iter()
                .map(|conflict| yields(network, control, one, &network.turns[conflict.with]))
                .collect();
            let has_green_too = |other: &Turn| match control {
                Control::Signals(programme) => programme.phases.iter().any(|phase| {
                    [one.movement, other.movement]
                        .iter()
                        .all(|movement| phase.green & (1 << movement) != 0)
                }),
                _ => true,
            };
            self.defers[*turn] = one
                .conflicts
                .iter()
                .zip(&self.yielding[*turn])
                .any(|(conflict, yields)| *yields && has_green_too(&network.turns[conflict.with]));
            let is_open = !matches!(control, Control::Signals(_));
            self.looks[*turn] = is_open
                && one
                    .conflicts
                    .iter()
                    .zip(&self.yielding[*turn])
                    .any(|(conflict, yields)| {
                        *yields && network.turns[conflict.with].from != one.from
                    });
            let is_first = match control {
                Control::Signals(_) => true,
                Control::Priority { major, .. } => major.contains(&one.from),
                Control::RightFirst => false,
            };
            self.cares[*turn] = match one.way {
                _ if one.cycles => Care::new(WARY, 0.0),
                _ if is_first => ONCOMING,
                Way::Right => RIGHT,
                Way::Through => THROUGH,
                Way::Left | Way::Back => LEFT,
            };
        }
    }

    /// How fast one goes over a turn by its bend, or by looking out for those who go first.
    fn rounds(&self, kind: Kind, turn: TurnId) -> (f64, Bound) {
        let bend = kind.round(self.district.network.turns[turn].radius);
        if self.looks[turn] && LOOKS < bend {
            (LOOKS, Bound::Look)
        } else {
            (bend, Bound::Turn)
        }
    }

    /// Puts what the roads have taken lately into what people choose their way by.
    fn learn(&mut self) {
        let network = &self.district.network;
        for link in 0..self.limits.len() {
            let alone = empty(network, Kind::Car, link, self.limits[link]);
            // A queue that does not move is seen before anybody has come through it.
            let first = network.link(link).car_lanes().filter_map(|lane| {
                let first = *self.on_lane[network.lane(link, lane)].first()?;
                Some((self.tick - self.entered[first]) as f64 / TICKS_PER_SECOND as f64)
            });
            let longest = first.fold(0.0, f64::max);
            let motors = self.taken[link].max(alone).max(longest);
            // Where hardly a car comes, nobody rides a longer way to be out of theirs.
            let is_quiet = self.plan.bars(link, Kind::Car);
            let feels = if is_quiet {
                1.0
            } else {
                unease(network, link, self.limits[link])
            };
            let rides = empty(network, Kind::Bicycle, link, self.limits[link]) * feels;
            let costs = [
                (Kind::Car, motors),
                (Kind::Lorry, motors),
                (Kind::Bicycle, rides),
                (Kind::Bus, motors),
            ];
            for (kind, seconds) in costs {
                let barred = if self.plan.bars(link, kind) {
                    BARRED
                } else {
                    0.0
                };
                self.cost[kind as usize][link] = seconds + barred;
            }
        }
    }

    pub fn tick(&mut self) {
        if self.tick.is_multiple_of(LOOK) {
            self.learn();
        }
        self.run_signals();
        self.set_out();
        self.go_on_foot();
        self.change_lanes();
        self.give_way();
        self.drive();
        self.call_at_stops();
        if self.tick.is_multiple_of(COUNT) {
            self.count();
        }
        self.tick += 1;
    }

    fn vehicle(&self, trip: usize) -> &Vehicle {
        self.vehicles[trip]
            .as_ref()
            .expect("whoever is in a list is on the road")
    }

    fn vehicle_mut(&mut self, trip: usize) -> &mut Vehicle {
        self.vehicles[trip]
            .as_mut()
            .expect("whoever is in a list is on the road")
    }

    // Signals.

    fn show_by_clock(&mut self, junction: JunctionId) {
        if let Control::Signals(programme) = self.plan.control(&self.district, junction)
            && programme.runs == Runs::Fixed
        {
            // Whoever knows of buses begins in step with the clock as well.
            self.shown[junction] = Shown::by_clock(programme, self.clock());
        }
    }

    fn run_signals(&mut self) {
        let district = Arc::clone(&self.district);
        let mut coming = None;
        for junction in 0..district.network.junctions.len() {
            let Control::Signals(programme) = self.plan.control(&district, junction) else {
                continue;
            };
            if programme.runs == Runs::Fixed && !programme.buses {
                self.shown[junction] = Shown::by_clock(programme, self.clock());
                continue;
            }
            let mut calls = self.calls(junction, programme.buses);
            if programme.buses {
                let said = coming.get_or_insert_with(|| self.buses_coming());
                for (_, movement, seconds) in said.iter().filter(|(at, ..)| *at == junction) {
                    let call = &mut calls[*movement];
                    call.is_wanted = true;
                    call.bus = Some(call.bus.map_or(*seconds, |other| other.min(*seconds)));
                }
            }
            let now = self.clock();
            let afoot = self.afoot(junction);
            self.shown[junction].tick(programme, &calls, &afoot, now);
        }
    }

    /// The buses that come to a signal and have no stop before it: the junction, the movement and
    /// the seconds until they are at the line.
    fn buses_coming(&self) -> Vec<(JunctionId, usize, f64)> {
        let network = &self.district.network;
        let long = |link: LinkId| network.link(link).length;
        let mut coming = Vec::new();
        for trip in &self.buses {
            let Some(me) = &self.vehicles[*trip] else {
                continue;
            };
            let stop = self.stop(me).map(|(leg, _)| leg);
            let (mut leg, mut ahead) = match me.place {
                Place::Link(link, _) => (me.leg, long(link) - me.at),
                Place::Turn(turn) => {
                    let turn = &network.turns[turn];
                    (me.leg + 1, turn.length - me.at + long(turn.to))
                }
            };
            while ahead < SAYS && leg + 1 < me.route.len() && stop.is_none_or(|stop| stop > leg) {
                let turns = network.onward[me.route[leg]].iter().flatten();
                let mut turns = turns.map(|turn| &network.turns[*turn]);
                let goes = |turn: &&Turn| turn.to == me.route[leg + 1] && turn.takes(me.kind);
                let Some(turn) = turns.find(goes) else {
                    break;
                };
                coming.push((turn.junction, turn.movement, ahead.max(0.0) / NEARS));
                leg += 1;
                ahead += turn.length + long(me.route[leg]);
            }
        }
        coming
    }

    /// Who is there for each movement of a junction, as loops in the road would tell. Where signals
    /// know of `buses`, one that has no stop before the line counts as many as ride in it.
    fn calls(&self, junction: JunctionId, buses: bool) -> Vec<Call> {
        let network = &self.district.network;
        let place = &network.junctions[junction];
        let mut calls = vec![Call::default(); place.movements.len()];
        for from in &place.arriving {
            let link = network.link(*from);
            for lane in 0..link.lanes.len() {
                for trip in &self.on_lane[network.lane(*from, lane)] {
                    let me = self.vehicle(*trip);
                    let left = link.length - me.at;
                    if left > COUNTED {
                        break;
                    }
                    let Some(turn) = self.first_turn(*from, me) else {
                        continue;
                    };
                    let call = &mut calls[network.turns[turn].movement];
                    call.pressure += if buses && me.kind == Kind::Bus {
                        let stops = self.stop(me).is_some_and(|(leg, _)| leg == me.leg);
                        if stops {
                            0.0
                        } else {
                            self.people(me).max(1) as f64
                        }
                    } else {
                        1.0
                    };
                    let near = left < LOOPS;
                    call.is_wanted |= near;
                    call.is_coming |= near && left < 8.0 + STAYS * me.speed;
                }
            }
        }
        // Whoever stands on a road already keeps others from going there.
        for (movement, call) in place.movements.iter().zip(&mut calls) {
            let mut to: Vec<LinkId> = movement
                .turns
                .iter()
                .map(|turn| network.turns[*turn].to)
                .collect();
            to.sort_unstable();
            to.dedup();
            let count = to.len().max(1) as f64;
            let behind: usize = to
                .iter()
                .flat_map(|link| (0..network.link(*link).lanes.len()).map(|lane| (*link, lane)))
                .map(|(link, lane)| {
                    let list = &self.on_lane[network.lane(link, lane)];
                    let slow = list.iter().filter(|trip| self.vehicle(**trip).speed < SLOW);
                    slow.count()
                })
                .sum();
            call.pressure = (call.pressure - behind as f64 / count).max(0.0);
        }
        calls
    }

    /// The first turn by which `me` could go on from `link`.
    fn first_turn(&self, link: LinkId, me: &Vehicle) -> Option<TurnId> {
        let network = &self.district.network;
        let next = me.route.get(me.leg + 1)?;
        network.onward[link].iter().flatten().copied().find(|turn| {
            let turn = &network.turns[*turn];
            turn.to == *next && turn.takes(me.kind)
        })
    }

    fn lit(&self, junction: JunctionId, programme: &Programme, movement: usize) -> Light {
        self.shown[junction].light(programme, movement)
    }

    // Setting out.

    fn set_out(&mut self) {
        while let Some(trip) = self.demand.trips.get(self.next_trip)
            && trip.due <= self.tick
        {
            let key = (trip.from, trip.kind.is_bicycle());
            self.waiting
                .entry(key)
                .or_default()
                .push_back(self.next_trip);
            self.next_trip += 1;
        }
        let keys: Vec<_> = self.waiting.keys().copied().collect();
        for key in keys {
            while let Some(&trip) = self.waiting[&key].front() {
                if !self.enter(trip) {
                    break;
                }
                self.waiting
                    .get_mut(&key)
                    .expect("it was there")
                    .pop_front();
            }
            if self.waiting[&key].is_empty() {
                self.waiting.remove(&key);
            }
        }
    }

    /// How many wait to set out.
    #[must_use]
    pub fn waiting(&self) -> usize {
        self.waiting.values().map(VecDeque::len).sum()
    }

    fn enter(&mut self, number: usize) -> bool {
        let trip = &self.demand.trips[number];
        let network = &self.district.network;
        let kind = trip.kind;
        // Whoever lives on a street that has become one-way sets out the other way.
        let open = |link: LinkId, at: f64| match network.open_for(link, kind) {
            Some(open) if open != link => (open, network.link(link).length - at),
            _ => (link, at),
        };
        let (from, begun_at) = open(trip.from, trip.leaves_at);
        let (to, arrives_at) = open(trip.to, trip.arrives_at);
        let link = network.link(from);
        let at = begun_at.max(kind.length());
        let from_gate = trip.leaves_at == 0.0;
        // Whoever sets out from a house does so at the kerb.
        let lanes: Vec<usize> = if kind.is_bicycle() {
            link.cycle_lane().into_iter().collect()
        } else if from_gate {
            link.lanes_for(kind).collect()
        } else {
            link.full_lanes().take(1).collect()
        };
        let mut best: Option<(f64, usize, f64)> = None;
        for lane in lanes {
            let list = &self.on_lane[network.lane(from, lane)];
            let place = list.partition_point(|other| self.vehicle(*other).at > at);
            let mut room = f64::MAX;
            let mut speed = if from_gate {
                self.limits[from].min(kind.fastest())
            } else {
                0.0
            };
            if let Some(other) = place.checked_sub(1).map(|index| self.vehicle(list[index])) {
                room = other.rear() - at - kind.gap();
                speed = speed.min(kind.safe(room, other.kind, other.speed));
            }
            if let Some(other) = list.get(place).map(|other| self.vehicle(*other)) {
                let gap = at - kind.length() - other.at;
                if gap < 1.0 || other.kind.safe(gap, kind, speed) < other.speed - 1.0 {
                    continue;
                }
            }
            if room > 0.5 && best.is_none_or(|(most, ..)| room > most) {
                best = Some((room, lane, speed));
            }
        }
        let Some((_, lane, speed)) = best else {
            return false;
        };
        let route = if let Some(run) = trip.run {
            let line = &self.demand.runs[run].line;
            network.plain.lines[*line].way.clone()
        } else {
            let cost = &self.cost[kind as usize];
            let Some((route, _)) = self.district.chart.way(kind, from, to, cost) else {
                return true;
            };
            route
        };
        let mut scatter = Scatter::new(self.demand.seed ^ number as u64, 3);
        let haste = if kind.is_bicycle() {
            scatter.between(0.8, 1.2)
        } else {
            scatter.between(0.92, 1.06)
        };
        let lanes = self.lanes_ahead(kind, &route, 0);
        self.vehicles[number] = Some(Vehicle {
            trip: number,
            kind,
            haste,
            route,
            leg: 0,
            place: Place::Link(from, lane),
            at,
            begun_at,
            arrives_at,
            speed,
            brakes: false,
            granted: Vec::new(),
            stood: 0,
            woken: kind.wakes(),
            came_by: None,
            bound: Bound::Free,
            cause: Cause::None,
            waits_at: None,
            lanes,
            settled: 0,
            has_let: false,
            passing: false,
            done: 0.0,
        });
        self.courses[number].begun = Some(self.tick);
        self.entered[number] = self.tick;
        if let Some(run) = self.demand.trips[number].run {
            for rider in &self.errands[run].aboard {
                self.rides[*rider].begun = Some(self.tick);
            }
            self.keep_to_the_stop(number);
        }
        let list = self.district.network.lane(from, lane);
        self.on_lane[list].push(number);
        self.sort_lane(list);
        self.comes(from, number);
        true
    }

    // Bus stops.

    /// The stop a bus comes to next: the leg of its way and metres along it.
    fn stop(&self, me: &Vehicle) -> Option<(usize, f64)> {
        let run = self.demand.trips[me.trip].run?;
        let line = &self.district.network.plain.lines[self.demand.runs[run].line];
        let stop = line.stops.get(self.errands[run].next)?;
        Some((stop.leg, stop.at))
    }

    /// Metres to the next stop, as far as nothing but the road lies before it.
    fn to_stop(&self, me: &Vehicle) -> Option<f64> {
        let (stops, at) = self.stop(me)?;
        let network = &self.district.network;
        let long = |link: LinkId| network.link(link).length;
        let mut leg = me.leg;
        let mut ahead = match me.place {
            Place::Link(..) if leg == stops => return Some(at - me.at),
            Place::Link(link, _) => long(link) - me.at,
            Place::Turn(turn) => {
                let turn = &network.turns[turn];
                leg += 1;
                if leg == stops {
                    return Some(turn.length - me.at + at);
                }
                turn.length - me.at + long(turn.to)
            }
        };
        for turn in &me.granted {
            let turn = &network.turns[*turn];
            leg += 1;
            if leg == stops {
                return Some(ahead + turn.length + at);
            }
            ahead += turn.length + long(turn.to);
        }
        None
    }

    /// Whether a bus stands at its stop.
    #[must_use]
    pub fn calls_here(&self, me: &Vehicle) -> bool {
        let run = self.demand.trips[me.trip].run;
        run.is_some_and(|run| self.errands[run].until.is_some())
    }

    /// How many people a vehicle carries.
    #[must_use]
    pub fn people(&self, me: &Vehicle) -> usize {
        let run = self.demand.trips[me.trip].run;
        run.map_or(1, |run| self.errands[run].aboard.len())
    }

    /// Before its stop a bus keeps to the lane at the kerb, behind it to those that lead on.
    fn keep_to_the_stop(&mut self, trip: usize) {
        let me = self.vehicle(trip);
        let leg = match me.place {
            Place::Link(..) => me.leg,
            Place::Turn(_) => return,
        };
        let link = self.district.network.link(me.route[leg]);
        let lanes = match self.stop(me) {
            Some((stops, _)) if stops == leg => {
                link.lanes_for(me.kind).next().map_or(0, |lane| 1 << lane)
            }
            _ => self.lanes_ahead(me.kind, &me.route, leg),
        };
        self.vehicle_mut(trip).lanes = lanes;
    }

    /// Opens the doors of the buses that have come to a stop, and lets those go that are done.
    fn call_at_stops(&mut self) {
        for trip in 0..self.next_trip {
            let Some(run) = self.demand.trips[trip].run else {
                continue;
            };
            let Some(me) = &self.vehicles[trip] else {
                continue;
            };
            match self.errands[run].until {
                Some(until) if self.tick >= until => {
                    // Whoever came running gets on too.
                    self.board(run);
                    let errand = &mut self.errands[run];
                    errand.until = None;
                    errand.next += 1;
                    self.vehicle_mut(trip).stood = 0;
                    self.keep_to_the_stop(trip);
                }
                Some(_) => {}
                None => {
                    let is_there = matches!(me.place, Place::Link(..))
                        && self.to_stop(me).is_some_and(|metres| metres < HALTS + 0.05);
                    if is_there {
                        let stop = self.errands[run].next;
                        let (now, riders) = (self.tick + 1, &self.demand.riders);
                        let rides = &mut self.rides;
                        let mut off = 0;
                        self.errands[run].aboard.retain(|rider| {
                            let leaves = riders[*rider].off == Some(stop);
                            if leaves {
                                rides[*rider].ended = Some(now);
                                off += 1;
                            }
                            !leaves
                        });
                        let on = self.board(run);
                        let ticks = bus::stands(on, off) * TICKS_PER_SECOND as f64;
                        self.errands[run].until = Some(self.tick + ticks.round() as u64);
                        self.vehicle_mut(trip).speed = 0.0;
                    }
                }
            }
        }
    }

    /// Lets everybody get on who waits where a bus stands; how many there are.
    fn board(&mut self, run: usize) -> usize {
        let errand = &mut self.errands[run];
        let place = (self.demand.runs[run].line, errand.next);
        let Some(queue) = self.queues.get_mut(&place) else {
            return 0;
        };
        let before = errand.aboard.len();
        while let Some(rider) = queue.pop_front_if(|one| self.demand.riders[*one].due <= self.tick)
        {
            self.rides[rider].begun = Some(self.tick);
            errand.aboard.push(rider);
        }
        errand.aboard.len() - before
    }

    /// Notes who has come onto a link and where he wants to go from there.
    fn comes(&mut self, link: LinkId, trip: usize) {
        let me = self.vehicle(trip);
        if !me.kind.is_bicycle()
            && let Some(turn) = self.first_turn(link, me)
        {
            self.strain.came[turn] += 1;
        }
    }

    fn sort_lane(&mut self, lane: usize) {
        // Nearly in order already, and whoever is level stays where he was.
        let vehicles = &self.vehicles;
        let at = |trip: &usize| vehicles[*trip].as_ref().map_or(0.0, |vehicle| vehicle.at);
        self.on_lane[lane].sort_by(|a, b| at(b).total_cmp(&at(a)));
    }

    // Lanes.

    /// The lanes of the link at `leg` from which the rest of the route can be driven, one bit each.
    fn lanes_ahead(&self, kind: Kind, route: &[LinkId], leg: usize) -> u32 {
        let network = &self.district.network;
        let link = network.link(route[leg]);
        if kind.is_bicycle() {
            return link.cycle_lane().map_or(0, |lane| 1 << lane);
        }
        let all = |link: LinkId| {
            let lanes = network.link(link).lanes_for(kind);
            lanes.fold(0_u32, |bits, lane| bits | 1 << lane)
        };
        let mut last = leg;
        let mut seen = link.length;
        while last + 1 < route.len() && last < leg + 5 && (last == leg || seen < FORESIGHT) {
            last += 1;
            seen += network.link(route[last]).length;
        }
        let mut good = all(route[last]);
        for at in (leg..last).rev() {
            let good_there = self.leads_into(route[at + 1], good);
            let onward = &network.onward[route[at]];
            let leads = |good: u32| {
                (0..onward.len())
                    .filter(|lane| {
                        onward[*lane].iter().any(|turn| {
                            let turn = &network.turns[*turn];
                            turn.takes(kind)
                                && turn.to == route[at + 1]
                                && good & (1 << turn.to_lane) != 0
                        })
                    })
                    .fold(0_u32, |bits, lane| bits | 1 << lane)
            };
            let best = leads(good_there);
            good = if best == 0 { leads(u32::MAX) } else { best };
        }
        if good == 0 { all(route[leg]) } else { good }
    }

    /// The same lanes for somebody who comes onto the link: into a short one he gets from the lane
    /// beside it.
    fn leads_into(&self, link: LinkId, good: u32) -> u32 {
        let lanes = &self.district.network.link(link).lanes;
        match lanes.last() {
            Some(lane) if lane.short.is_some() && good & 1 << (lanes.len() - 1) != 0 => {
                good | 1 << (lanes.len() - 2)
            }
            _ => good,
        }
    }

    fn change_lanes(&mut self) {
        self.asked.clear();
        let district = Arc::clone(&self.district);
        let network = &district.network;
        for (id, link) in network.links().iter().enumerate() {
            // Those for buses among them: who may not go there has them not among his own.
            let lanes: Vec<usize> = (0..link.lanes.len())
                .filter(|lane| link.lanes[*lane].of != Use::Bicycles)
                .collect();
            if lanes.len() < 2 {
                continue;
            }
            for (index, lane) in lanes.iter().enumerate() {
                let list = network.lane(id, *lane);
                let mut place = 0;
                while place < self.on_lane[list].len() {
                    let trip = self.on_lane[list][place];
                    let is_gone = self.try_lanes(id, &lanes, index, place)
                        && self.on_lane[list].get(place) != Some(&trip);
                    place += usize::from(!is_gone);
                }
            }
        }
    }

    /// Lets the vehicle at `place` of a lane move over if it should and can; whether it did.
    fn try_lanes(&mut self, link: LinkId, lanes: &[usize], index: usize, place: usize) -> bool {
        let network = &self.district.network;
        let list = network.lane(link, lanes[index]);
        let trip = self.on_lane[list][place];
        let me = self.vehicle(trip);
        if me.kind.is_bicycle() || !me.granted.is_empty() {
            return false;
        }
        let good = |index: usize| me.lanes & (1 << lanes[index]) != 0;
        let left = network.link(link).length - me.at;
        let is_wrong = !good(index);
        if !is_wrong && me.settled > 0 {
            let me = self.vehicle_mut(trip);
            me.settled -= 1;
            return false;
        }
        let ahead = |list: &[usize], place: usize| place.checked_sub(1).map(|at| list[at]);
        let mut wishes: Vec<usize> = Vec::new();
        if is_wrong {
            let nearest = (0..lanes.len())
                .filter(|to| good(*to))
                .min_by_key(|to| to.abs_diff(index));
            let Some(to) = nearest else { return false };
            wishes.push(if to > index { index + 1 } else { index - 1 });
        } else {
            // Another lane has to be worth it.
            let want = self.limits[link].min(me.kind.fastest()) * me.haste;
            let list_here = &self.on_lane[list];
            let Some(before) = ahead(list_here, place).map(|other| self.vehicle(other)) else {
                return false;
            };
            if before.speed > want - 2.0 || before.rear() - me.at > 45.0 {
                return false;
            }
            let count_here = place;
            for to in [index + 1, index.wrapping_sub(1)] {
                if to >= lanes.len() || !good(to) {
                    continue;
                }
                let there = &self.on_lane[network.lane(link, lanes[to])];
                let slot = there.partition_point(|other| self.vehicle(*other).at > me.at);
                let better = match ahead(there, slot).map(|other| self.vehicle(other)) {
                    None => true,
                    Some(other) if before.speed < STANDS => {
                        slot + 2 <= count_here || other.speed > 3.0
                    }
                    Some(other) => {
                        other.speed > before.speed + 1.5 || other.rear() > before.rear() + 40.0
                    }
                };
                if better {
                    wishes.push(to);
                }
            }
        }
        let mut asked = None;
        for to in wishes {
            let there = network.lane(link, lanes[to]);
            // A short lane is there only for its length.
            if me.at - me.kind.length() / 2.0 < network.link(link).begins(lanes[to]) {
                continue;
            }
            let slot = self.on_lane[there].partition_point(|other| self.vehicle(*other).at > me.at);
            // Near the end of the wrong lane one squeezes in.
            let presses = is_wrong && left < 60.0;
            let front = ahead(&self.on_lane[there], slot).map(|other| self.vehicle(other));
            let behind = self.on_lane[there].get(slot).copied();
            let front_fits = front.is_none_or(|other| {
                let gap = other.rear() - me.at;
                gap > if presses { 0.5 } else { me.kind.gap() }
                    && me.kind.safe(gap, other.kind, other.speed)
                        > me.speed - if presses { 4.0 } else { 1.0 }
            });
            let comes = match behind {
                Some(_) => None,
                None => self.comes_into(link, lanes[to]),
            };
            let behind = behind
                .map(|other| (other, self.vehicle(other).at))
                .or(comes.map(|(other, ahead)| (other, -ahead)));
            let behind_fits = behind.is_none_or(|(other, at)| {
                let other = self.vehicle(other);
                // Each lets one in, no more.
                if is_wrong && other.has_let && other.speed < SLOW {
                    return false;
                }
                let gap = me.rear() - at;
                gap > if presses { 0.5 } else { other.kind.gap() }
                    && other.kind.safe(gap, me.kind, me.speed)
                        > other.speed - if presses { 3.0 } else { 1.0 }
            });
            if front_fits && behind_fits {
                if is_wrong
                    && let Some((other, at)) = behind
                    && at > me.rear() - 15.0
                {
                    self.vehicle_mut(other).has_let = true;
                }
                let me = self.vehicle_mut(trip);
                me.place = Place::Link(link, lanes[to]);
                me.settled = 10;
                me.passing = false;
                self.on_lane[list].remove(place);
                self.on_lane[there].insert(slot, trip);
                return true;
            }
            if is_wrong
                && left < 90.0
                && let Some((other, at)) = behind
            {
                // Whoever is behind lets one in.
                let other = self.vehicle(other);
                let gap = me.rear() - at - 1.0;
                // One who is level with him goes on, or neither would.
                if other.granted.is_empty() && gap > 0.0 && !other.has_let {
                    let speed = other.kind.safe(gap, me.kind, me.speed);
                    let speed = speed.max(other.speed - other.kind.ease() * DT);
                    asked = Some((other.trip, speed));
                }
            }
        }
        self.asked.extend(asked);
        false
    }

    /// Who is on the junction and about to come into a lane, the nearest one, and how far off.
    fn comes_into(&self, link: LinkId, lane: usize) -> Option<(usize, f64)> {
        let network = &self.district.network;
        let junction = network.link(link).from;
        network.junctions[junction]
            .turns
            .iter()
            .map(|id| (*id, &network.turns[*id]))
            .filter(|(_, turn)| turn.to == link && turn.to_lane == lane)
            .filter_map(|(id, turn)| {
                let first = *self.on_turn[id].first()?;
                Some((first, turn.length - self.vehicle(first).at))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    // Junctions.

    /// The turn `trip` would take next at the end of `lane` of `link`, its route's `leg`.
    fn next_turn(&self, me: &Vehicle, leg: usize, lane: usize) -> Option<TurnId> {
        let network = &self.district.network;
        let next = *me.route.get(leg + 1)?;
        let good = self.lanes_ahead(me.kind, &me.route, leg + 1);
        let good = self.leads_into(next, good);
        let best = |lane: usize| {
            network.onward[me.route[leg]][lane]
                .iter()
                .copied()
                .filter(|turn| {
                    let turn = &network.turns[*turn];
                    turn.to == next && turn.takes(me.kind)
                })
                .min_by_key(|id| {
                    let turn = &network.turns[*id];
                    let there = &self.on_lane[network.lane(turn.to, turn.to_lane)];
                    let is_good = good & (1 << turn.to_lane) != 0;
                    (!is_good, there.len() + self.claims[*id].len())
                })
        };
        // Whoever is stuck in the wrong lane cuts across from the nearest right one in the end.
        let cuts = leg == me.leg && me.stood > CUTS;
        best(lane).or_else(|| {
            let mut lanes: Vec<usize> = (0..network.onward[me.route[leg]].len()).collect();
            lanes.sort_by_key(|other| other.abs_diff(lane));
            lanes.into_iter().filter(|_| cuts).find_map(best)
        })
    }

    /// Where the first junction `me` has no way for yet begins: how far off, by which leg of the
    /// route and which lane.
    fn frontier(&self, me: &Vehicle) -> (f64, usize, usize) {
        let network = &self.district.network;
        let mut leg = me.leg;
        let (mut ahead, mut lane) = match me.place {
            Place::Link(link, lane) => (network.link(link).length - me.at, lane),
            Place::Turn(turn) => {
                let turn = &network.turns[turn];
                leg += 1;
                (
                    turn.length - me.at + network.link(turn.to).length,
                    turn.to_lane,
                )
            }
        };
        for turn in &me.granted {
            let turn = &network.turns[*turn];
            leg += 1;
            lane = turn.to_lane;
            ahead += turn.length + network.link(turn.to).length;
        }
        (ahead, leg, lane)
    }

    /// Takes the way back from those who stand and cannot use it, for others may wait for them, and
    /// from those who can still stop at a light that has turned amber.
    fn take_back(&mut self) {
        let district = Arc::clone(&self.district);
        let network = &district.network;
        for trip in 0..self.next_trip {
            let Some(me) = &self.vehicles[trip] else {
                continue;
            };
            if me.granted.is_empty() {
                continue;
            }
            // He has seen that he may go and is about to.
            let is_waking = me.speed == 0.0 && me.woken > 0;
            let keeps = if me.speed < STANDS && me.stood >= GIVES_BACK && !is_waking {
                0
            } else {
                self.keeps(me)
            };
            let me = self.vehicle_mut(trip);
            let room = me.kind.length() + me.kind.gap();
            let rides = usize::from(me.kind.is_bicycle());
            if keeps < me.granted.len() {
                me.waits_at = None;
            }
            for turn in me.granted.split_off(keeps) {
                self.claims[turn].retain(|other| *other != trip);
                let turn = &network.turns[turn];
                let lane = network.lane(turn.to, turn.to_lane);
                let inbound = &mut self.inbound[rides][lane];
                *inbound = (*inbound - room).max(0.0);
            }
        }
    }

    /// How many of the turns `me` has the way for he still takes, by the lights before them.
    fn keeps(&self, me: &Vehicle) -> usize {
        let network = &self.district.network;
        let stops = me.speed * me.speed / (2.0 * me.kind.firm()) + 1.0;
        let stopped = me.granted.iter().position(|id| {
            let turn = &network.turns[*id];
            let is_green = match self.plan.control(&self.district, turn.junction) {
                Control::Signals(programme) => {
                    self.lit(turn.junction, programme, turn.movement) == Light::Green
                }
                _ => true,
            };
            // Whoever is at the line already clears the junction.
            !is_green && self.distance(me, *id) > stops.max(4.0)
        });
        stopped.unwrap_or(me.granted.len())
    }

    fn give_way(&mut self) {
        self.take_back();
        self.go_from_waiting();
        let mut asks: Vec<Ask> = Vec::new();
        let network = &self.district.network;
        // For each lane whether somebody on it, looked at from the front, has no way yet.
        let lists = self.on_lane.iter().chain(&self.on_turn);
        for list in lists {
            let mut cars_blocked = false;
            let mut bicycles_blocked = false;
            for trip in list {
                let me = self.vehicle(*trip);
                let rides = me.kind.is_bicycle();
                if me.waits_at.is_some() {
                    continue;
                }
                if (bicycles_blocked && rides) || (cars_blocked && !rides) {
                    continue;
                }
                let (ahead, leg, lane) = self.frontier(me);
                if leg + 1 >= me.route.len() {
                    continue;
                }
                let reach = me.speed * me.speed / (2.0 * me.kind.ease()) + 2.0 * me.speed + 3.0;
                if ahead > reach || me.granted.len() > 3 {
                    // Those behind are no nearer.
                    break;
                }
                if self.stop(me).is_some_and(|(stops, _)| stops <= leg) {
                    // A bus that has to stop before it, and nobody with an engine gets past.
                    cars_blocked = true;
                    continue;
                }
                bicycles_blocked |= rides;
                // Cars go past a bicycle that waits at the line for its gap, and behind one that
                // rides on.
                cars_blocked |= !rides || !self.steps_aside(me);
                // On a link further on, those who are there already go first.
                let is_later = leg > me.leg;
                if is_later {
                    let list = &self.on_lane[network.lane(me.route[leg], lane)];
                    if list.iter().any(|other| {
                        let other = self.vehicle(*other);
                        other.granted.is_empty()
                            && other.leg + 1 < other.route.len()
                            && !(rides && !other.kind.is_bicycle())
                    }) {
                        continue;
                    }
                }
                let Some(turn) = self.next_turn(me, leg, lane) else {
                    continue;
                };
                asks.push(Ask {
                    trip: *trip,
                    turn,
                    ahead,
                    waits: self.defers[turn],
                    stood: me.stood,
                    is_let: self.is_let(me, turn),
                });
            }
        }
        asks.sort_by_key(|ask| {
            (
                ask.waits && !ask.is_let,
                std::cmp::Reverse(ask.stood),
                ask.trip,
            )
        });
        for ask in asks {
            let held = self.held(&ask);
            let way = self.district.network.turns[ask.turn].way;
            self.vehicle_mut(ask.trip).cause = held.map_or(Cause::None, |hold| hold.cause(way));
            let waits_at = match held {
                Some(Hold::Crossing(_) | Hold::Foot(_)) => self.waiting_place(&ask),
                _ => None,
            };
            if held.is_none() || waits_at.is_some() {
                let network = &self.district.network;
                let turn = &network.turns[ask.turn];
                let lane = network.lane(turn.to, turn.to_lane);
                let me = self.vehicles[ask.trip].as_mut().expect("it asked");
                self.inbound[usize::from(me.kind.is_bicycle())][lane] +=
                    me.kind.length() + me.kind.gap();
                me.granted.push(ask.turn);
                me.passing = false;
                me.waits_at = waits_at;
                self.claims[ask.turn].push(ask.trip);
            } else if matches!(held, Some(Hold::Room(_))) && ask.stood > TURNS_OFF {
                self.resign(ask.trip);
            }
        }
        // Whoever stands at the end of a lane that does not lead on.
        let lost: Vec<usize> = self
            .on_lane
            .iter()
            .filter_map(|list| list.first().copied())
            .filter(|trip| {
                let me = self.vehicle(*trip);
                let Place::Link(_, lane) = me.place else {
                    return false;
                };
                me.stood > RESIGNS
                    && me.leg + 1 < me.route.len()
                    && self.next_turn(me, me.leg, lane).is_none()
            })
            .collect();
        for trip in lost {
            self.vehicle_mut(trip).cause = Cause::Lane;
            self.resign(trip);
        }
    }

    /// Whether whoever comes slowly lets `me` go first. At signals everybody goes by the light.
    fn is_let(&self, me: &Vehicle, turn: TurnId) -> bool {
        let junction = self.district.network.turns[turn].junction;
        let control = self.plan.control(&self.district, junction);
        me.stood > COURTESY && !matches!(control, Control::Signals(_))
    }

    /// Takes the best way from where the lane leads: it does not lead where the route goes, or
    /// there is no room.
    fn resign(&mut self, trip: usize) {
        let me = self.vehicle(trip);
        let Place::Link(link, lane) = me.place else {
            return;
        };
        if !me.granted.is_empty() || me.leg + 1 >= me.route.len() || me.kind == Kind::Bus {
            return;
        }
        let network = &self.district.network;
        let target = me.route[me.route.len() - 1];
        let cost = &self.cost[me.kind as usize];
        let best = network.onward[link][lane]
            .iter()
            .map(|turn| &network.turns[*turn])
            .filter(|turn| turn.takes(me.kind))
            .filter_map(|turn| self.district.chart.way(me.kind, turn.to, target, cost))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((way, seconds)) = best else { return };
        let is_lost = self.next_turn(me, me.leg, lane).is_none();
        if is_lost {
            let own = network.onward[link]
                .iter()
                .flatten()
                .map(|turn| &network.turns[*turn])
                .filter(|turn| turn.takes(me.kind) && turn.to == me.route[me.leg + 1])
                .find_map(|turn| self.district.chart.way(me.kind, turn.to, target, cost));
            if own.is_some_and(|(_, own)| seconds > own + DETOUR) {
                return;
            }
        }
        let mut route = me.route[..=me.leg].to_vec();
        route.extend(way);
        let lanes = self.lanes_ahead(me.kind, &route, me.leg);
        let me = self.vehicle_mut(trip);
        me.route = route;
        me.lanes = lanes;
        me.stood = 0;
    }

    /// Why somebody has to stand, if he does.
    #[must_use]
    pub fn why(&self, trip: usize) -> Option<Hold> {
        let me = self.vehicles[trip].as_ref()?;
        let Place::Link(link, lane) = me.place else {
            return Some(Hold::Behind);
        };
        let list = &self.on_lane[self.district.network.lane(link, lane)];
        // Bicycles come past the cars, and so ask beside them.
        let first = list
            .iter()
            .find(|other| !me.kind.is_bicycle() || self.vehicle(**other).kind.is_bicycle());
        if first != Some(&trip) || !me.granted.is_empty() {
            return Some(Hold::Behind);
        }
        let Some(turn) = self.next_turn(me, me.leg, lane) else {
            return Some(Hold::Lane);
        };
        let ask = Ask {
            trip,
            turn,
            ahead: self.district.network.link(link).length - me.at,
            waits: self.defers[turn],
            stood: me.stood,
            is_let: self.is_let(me, turn),
        };
        self.held(&ask)
    }

    /// Who stands on the turn's first metres, where whoever takes it would stand too.
    fn blocker(&self, id: TurnId, me: &Vehicle) -> Option<usize> {
        let network = &self.district.network;
        let turn = &network.turns[id];
        let turns = &network.onward[turn.from][turn.from_lane];
        turns.iter().find_map(|one| {
            self.on_turn[*one].iter().copied().find(|other| {
                let other = self.vehicle(*other);
                let beside = me.kind.is_bicycle() != other.kind.is_bicycle();
                other.speed < STANDS && (*one == id || (other.rear() < PAST && !beside))
            })
        })
    }

    /// What keeps somebody from taking the turn he asks for.
    fn held(&self, ask: &Ask) -> Option<Hold> {
        let network = &self.district.network;
        let me = self.vehicle(ask.trip);
        let turn = &network.turns[ask.turn];
        let control = self.plan.control(&self.district, turn.junction);
        if let Some(hold) = self.barred(ask, me, turn, control) {
            return Some(hold);
        }
        if let Some(other) = self.crossed(ask, ask.ahead) {
            return Some(Hold::Crossing(other));
        }
        if self.is_full(me, turn) {
            return Some(Hold::Room(turn.to));
        }
        self.walked(ask, ask.ahead).map(Hold::Foot)
    }

    /// Whether the light, a sign or somebody who stands in the way keeps one at the line.
    fn barred(&self, ask: &Ask, me: &Vehicle, turn: &Turn, control: &Control) -> Option<Hold> {
        let mut halts = false;
        // One who has waited for a gap all the while clears the junction when the others stop.
        let waits = ask.waits || me.cause == Cause::Foot;
        let clears = waits && me.stood > PATIENCE && ask.ahead < 4.0;
        match control {
            Control::Signals(programme) => {
                match self.lit(turn.junction, programme, turn.movement) {
                    Light::Green => {}
                    Light::Amber => {
                        let cannot_stop = me.speed * me.speed / (2.0 * me.kind.firm()) > ask.ahead;
                        if !cannot_stop && !clears {
                            return Some(Hold::Light);
                        }
                    }
                    // Until those who cross get green, the junction is still his to clear.
                    Light::Red => {
                        let shown = &self.shown[turn.junction];
                        if !clears || !shown.is_clearing(programme, turn.movement) {
                            return Some(Hold::Light);
                        }
                    }
                }
            }
            Control::Priority { major, halt } => {
                halts = *halt && !major.contains(&turn.from) && ask.waits
            }
            Control::RightFirst => {}
        }
        if halts && me.stood < 2 {
            return Some(Hold::Halt);
        }
        if self.looks[ask.turn] && !me.kind.is_bicycle() {
            // Nobody sees the gap before the one in front of him is gone.
            let lane = self.district.network.lane(turn.from, turn.from_lane);
            let mut before = self.on_lane[lane]
                .iter()
                .take_while(|other| **other != ask.trip);
            if before.any(|other| !self.vehicle(*other).kind.is_bicycle()) {
                return Some(Hold::Behind);
            }
            let second = TICKS_PER_SECOND as f64;
            let there = arrives(me.kind, ask.ahead, me.speed, LOOKS) * second;
            let soonest = self.gone[lane] as f64 + self.cares[ask.turn].after * second;
            if self.gone[lane] > 0 && self.tick as f64 + there < soonest {
                return Some(Hold::Halt);
            }
        }
        self.blocker(ask.turn, me).map(Hold::Crossing)
    }

    /// Who keeps one from going over the junction whose turn begins `ahead` metres off, or began
    /// so many behind.
    fn crossed(&self, ask: &Ask, ahead: f64) -> Option<usize> {
        let network = &self.district.network;
        let me = self.vehicle(ask.trip);
        let turn = &network.turns[ask.turn];
        let signals = match self.plan.control(&self.district, turn.junction) {
            Control::Signals(programme) => Some(programme),
            _ => None,
        };
        if !turn.conflicts.is_empty() {
            let most = self.rounds(me.kind, ask.turn).0.min(self.limits[turn.to]);
            let most = most.min(me.kind.fastest());
            let gone = (-ahead).max(0.0);
            let reach = |metres: f64| turns(me.kind, ahead.max(0.0), metres - gone, me.speed, most);
            for (conflict, yields) in turn.conflicts.iter().zip(&self.yielding[ask.turn]) {
                let begins = reach(conflict.at);
                let ends = reach(conflict.at + me.kind.length() + 1.0);
                let is_beside = network.turns[conflict.with].from == turn.from;
                let spare = if is_beside {
                    WARY
                } else {
                    self.cares[ask.turn].spare
                };
                if let Some(other) = self.taken_by(
                    conflict,
                    yields.then_some(spare),
                    signals.map(|programme| {
                        let movement = network.turns[conflict.with].movement;
                        self.lit(turn.junction, programme, movement) != Light::Green
                    }) == Some(true),
                    ask.is_let,
                    begins,
                    ends,
                ) {
                    return Some(other);
                }
            }
        }
        None
    }

    /// Whether there is no room behind the junction.
    fn is_full(&self, me: &Vehicle, turn: &Turn) -> bool {
        let network = &self.district.network;
        // Nobody stops on a junction: there has to be room behind it.
        let lane = network.lane(turn.to, turn.to_lane);
        let target = network.link(turn.to);
        let crosses = turn.conflicts.iter().any(|conflict| !conflict.merges);
        if crosses {
            let need = (me.kind.length() + 1.0).min(target.length * 0.8);
            let room = match self.on_lane[lane].last().map(|last| self.vehicle(*last)) {
                Some(last) if me.kind.is_bicycle() && !last.kind.is_bicycle() => target.length,
                // One goes on behind bicycles that ride on, however close.
                Some(last) if last.kind.is_bicycle() && last.speed > STANDS => target.length,
                Some(last) => last.rear() + last.speed * 1.5,
                None => target.length,
            };
            if room - self.inbound[usize::from(me.kind.is_bicycle())][lane] < need {
                return true;
            }
        }
        false
    }

    /// Where on the junction one who turns left waits for a gap: before all whose way he crosses,
    /// and so far on that those behind him who do not turn left can go past. Only one at a time.
    fn waiting_place(&self, ask: &Ask) -> Option<f64> {
        let network = &self.district.network;
        let me = self.vehicle(ask.trip);
        let turn = &network.turns[ask.turn];
        if turn.way != Way::Left || me.kind.is_bicycle() || !self.on_turn[ask.turn].is_empty() {
            return None;
        }
        let control = self.plan.control(&self.district, turn.junction);
        let goes_first = match control {
            Control::Signals(programme) => {
                self.lit(turn.junction, programme, turn.movement) == Light::Green
            }
            Control::Priority { major, .. } => major.contains(&turn.from),
            Control::RightFirst => false,
        };
        // Those who stand at red now find him gone when their turn comes.
        let first = turn
            .conflicts
            .iter()
            .zip(&self.yielding[ask.turn])
            .filter(|(_, yields)| **yields)
            .map(|(conflict, _)| conflict.at)
            .fold(turn.length, f64::min);
        let place = first - BEFORE;
        let is_open = goes_first
            && place - me.kind.length() > PAST
            && self.claims[ask.turn].is_empty()
            && self.barred(ask, me, turn, control).is_none()
            && !self.is_full(me, turn);
        is_open.then_some(place)
    }

    /// Lets those who wait on a junction go once nobody comes any more.
    fn go_from_waiting(&mut self) {
        for id in 0..self.on_turn.len() {
            for trip in self.on_turn[id].clone() {
                let me = self.vehicle(trip);
                if me.waits_at.is_none() || !me.granted.is_empty() {
                    continue;
                }
                let ask = Ask {
                    trip,
                    turn: id,
                    ahead: 0.0,
                    waits: true,
                    stood: me.stood,
                    is_let: self.is_let(me, id),
                };
                if self.crossed(&ask, -me.at).is_none() && self.walked(&ask, -me.at).is_none() {
                    self.vehicle_mut(trip).waits_at = None;
                }
            }
        }
    }

    /// Who is where the paths meet while one is there oneself. One who gives way leaves some seconds to
    /// `spare`.
    fn taken_by(
        &self,
        conflict: &Conflict,
        spare: Option<f64>,
        stops: bool,
        is_courteous: bool,
        begins: f64,
        ends: f64,
    ) -> Option<usize> {
        let network = &self.district.network;
        let other = &network.turns[conflict.with];
        for trip in &self.on_turn[conflict.with] {
            let them = self.vehicle(*trip);
            // One who is stuck before the place leaves it free, and one who stays stuck on it is
            // driven round in the end.
            if self.waits_before(them, conflict) {
                continue;
            }
            let is_stuck = them.speed < STANDS && them.stood > PATIENCE;
            let is_clear = is_stuck && (them.at < conflict.there - 2.0 || them.stood > STEERS);
            if them.rear() < conflict.there + 0.5 && !is_clear {
                return Some(*trip);
            }
        }
        let limit = self.limits[other.to];
        let meets = |them: &Vehicle, ahead: f64| {
            let most = self.rounds(them.kind, conflict.with).0.min(limit);
            let most = most.min(them.kind.fastest());
            let reach = |metres: f64| turns(them.kind, ahead, metres, them.speed, most);
            let first = reach(conflict.there);
            let last = reach(conflict.there + them.kind.length());
            let margin = spare.unwrap_or(if conflict.merges {
                MARGIN + 0.5
            } else {
                MARGIN
            });
            first < ends + margin && last + 0.5 > begins
        };
        for trip in &self.claims[conflict.with] {
            let them = self.vehicle(*trip);
            if !self.waits_before(them, conflict) && meets(them, self.distance(them, conflict.with))
            {
                return Some(*trip);
            }
        }
        // Whoever could not stop at the amber light has the way already.
        if spare.is_none() || stops {
            return None;
        }
        for (place, trip) in self.on_lane[network.lane(other.from, other.from_lane)]
            .iter()
            .enumerate()
        {
            let them = self.vehicle(*trip);
            let ahead = network.link(other.from).length - them.at;
            if ahead > 130.0 {
                break;
            }
            if !them.granted.is_empty() || (is_courteous && them.speed < SLOW) {
                continue;
            }
            let goes = them.route.get(them.leg + 1) == Some(&other.to) && other.takes(them.kind);
            if place == 0 && them.speed < STANDS && them.stood > PATIENCE {
                // He is waiting for something else, unless he goes before all and those who should let
                // him are what he waits for.
                let is_kept = matches!(
                    them.cause,
                    Cause::Full | Cause::Foot | Cause::Lane | Cause::Bus | Cause::Bicycle
                );
                if is_kept || !goes || self.defers[conflict.with] {
                    break;
                }
            }
            if goes && meets(them, ahead) {
                return Some(*trip);
            }
        }
        None
    }

    /// Whether somebody waits on the junction before the place where the two ways meet.
    fn waits_before(&self, them: &Vehicle, conflict: &Conflict) -> bool {
        let turn = them.granted.last().copied().or(match them.place {
            Place::Turn(turn) => Some(turn),
            Place::Link(..) => None,
        });
        turn == Some(conflict.with) && them.waits_at.is_some_and(|at| at < conflict.there)
    }

    /// Metres from a vehicle to the beginning of a turn it has the way for.
    fn distance(&self, me: &Vehicle, turn: TurnId) -> f64 {
        let network = &self.district.network;
        let mut ahead = match me.place {
            Place::Link(link, _) => network.link(link).length - me.at,
            Place::Turn(on) => {
                let on = &network.turns[on];
                on.length - me.at + network.link(on.to).length
            }
        };
        for granted in &me.granted {
            if *granted == turn {
                break;
            }
            let on = &network.turns[*granted];
            ahead += on.length + network.link(on.to).length;
        }
        ahead
    }

    // Driving.

    fn drive(&mut self) {
        let mut speeds: Vec<(usize, Pace)> = Vec::new();
        let mut causes: Vec<Cause> = Vec::new();
        let before = Cell::new(None);
        for lane in 0..self.on_lane.len() {
            for place in 0..self.on_lane[lane].len() {
                let trip = self.on_lane[lane][place];
                before.set(None);
                let pace = self.pace(trip, Some((lane, place)), &before);
                causes.push(self.cause(trip, &pace, before.get()));
                speeds.push((trip, pace));
            }
        }
        for turn in 0..self.on_turn.len() {
            for trip in &self.on_turn[turn] {
                before.set(None);
                let pace = self.pace(*trip, None, &before);
                causes.push(self.cause(*trip, &pace, before.get()));
                speeds.push((*trip, pace));
            }
        }
        for (trip, most) in std::mem::take(&mut self.asked) {
            if let Some((_, pace)) = speeds.iter_mut().find(|entry| entry.0 == trip)
                && most < pace.speed
            {
                pace.speed = most.max(0.0);
                pace.bound = Bound::Behind;
            }
        }
        for ((trip, pace), cause) in speeds.iter().zip(causes) {
            let me = self.vehicle_mut(*trip);
            me.cause = cause;
            let mut speed = if pace.speed < CREEPS { 0.0 } else { pace.speed };
            // Whoever stands takes a moment to see that he may go.
            if me.speed == 0.0 && speed > 0.0 && me.woken < me.kind.wakes() {
                me.woken += 1;
                speed = 0.0;
            } else if speed == 0.0 {
                me.woken = 0;
            }
            // Rolling out costs a little speed as well.
            me.brakes = speed < me.speed - 0.3 * DT || (speed == 0.0 && me.brakes);
            me.speed = speed;
            me.at += speed * DT;
            me.passing = pace.passing;
            me.bound = pace.bound;
            if speed < STANDS {
                me.stood += 1;
            } else if speed > 1.5 {
                me.stood = 0;
            }
        }
        for (trip, _) in speeds {
            self.go_on(trip);
        }
        for lane in 0..self.on_lane.len() {
            if self.on_lane[lane].len() > 1 {
                self.sort_lane(lane);
            }
        }
    }

    /// What somebody waits for: whoever is behind another waits for what that one waits for.
    fn cause(&self, trip: usize, pace: &Pace, before: Option<usize>) -> Cause {
        let me = self.vehicle(trip);
        match (pace.bound, before.map(|other| self.vehicle(other))) {
            (Bound::Stop, _) => Cause::Bus,
            (Bound::Foot, _) => Cause::Foot,
            (Bound::Behind, Some(other)) => {
                let rides = other.kind.is_bicycle() && other.speed > STANDS;
                if rides && !me.kind.is_bicycle() {
                    Cause::Bicycle
                } else {
                    other.cause
                }
            }
            (Bound::Line, _) if me.waits_at.is_some() => Cause::Left,
            (Bound::Line | Bound::Behind, _) => me.cause,
            _ => Cause::None,
        }
    }

    /// The vehicle somebody keeps behind, if any is near enough.
    #[must_use]
    pub fn before(&self, trip: usize) -> Option<usize> {
        let place = match self.vehicles[trip].as_ref()?.place {
            Place::Link(link, lane) => {
                let list = self.district.network.lane(link, lane);
                let place = self.on_lane[list].iter().position(|other| *other == trip)?;
                Some((list, place))
            }
            Place::Turn(_) => None,
        };
        let before = Cell::new(None);
        self.pace(trip, place, &before);
        before.get()
    }

    /// How fast somebody goes next, and whether he overtakes a bicycle. `before` is told whom he
    /// keeps behind.
    fn pace(
        &self,
        trip: usize,
        place: Option<(usize, usize)>,
        before: &Cell<Option<usize>>,
    ) -> Pace {
        let network = &self.district.network;
        let me = self.vehicle(trip);
        let kind = me.kind;
        let mut most = Most {
            speed: me.speed + kind.pull(me.speed) * DT,
            bound: Bound::Gaining,
        };
        let mut passing = me.passing;
        // As far as anything ahead matters.
        let sight = me.speed * me.speed / (2.0 * kind.ease()) + 2.5 * me.speed + 12.0;
        let allowed = |link: LinkId| (self.limits[link].min(kind.fastest())) * me.haste;
        // Where something that slows begins, it has to be slow already; behind the beginning of it
        // only the rear is left to come round.
        let slow = |most: &mut Most, ahead: f64, speed: f64, bound: Bound| {
            let speed = if ahead > 0.0 {
                kind.slows(me.speed, ahead, speed)
            } else {
                speed.max(me.speed - kind.ease() * DT)
            };
            most.bind(speed, bound);
        };
        let bends = |most: &mut Most, link: LinkId, ahead: f64| {
            for bend in &network.bends[link] {
                if ahead + bend.begin > sight {
                    break;
                }
                if ahead + bend.end + kind.length() > 0.0 {
                    let speed = kind.round(bend.radius) * me.haste;
                    slow(most, ahead + bend.begin, speed, Bound::Bend);
                }
            }
        };
        let walkers = |most: &mut Most, link: LinkId, ahead: f64| {
            if let Some(metres) = self.line_for_walkers(me, link, ahead, sight) {
                most.bind(kind.slows(me.speed, metres, 0.0), Bound::Foot);
            }
        };
        let rounds = |most: &mut Most, ahead: f64, id: TurnId| {
            let (speed, bound) = self.rounds(kind, id);
            slow(most, ahead, speed * me.haste, bound);
        };
        let follow = |most: &mut Most, gap: f64, other: &Vehicle| {
            let speed = kind.follows(me.speed, gap - kind.gap(), other.kind, other.speed);
            if speed < most.speed {
                most.bind(speed, Bound::Behind);
                before.set(Some(other.trip));
            }
        };
        if self.calls_here(me) {
            most.bind(0.0, Bound::Stop);
        } else if let Some(metres) = self.to_stop(me).filter(|metres| *metres < sight) {
            most.bind(kind.slows(me.speed, metres, 0.0), Bound::Stop);
        }
        let mut leg = me.leg;
        let mut ahead;
        let mut found = false;
        match me.place {
            Place::Link(link, lane) => {
                slow(&mut most, 0.0, allowed(link), Bound::Free);
                bends(&mut most, link, -me.at);
                walkers(&mut most, link, -me.at);
                if let Some(turn) = me.came_by.filter(|_| me.at < kind.length()) {
                    rounds(&mut most, 0.0, turn);
                }
                let (list, place) = place.expect("a place in the lane");
                let list = &self.on_lane[list];
                ahead = network.link(link).length - me.at;
                let shared = network.link(link).lanes[lane].of != Use::Bicycles;
                if passing && (ahead < 14.0 || !self.is_beside_bicycle(me, list, place)) {
                    passing = false;
                }
                if let Some(other) = self.last_in_short(me, link, lane) {
                    follow(&mut most, other.rear() - me.at, other);
                }
                for other in list[..place].iter().rev() {
                    let other = self.vehicle(*other);
                    let gap = other.rear() - me.at;
                    if gap > sight {
                        break;
                    }
                    match (kind.is_bicycle(), other.kind.is_bicycle()) {
                        // Past slow cars along the kerb.
                        (true, false) if shared && (other.speed < 4.0 || gap < 0.0) => continue,
                        (false, true) if passing || self.steps_aside(other) => continue,
                        (false, true)
                            if gap < 25.0 && self.may_pass(me, link, lane, list, place) =>
                        {
                            passing = true;
                            continue;
                        }
                        (false, true) if gap < 0.0 => {
                            // Level with it: it goes first.
                            most.bind(other.speed * 0.7, Bound::Behind);
                            before.set(Some(other.trip));
                            continue;
                        }
                        _ => follow(&mut most, gap, other),
                    }
                    found = true;
                    break;
                }
            }
            Place::Turn(id) => {
                let turn = &network.turns[id];
                slow(&mut most, 0.0, allowed(turn.to), Bound::Free);
                rounds(&mut most, 0.0, id);
                leg += 1;
                ahead = turn.length - me.at;
                found |= self.follow_on_turn(id, me, -me.at, &follow, &mut most);
                if !found {
                    found |= self.follow_into(turn.to, turn.to_lane, me, ahead, &follow, &mut most);
                }
                if let Some(place) = me.waits_at.filter(|_| me.granted.is_empty()) {
                    most.bind(kind.slows(me.speed, place - me.at, 0.0), Bound::Line);
                    found = true;
                }
                bends(&mut most, turn.to, ahead);
                walkers(&mut most, turn.to, ahead);
                ahead += network.link(turn.to).length;
            }
        }
        // Onto the turns it has the way for, and to the line where that ends.
        for id in &me.granted {
            if found || ahead > sight {
                break;
            }
            let turn = &network.turns[*id];
            slow(&mut most, ahead, allowed(turn.to), Bound::Free);
            rounds(&mut most, ahead, *id);
            found |= self.follow_on_turn(*id, me, ahead, &follow, &mut most);
            ahead += turn.length;
            if !found {
                found |= self.follow_into(turn.to, turn.to_lane, me, ahead, &follow, &mut most);
            }
            if let Some(place) = me.waits_at.filter(|_| Some(id) == me.granted.last()) {
                let line = ahead - turn.length + place;
                most.bind(kind.slows(me.speed, line, 0.0), Bound::Line);
                found = true;
            }
            bends(&mut most, turn.to, ahead);
            walkers(&mut most, turn.to, ahead);
            ahead += network.link(turn.to).length;
            leg += 1;
        }
        if !found && leg + 1 < me.route.len() && ahead < sight {
            most.bind(kind.slows(me.speed, ahead - 0.3, 0.0), Bound::Line);
        }
        Pace {
            speed: most.speed.max(0.0),
            bound: most.bound,
            passing,
        }
    }

    /// The hindmost before `me` in the short lane he still has to get into: he queues behind that
    /// one, beside or before the lane, and does not drive past.
    fn last_in_short(&self, me: &Vehicle, link: LinkId, lane: usize) -> Option<&Vehicle> {
        let network = &self.district.network;
        let lanes = &network.link(link).lanes;
        let short = lanes.len().checked_sub(1)?;
        if lanes[short].short.is_none() || lane == short || me.lanes != 1 << short {
            return None;
        }
        let list = &self.on_lane[network.lane(link, short)];
        let ahead = list.iter().rev().map(|other| self.vehicle(*other));
        ahead.into_iter().find(|other| other.at > me.at)
    }

    /// Whether a bicycle has long waited at the line and leaves room beside it.
    fn steps_aside(&self, me: &Vehicle) -> bool {
        me.kind.is_bicycle()
            && me.speed < STANDS
            && me.stood > PATIENCE
            && matches!(me.place, Place::Link(link, _)
                if self.district.network.link(link).length - me.at < 4.0)
            && self.waits_for_a_gap(me)
    }

    /// Whether the light would let `me` go, if it were alone.
    fn waits_for_a_gap(&self, me: &Vehicle) -> bool {
        let network = &self.district.network;
        let Some(turn) = self.first_turn(me.route[me.leg], me) else {
            return false;
        };
        match self
            .plan
            .control(&self.district, network.turns[turn].junction)
        {
            Control::Signals(programme) => {
                let movement = network.turns[turn].movement;
                let junction = network.turns[turn].junction;
                self.lit(junction, programme, movement) == Light::Green
            }
            _ => true,
        }
    }

    /// Follows whoever is on the turn or has just left the same lane by another one. `ahead` is how
    /// far off the turn begins.
    fn follow_on_turn(
        &self,
        id: TurnId,
        me: &Vehicle,
        ahead: f64,
        follow: &impl Fn(&mut Most, f64, &Vehicle),
        most: &mut Most,
    ) -> bool {
        let network = &self.district.network;
        let turn = &network.turns[id];
        let mut found = false;
        // The hindmost of those before me.
        for other in self.on_turn[id].iter().rev() {
            if *other == me.trip || self.vehicle(*other).at + ahead <= 0.0 {
                continue;
            }
            let other = self.vehicle(*other);
            follow(most, ahead + other.rear(), other);
            found = true;
            break;
        }
        if ahead > -3.0 {
            for sibling in &network.onward[turn.from][turn.from_lane] {
                if *sibling == id {
                    continue;
                }
                for other in &self.on_turn[*sibling] {
                    let other = self.vehicle(*other);
                    let beside = me.kind.is_bicycle() != other.kind.is_bicycle();
                    if other.trip != me.trip
                        && other.rear() < PAST
                        && !beside
                        && other.at + ahead > 0.0
                    {
                        follow(most, ahead + other.rear().max(0.0), other);
                    }
                }
            }
        }
        for conflict in turn.conflicts.iter().filter(|conflict| conflict.merges) {
            let other_turn = &network.turns[conflict.with];
            for other in &self.on_turn[conflict.with] {
                let other = self.vehicle(*other);
                // Both as far from where the turns end.
                let theirs = other_turn.length - other.at;
                let mine = ahead + turn.length;
                let is_before = theirs < mine || (theirs <= mine && other.trip < me.trip);
                if other.at > conflict.there && is_before {
                    follow(most, mine - theirs - other.kind.length(), other);
                }
            }
        }
        found
    }

    /// Follows the hindmost in a lane that begins `ahead` metres off.
    fn follow_into(
        &self,
        link: LinkId,
        lane: usize,
        me: &Vehicle,
        ahead: f64,
        follow: &impl Fn(&mut Most, f64, &Vehicle),
        most: &mut Most,
    ) -> bool {
        let list = &self.on_lane[self.district.network.lane(link, lane)];
        for other in list.iter().rev() {
            let other = self.vehicle(*other);
            if me.kind.is_bicycle() && !other.kind.is_bicycle() && other.speed < 4.0 {
                continue;
            }
            follow(most, ahead + other.rear(), other);
            return true;
        }
        false
    }

    /// Whether a bicycle is still beside or shortly before a car that overtakes.
    fn is_beside_bicycle(&self, me: &Vehicle, list: &[usize], place: usize) -> bool {
        let near = |other: &usize| {
            let other = self.vehicle(*other);
            other.kind.is_bicycle() && other.at > me.rear() - 1.0 && other.rear() < me.at + 14.0
        };
        list[..place].iter().rev().take(4).any(near) || list[place + 1..].iter().take(4).any(near)
    }

    /// Whether a car may overtake the bicycle before it through the other direction's lane.
    fn may_pass(
        &self,
        me: &Vehicle,
        link: LinkId,
        lane: usize,
        list: &[usize],
        place: usize,
    ) -> bool {
        let network = &self.district.network;
        let road = network.link(link);
        let left = road.length - me.at;
        let mut lanes = road.full_lanes();
        if lanes.next() != Some(lane) || lanes.next().is_some() || left < 55.0 || me.speed < 1.0 {
            return false;
        }
        let Some(opposite) = road.opposite else {
            return false;
        };
        let Some(their_lane) = network.link(opposite).full_lanes().next_back() else {
            // Only bicycles come the other way, in a lane of their own.
            return false;
        };
        // Room to come back behind the bicycles.
        let mut last = me.at;
        for other in list[..place].iter().rev() {
            let other = self.vehicle(*other);
            if other.kind.is_bicycle() && other.rear() < last + 8.0 {
                last = other.at;
            } else {
                if other.rear() < last + 9.0 {
                    return false;
                }
                break;
            }
        }
        if road.length - last < 25.0 || last > me.at + 30.0 {
            return false;
        }
        let long = network.link(opposite).length;
        let mine = long * (1.0 - me.at / road.length);
        self.on_lane[network.lane(opposite, their_lane)]
            .iter()
            .all(|other| {
                let other = self.vehicle(*other);
                other.kind.is_bicycle() || other.rear() > mine || other.at < mine - FREE_AHEAD
            })
            && mine > 30.0
    }

    /// Takes somebody over the end of the link or turn he has passed, as often as he has.
    fn go_on(&mut self, trip: usize) {
        loop {
            let network = &self.district.network;
            let me = self.vehicle(trip);
            match me.place {
                Place::Link(link, lane) => {
                    let list = network.lane(link, lane);
                    if me.leg + 1 >= me.route.len() {
                        if me.at >= me.arrives_at {
                            self.on_lane[list].retain(|other| *other != trip);
                            if let Some(run) = self.demand.trips[trip].run {
                                for rider in std::mem::take(&mut self.errands[run].aboard) {
                                    self.rides[rider].ended = Some(self.tick + 1);
                                }
                            }
                            self.vehicles[trip] = None;
                            self.courses[trip].ended = Some(self.tick + 1);
                        }
                        return;
                    }
                    let long = network.link(link).length;
                    if me.at < long {
                        return;
                    }
                    let Some(turn) = me.granted.first().copied() else {
                        let me = self.vehicle_mut(trip);
                        me.at = long;
                        me.speed = 0.0;
                        return;
                    };
                    let seconds = (self.tick - self.entered[trip]) as f64 / TICKS_PER_SECOND as f64;
                    // What a bus takes with its stops tells nobody else how long he would.
                    if matches!(me.kind, Kind::Car | Kind::Lorry) {
                        self.taken[link] += (seconds - self.taken[link]) * 0.15;
                    }
                    self.on_lane[list].retain(|other| *other != trip);
                    self.claims[turn].retain(|other| *other != trip);
                    self.on_turn[turn].push(trip);
                    if !self.vehicle(trip).kind.is_bicycle() {
                        self.gone[list] = self.tick;
                    }
                    let me = self.vehicle_mut(trip);
                    me.came_by = Some(turn);
                    me.at -= long;
                    me.done += long;
                    me.granted.remove(0);
                    me.place = Place::Turn(turn);
                    me.passing = false;
                }
                Place::Turn(id) => {
                    let turn = &network.turns[id];
                    if me.at < turn.length {
                        return;
                    }
                    let list = network.lane(turn.to, turn.to_lane);
                    let lanes = self.lanes_ahead(me.kind, &me.route, me.leg + 1);
                    let (long, to, to_lane) = (turn.length, turn.to, turn.to_lane);
                    let me = self.vehicle_mut(trip);
                    me.at -= long;
                    me.leg += 1;
                    me.lanes = lanes;
                    me.settled = 4;
                    me.has_let = false;
                    me.place = Place::Link(to, to_lane);
                    let room = me.kind.length() + me.kind.gap();
                    let inbound = &mut self.inbound[usize::from(me.kind.is_bicycle())][list];
                    *inbound = (*inbound - room).max(0.0);
                    self.entered[trip] = self.tick;
                    self.on_turn[id].retain(|other| *other != trip);
                    self.on_lane[list].push(trip);
                    if self.demand.trips[trip].run.is_some() {
                        self.keep_to_the_stop(trip);
                    }
                    self.comes(to, trip);
                }
            }
        }
    }

    /// Counts who stands where.
    fn count(&mut self) {
        let district = Arc::clone(&self.district);
        let network = &district.network;
        let seconds = COUNT as f64 / TICKS_PER_SECOND as f64;
        for (id, link) in network.links().iter().enumerate() {
            let mut longest: f64 = 0.0;
            for lane in 0..link.lanes.len() {
                for trip in &self.on_lane[network.lane(id, lane)] {
                    let me = self.vehicles[*trip].as_ref().expect("on the road");
                    if matches!(me.kind, Kind::Car | Kind::Lorry) {
                        let allowed = self.limits[id].min(me.kind.fastest()) * me.haste;
                        let driven = &mut self.strain.driven[id];
                        driven[0] += me.speed * seconds;
                        driven[1] += seconds;
                        self.strain.drives(id, me, allowed, seconds);
                    }
                    if me.speed > 1.5 || self.calls_here(me) {
                        continue;
                    }
                    let seconds = seconds * self.people(me) as f64;
                    longest = longest.max(link.length - me.rear());
                    self.strain.lanes[network.lane(id, lane)] += seconds;
                    let turn = self.first_turn(id, me);
                    let movement = turn.map(|turn| (link.to, network.turns[turn].movement));
                    self.strain.stands(id, movement, me.kind, seconds);
                }
            }
            self.strain.reaches(id, longest / link.length, seconds);
        }
        for (id, trips) in self.on_turn.iter().enumerate() {
            let (from, to) = (network.turns[id].from, network.turns[id].to);
            for trip in trips {
                let me = self.vehicles[*trip].as_ref().expect("on the road");
                if !me.kind.is_bicycle() {
                    let allowed = self.limits[to].min(me.kind.fastest()) * me.haste;
                    if me.kind != Kind::Bus {
                        self.strain.drives(from, me, allowed, seconds);
                    }
                    if me.speed <= 1.5 {
                        let seconds = seconds * self.people(me) as f64;
                        let turn = &network.turns[id];
                        let movement = Some((turn.junction, turn.movement));
                        self.strain.stands(from, movement, me.kind, seconds);
                    }
                }
            }
        }
    }

    /// Where a vehicle is on the ground, and where it heads.
    #[must_use]
    pub fn position(&self, me: &Vehicle) -> (DVec2, DVec2) {
        let network = &self.district.network;
        match me.place {
            Place::Link(link, lane) => network.link(link).place(lane, me.at),
            Place::Turn(turn) => along(&network.turns[turn].path, me.at),
        }
    }

    /// What a turn's signal shows now, where there is one.
    #[must_use]
    pub fn light(&self, turn: TurnId) -> Option<Light> {
        let turn = &self.district.network.turns[turn];
        match self.plan.control(&self.district, turn.junction) {
            Control::Signals(programme) => Some(self.lit(turn.junction, programme, turn.movement)),
            _ => None,
        }
    }

    #[must_use]
    pub fn hash(&self) -> u64 {
        let mut hasher = Hasher::default();
        hasher.word(self.tick);
        for (trip, vehicle) in self.vehicles.iter().enumerate() {
            let Some(me) = vehicle else { continue };
            hasher.word(trip as u64);
            hasher.real(me.at);
            hasher.real(me.speed);
            hasher.word(me.leg as u64);
        }
        for errand in &self.errands {
            hasher.word((errand.next << 16 | errand.aboard.len()) as u64);
        }
        for (number, walker) in self.feet.walkers.iter().enumerate() {
            let Some(me) = walker else { continue };
            hasher.word(number as u64);
            hasher.real(me.gone);
            hasher.word(me.leg as u64);
        }
        for shown in &self.shown {
            hasher.word(shown.phase as u64);
        }
        for taken in &self.taken {
            hasher.real(*taken);
        }
        hasher.finish()
    }
}
