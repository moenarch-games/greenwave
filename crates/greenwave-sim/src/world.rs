//! The traffic of an hour. [`World::tick`] is the only way time passes, [`World::apply`] the only
//! way the engineer reaches in.
//!
//! Every vehicle follows the one before it at a speed from which it can still stop (Krauss's rule,
//! without his random dawdling), changes lanes where its way asks for it or another lane is freer,
//! and goes over a junction only when the light, those with the right of way and the room behind
//! the junction let it. A queue that has filled a road therefore holds up the junction before it.

use std::cell::Cell;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use glam::DVec2;

use crate::demand::{Demand, END};
use crate::geometry::along;
use crate::hash::{Hasher, Scatter};
use crate::measure::{Report, Strain};
use crate::network::{Conflict, Control, JunctionId, LinkId, TurnId, Use};
use crate::plan::{Command, District, Plan, yields};
use crate::route::{empty, unease};
use crate::signal::{CLEAR, Light};
use crate::vehicle::{DT, Kind, Place, TICKS_PER_SECOND, Vehicle, arrives, safe};

/// Ticks between two looks at how long each road takes.
const LOOK: u64 = 120;
/// How far ahead somebody plans his lane.
const FORESIGHT: f64 = 350.0;
/// Slower than this, one stands.
const STANDS: f64 = 0.5;
/// Ticks after which whoever stands at the front and may not go is no longer waited for.
const PATIENCE: u32 = 4;
/// Ticks after which slow traffic lets in whoever has waited so long, whatever the signs say.
const COURTESY: u32 = 30;
/// Metres a second below which traffic is so slow.
const SLOW: f64 = 4.0;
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
/// Ticks after which one who is stuck in the middle of a junction is driven round.
const STEERS: u32 = 60;
/// Seconds kept between oneself and whoever has the right of way.
const MARGIN: f64 = 1.0;
/// The same where one has to give way: nobody dares into a gap that only just fits.
const WARY: f64 = 2.5;
/// Metres of the other lane that must be free to overtake a bicycle.
const FREE_AHEAD: f64 = 110.0;
/// The ticks between two counts of who stands where.
const COUNT: u64 = 4;

/// When a trip began and ended, in ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Course {
    pub begun: Option<u64>,
    pub ended: Option<u64>,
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
    /// The vehicles on every lane and turn, the foremost first.
    pub on_lane: Vec<Vec<usize>>,
    pub on_turn: Vec<Vec<usize>>,
    /// Those who have the way for a turn and are not on it yet.
    claims: Vec<Vec<usize>>,
    /// Metres of vehicles that have the way into a lane and are not in it yet.
    inbound: Vec<f64>,
    /// Those who want to set out and find no room, by link and whether they ride.
    waiting: BTreeMap<(LinkId, bool), VecDeque<usize>>,
    next_trip: usize,
    /// The limits in metres a second.
    limits: Vec<f64>,
    /// Whether the turn has to let the other of each of its conflicts go.
    yielding: Vec<Vec<bool>>,
    /// Seconds a link has taken lately; what people know when they choose their way.
    taken: Vec<f64>,
    cost: [Vec<f64>; 2],
    /// When each vehicle entered the link it is on.
    entered: Vec<u64>,
    /// The speed somebody is asked to keep to let another in, this tick.
    asked: Vec<(usize, f64)>,
    pub strain: Strain,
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
        let network = &district.network;
        let (links, turns, trips) = (
            network.links().len(),
            network.turns.len(),
            demand.trips.len(),
        );
        let mut world = Self {
            tick: 0,
            vehicles: vec![None; trips],
            courses: vec![Course::default(); trips],
            on_lane: vec![Vec::new(); network.lanes],
            on_turn: vec![Vec::new(); turns],
            claims: vec![Vec::new(); turns],
            inbound: vec![0.0; network.lanes],
            waiting: BTreeMap::new(),
            next_trip: 0,
            limits: vec![0.0; links],
            yielding: vec![Vec::new(); turns],
            taken: vec![0.0; links],
            cost: [vec![0.0; links], vec![0.0; links]],
            entered: vec![0; trips],
            asked: Vec::new(),
            strain: Strain::new(network),
            district,
            demand,
            plan,
        };
        world.set_limits();
        for link in 0..links {
            world.taken[link] = empty(&world.district.network, Kind::Car, link, world.limits[link]);
        }
        for junction in 0..world.district.network.junctions.len() {
            world.set_right_of_way(junction);
        }
        world.learn();
        world
    }

    /// Whether the hour is over and can be judged.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.tick >= END * TICKS_PER_SECOND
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

    /// Carries out `command` at once.
    ///
    /// # Errors
    ///
    /// Why it cannot be.
    pub fn apply(&mut self, command: &Command) -> Result<(), String> {
        self.plan = self.plan.with(&self.district, command)?;
        match command {
            Command::SetControl { junction, .. } => self.set_right_of_way(*junction),
            Command::SetLimit { .. } => {
                self.set_limits();
                self.learn();
            }
        }
        Ok(())
    }

    fn set_limits(&mut self) {
        for link in 0..self.limits.len() {
            self.limits[link] = match self.plan.limits.get(&link) {
                Some(limit) => f64::from(*limit) / 3.6,
                None => self.district.network.link(link).limit,
            };
        }
    }

    fn set_right_of_way(&mut self, junction: JunctionId) {
        let network = &self.district.network;
        let control = self.plan.control(&self.district, junction);
        for turn in &network.junctions[junction].turns {
            let one = &network.turns[*turn];
            self.yielding[*turn] = one
                .conflicts
                .iter()
                .map(|conflict| yields(network, control, one, &network.turns[conflict.with]))
                .collect();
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
            self.cost[0][link] = self.taken[link].max(alone).max(longest);
            self.cost[1][link] = empty(network, Kind::Bicycle, link, self.limits[link])
                * unease(network, link, self.limits[link]);
        }
    }

    pub fn tick(&mut self) {
        if self.tick.is_multiple_of(LOOK) {
            self.learn();
        }
        self.set_out();
        self.change_lanes();
        self.give_way();
        self.drive();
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
        let trip = self.demand.trips[number].clone();
        let network = &self.district.network;
        let link = network.link(trip.from);
        let kind = trip.kind;
        let at = trip.leaves_at.max(kind.length());
        let from_gate = trip.leaves_at == 0.0;
        // Whoever sets out from a house does so at the kerb.
        let lanes: Vec<usize> = if kind.is_bicycle() {
            link.cycle_lane().into_iter().collect()
        } else if from_gate {
            link.car_lanes().collect()
        } else {
            link.car_lanes().take(1).collect()
        };
        let mut best: Option<(f64, usize, f64)> = None;
        for lane in lanes {
            let list = &self.on_lane[network.lane(trip.from, lane)];
            let place = list.partition_point(|other| self.vehicle(*other).at > at);
            let mut room = f64::MAX;
            let mut speed = if from_gate {
                self.limits[trip.from].min(kind.fastest())
            } else {
                0.0
            };
            if let Some(other) = place.checked_sub(1).map(|index| self.vehicle(list[index])) {
                room = other.rear() - at - kind.gap();
                speed = speed.min(safe(kind, room, other.speed));
            }
            if let Some(other) = list.get(place).map(|other| self.vehicle(*other)) {
                let gap = at - kind.length() - other.at;
                if gap < 1.0 || safe(other.kind, gap, speed) < other.speed - 1.0 {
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
        let cost = &self.cost[usize::from(kind.is_bicycle())];
        let Some((route, _)) = self.district.chart.way(kind, trip.from, trip.to, cost) else {
            return true;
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
            place: Place::Link(trip.from, lane),
            at,
            speed,
            granted: Vec::new(),
            stood: 0,
            lanes,
            settled: 0,
            has_let: false,
            passing: false,
            done: 0.0,
        });
        self.courses[number].begun = Some(self.tick);
        self.entered[number] = self.tick;
        let list = self.district.network.lane(trip.from, lane);
        self.on_lane[list].push(number);
        self.sort_lane(list);
        true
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
            network
                .link(link)
                .car_lanes()
                .fold(0_u32, |bits, lane| bits | 1 << lane)
        };
        let mut last = leg;
        let mut seen = link.length;
        while last + 1 < route.len() && last < leg + 5 && (last == leg || seen < FORESIGHT) {
            last += 1;
            seen += network.link(route[last]).length;
        }
        let mut good = all(route[last]);
        for at in (leg..last).rev() {
            let onward = &network.onward[route[at]];
            let leads = |good: u32| {
                (0..onward.len())
                    .filter(|lane| {
                        onward[*lane].iter().any(|turn| {
                            let turn = &network.turns[*turn];
                            !turn.cycles
                                && turn.to == route[at + 1]
                                && good & (1 << turn.to_lane) != 0
                        })
                    })
                    .fold(0_u32, |bits, lane| bits | 1 << lane)
            };
            let best = leads(good);
            good = if best == 0 { leads(u32::MAX) } else { best };
        }
        if good == 0 { all(route[leg]) } else { good }
    }

    fn change_lanes(&mut self) {
        self.asked.clear();
        let district = Arc::clone(&self.district);
        let network = &district.network;
        for (id, link) in network.links().iter().enumerate() {
            let lanes: Vec<usize> = link.car_lanes().collect();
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
            let slot = self.on_lane[there].partition_point(|other| self.vehicle(*other).at > me.at);
            // Near the end of the wrong lane one squeezes in.
            let presses = is_wrong && left < 60.0;
            let front = ahead(&self.on_lane[there], slot).map(|other| self.vehicle(other));
            let behind = self.on_lane[there].get(slot).copied();
            let front_fits = front.is_none_or(|other| {
                let gap = other.rear() - me.at;
                gap > if presses { 0.5 } else { me.kind.gap() }
                    && safe(me.kind, gap, other.speed) > me.speed - if presses { 4.0 } else { 1.0 }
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
                    && safe(other.kind, gap, me.speed)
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
                    let speed = safe(other.kind, gap, me.speed).max(other.speed - 1.5);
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
        let best = |lane: usize| {
            network.onward[me.route[leg]][lane]
                .iter()
                .copied()
                .filter(|turn| {
                    let turn = &network.turns[*turn];
                    turn.to == next && turn.cycles == me.kind.is_bicycle()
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

    /// Takes the way back from those who stand and cannot use it: others may wait for them.
    fn take_back(&mut self) {
        let district = Arc::clone(&self.district);
        let network = &district.network;
        for trip in 0..self.next_trip {
            let Some(me) = &mut self.vehicles[trip] else {
                continue;
            };
            if me.granted.is_empty() || me.speed >= STANDS || me.stood < GIVES_BACK {
                continue;
            }
            let room = me.kind.length() + me.kind.gap();
            for turn in std::mem::take(&mut me.granted) {
                self.claims[turn].retain(|other| *other != trip);
                let turn = &network.turns[turn];
                let lane = network.lane(turn.to, turn.to_lane);
                self.inbound[lane] = (self.inbound[lane] - room).max(0.0);
            }
        }
    }

    fn give_way(&mut self) {
        self.take_back();
        let mut asks: Vec<Ask> = Vec::new();
        let network = &self.district.network;
        let clock = self.clock();
        // For each lane whether somebody on it, looked at from the front, has no way yet.
        let lists = self.on_lane.iter().chain(&self.on_turn);
        for list in lists {
            let mut cars_blocked = false;
            let mut bicycles_blocked = false;
            for trip in list {
                let me = self.vehicle(*trip);
                let rides = me.kind.is_bicycle();
                if bicycles_blocked || (cars_blocked && !rides) {
                    continue;
                }
                let (ahead, leg, lane) = self.frontier(me);
                if leg + 1 >= me.route.len() {
                    continue;
                }
                let reach = me.speed * me.speed / (2.0 * me.kind.brake()) + 2.0 * me.speed + 3.0;
                if ahead > reach || me.granted.len() > 3 {
                    // Those behind are no nearer.
                    break;
                }
                if rides {
                    bicycles_blocked = true
                } else {
                    cars_blocked = true
                }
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
                    waits: self.yielding[turn].contains(&true),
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
            let held = self.held(&ask, clock);
            if held.is_none() {
                let network = &self.district.network;
                let turn = &network.turns[ask.turn];
                let lane = network.lane(turn.to, turn.to_lane);
                let me = self.vehicles[ask.trip].as_mut().expect("it asked");
                self.inbound[lane] += me.kind.length() + me.kind.gap();
                me.granted.push(ask.turn);
                me.passing = false;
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
        if !me.granted.is_empty() || me.leg + 1 >= me.route.len() {
            return;
        }
        let network = &self.district.network;
        let cycles = me.kind.is_bicycle();
        let target = me.route[me.route.len() - 1];
        let cost = &self.cost[usize::from(cycles)];
        let best = network.onward[link][lane]
            .iter()
            .map(|turn| &network.turns[*turn])
            .filter(|turn| turn.cycles == cycles)
            .filter_map(|turn| self.district.chart.way(me.kind, turn.to, target, cost))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((way, seconds)) = best else { return };
        let is_lost = self.next_turn(me, me.leg, lane).is_none();
        if is_lost {
            let own = network.onward[link]
                .iter()
                .flatten()
                .map(|turn| &network.turns[*turn])
                .filter(|turn| turn.cycles == cycles && turn.to == me.route[me.leg + 1])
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
            waits: self.yielding[turn].contains(&true),
            stood: me.stood,
            is_let: self.is_let(me, turn),
        };
        self.held(&ask, self.clock())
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
                other.speed < STANDS && (*one == id || (other.rear() < 3.0 && !beside))
            })
        })
    }

    /// What keeps somebody from taking the turn he asks for.
    fn held(&self, ask: &Ask, clock: u64) -> Option<Hold> {
        let network = &self.district.network;
        let me = self.vehicle(ask.trip);
        let turn = &network.turns[ask.turn];
        let control = self.plan.control(&self.district, turn.junction);
        let signals = match control {
            Control::Signals(programme) => Some(programme),
            _ => None,
        };
        let mut halts = false;
        // One who has waited for a gap all the while clears the junction when the others stop.
        let clears = ask.waits && me.stood > PATIENCE && ask.ahead < 4.0;
        match control {
            Control::Signals(programme) => match programme.light(turn.movement, clock) {
                Light::Green => {}
                Light::Amber => {
                    let cannot_stop = me.speed * me.speed / (2.0 * me.kind.brake()) > ask.ahead;
                    if !cannot_stop && !clears {
                        return Some(Hold::Light);
                    }
                }
                // Until those who cross get green, the junction is still his to clear.
                Light::Red => {
                    let was = clock.saturating_sub(u64::from(CLEAR) * TICKS_PER_SECOND);
                    if !clears || programme.light(turn.movement, was) != Light::Amber {
                        return Some(Hold::Light);
                    }
                }
            },
            Control::Priority { major, halt } => {
                halts = *halt && !major.contains(&turn.from) && ask.waits
            }
            Control::RightFirst => {}
        }
        if halts && me.stood < 2 {
            return Some(Hold::Halt);
        }
        if let Some(other) = self.blocker(ask.turn, me) {
            return Some(Hold::Crossing(other));
        }
        if !turn.conflicts.is_empty() {
            let most = turn.speed.min(self.limits[turn.to]).min(me.kind.fastest());
            let reach = |metres: f64| arrives(metres, me.speed, me.kind.pull(), most.max(me.speed));
            for (conflict, yields) in turn.conflicts.iter().zip(&self.yielding[ask.turn]) {
                let begins = reach(ask.ahead + conflict.at);
                let ends = reach(ask.ahead + conflict.at + me.kind.length() + 1.0);
                if let Some(other) = self.taken_by(
                    conflict,
                    *yields,
                    signals.map(|programme| {
                        programme.light(network.turns[conflict.with].movement, clock)
                            != Light::Green
                    }) == Some(true),
                    ask.is_let,
                    begins,
                    ends,
                ) {
                    return Some(Hold::Crossing(other));
                }
            }
        }
        // Nobody stops on a junction: there has to be room behind it.
        let lane = network.lane(turn.to, turn.to_lane);
        let target = network.link(turn.to);
        let crosses = turn.conflicts.iter().any(|conflict| !conflict.merges);
        if crosses {
            let need = (me.kind.length() + 1.0).min(target.length * 0.8);
            let room = match self.on_lane[lane].last().map(|last| self.vehicle(*last)) {
                Some(last) if me.kind.is_bicycle() && !last.kind.is_bicycle() => target.length,
                Some(last) => last.rear() + last.speed * 1.5,
                None => target.length,
            };
            if room - self.inbound[lane] < need {
                return Some(Hold::Room(turn.to));
            }
        }
        None
    }

    /// Who is where the paths meet while one is there oneself.
    fn taken_by(
        &self,
        conflict: &Conflict,
        yields: bool,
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
            let is_stuck = them.speed < STANDS && them.stood > PATIENCE;
            let is_clear = is_stuck && (them.at < conflict.there - 2.0 || them.stood > STEERS);
            if them.rear() < conflict.there + 0.5 && !is_clear {
                return Some(*trip);
            }
        }
        let most = other.speed.min(self.limits[other.to]);
        let meets = |them: &Vehicle, ahead: f64| {
            let most = most.min(them.kind.fastest()).max(them.speed);
            let reach = |metres: f64| arrives(metres, them.speed, them.kind.pull(), most);
            let first = reach(ahead + conflict.there);
            let last = reach(ahead + conflict.there + them.kind.length());
            let margin = if yields {
                WARY
            } else if conflict.merges {
                MARGIN + 0.5
            } else {
                MARGIN
            };
            first < ends + margin && last + 0.5 > begins
        };
        for trip in &self.claims[conflict.with] {
            let them = self.vehicle(*trip);
            if meets(them, self.distance(them, conflict.with)) {
                return Some(*trip);
            }
        }
        // Whoever could not stop at the amber light has the way already.
        if !yields || stops {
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
            if place == 0 && them.speed < STANDS && them.stood > PATIENCE {
                // He is waiting for something else.
                break;
            }
            let goes = them.route.get(them.leg + 1) == Some(&other.to)
                && them.kind.is_bicycle() == other.cycles;
            if goes && meets(them, ahead) {
                return Some(*trip);
            }
        }
        None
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
        let mut speeds: Vec<(usize, f64, bool)> = Vec::new();
        let before = Cell::new(None);
        for lane in 0..self.on_lane.len() {
            for place in 0..self.on_lane[lane].len() {
                let trip = self.on_lane[lane][place];
                let (speed, passing) = self.speed(trip, Some((lane, place)), &before);
                speeds.push((trip, speed, passing));
            }
        }
        for turn in 0..self.on_turn.len() {
            for trip in &self.on_turn[turn] {
                let (speed, passing) = self.speed(*trip, None, &before);
                speeds.push((*trip, speed, passing));
            }
        }
        for (trip, most) in std::mem::take(&mut self.asked) {
            if let Some(entry) = speeds.iter_mut().find(|entry| entry.0 == trip) {
                entry.1 = entry.1.min(most.max(0.0));
            }
        }
        for (trip, speed, passing) in &speeds {
            let me = self.vehicle_mut(*trip);
            me.speed = *speed;
            me.at += speed * DT;
            me.passing = *passing;
            if *speed < STANDS {
                me.stood += 1;
            } else if *speed > 1.5 {
                me.stood = 0;
            }
        }
        for (trip, ..) in speeds {
            self.go_on(trip);
        }
        for lane in 0..self.on_lane.len() {
            if self.on_lane[lane].len() > 1 {
                self.sort_lane(lane);
            }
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
        self.speed(trip, place, &before);
        before.get()
    }

    /// How fast somebody goes next, and whether he overtakes a bicycle. `before` is told whom he
    /// keeps behind.
    fn speed(
        &self,
        trip: usize,
        place: Option<(usize, usize)>,
        before: &Cell<Option<usize>>,
    ) -> (f64, bool) {
        let network = &self.district.network;
        let me = self.vehicle(trip);
        let kind = me.kind;
        let mut most = me.speed + kind.pull() * DT;
        let mut passing = me.passing;
        // As far as anything ahead matters.
        let sight = me.speed * me.speed / (2.0 * kind.brake()) + 2.5 * me.speed + 12.0;
        let allowed = |link: LinkId| (self.limits[link].min(kind.fastest())) * me.haste;
        let follow = |most: &mut f64, gap: f64, other: &Vehicle| {
            let speed = safe(kind, gap - kind.gap(), other.speed);
            if speed < *most {
                *most = speed;
                before.set(Some(other.trip));
            }
        };
        let mut leg = me.leg;
        let mut ahead;
        let mut found = false;
        match me.place {
            Place::Link(link, lane) => {
                most = most.min(allowed(link));
                let (list, place) = place.expect("a place in the lane");
                let list = &self.on_lane[list];
                ahead = network.link(link).length - me.at;
                let shared = network.link(link).lanes[lane].of != Use::Bicycles;
                if passing && (ahead < 14.0 || !self.is_beside_bicycle(me, list, place)) {
                    passing = false;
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
                        (false, true) if passing => continue,
                        (false, true)
                            if gap < 25.0 && self.may_pass(me, link, lane, list, place) =>
                        {
                            passing = true;
                            continue;
                        }
                        (false, true) if gap < 0.0 => {
                            // Level with it: it goes first.
                            most = most.min(other.speed * 0.7);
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
                most = most.min(turn.speed).min(allowed(turn.to));
                leg += 1;
                ahead = turn.length - me.at;
                found |= self.follow_on_turn(id, me, -me.at, &follow, &mut most);
                if !found {
                    found |= self.follow_into(turn.to, turn.to_lane, me, ahead, &follow, &mut most);
                }
                ahead += network.link(turn.to).length;
            }
        }
        // Onto the turns it has the way for, and to the line where that ends.
        for id in &me.granted {
            if found || ahead > sight {
                break;
            }
            let turn = &network.turns[*id];
            // Slow enough for the bend by the time it begins.
            let bend = turn.speed.min(allowed(turn.to).max(turn.speed.min(3.0)));
            most = most.min((bend * bend + 1.4 * kind.brake() * ahead.max(0.0)).sqrt());
            found |= self.follow_on_turn(*id, me, ahead, &follow, &mut most);
            ahead += turn.length;
            if !found {
                found |= self.follow_into(turn.to, turn.to_lane, me, ahead, &follow, &mut most);
            }
            ahead += network.link(turn.to).length;
            leg += 1;
        }
        if !found && leg + 1 < me.route.len() && ahead < sight {
            most = most.min(safe(kind, ahead - 0.3, 0.0));
        }
        (most.max(0.0), passing)
    }

    /// Follows whoever is on the turn or has just left the same lane by another one. `ahead` is how
    /// far off the turn begins.
    fn follow_on_turn(
        &self,
        id: TurnId,
        me: &Vehicle,
        ahead: f64,
        follow: &impl Fn(&mut f64, f64, &Vehicle),
        most: &mut f64,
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
                        && other.rear() < 3.0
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
        follow: &impl Fn(&mut f64, f64, &Vehicle),
        most: &mut f64,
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
        let mut lanes = road.car_lanes();
        if lanes.next() != Some(lane) || lanes.next().is_some() || left < 55.0 || me.speed < 1.0 {
            return false;
        }
        let Some(opposite) = road.opposite else {
            return false;
        };
        let Some(their_lane) = network.link(opposite).car_lanes().next_back() else {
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
                        if me.at >= self.demand.trips[trip].arrives_at {
                            self.on_lane[list].retain(|other| *other != trip);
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
                    if !me.kind.is_bicycle() {
                        self.taken[link] += (seconds - self.taken[link]) * 0.15;
                    }
                    self.on_lane[list].retain(|other| *other != trip);
                    self.claims[turn].retain(|other| *other != trip);
                    self.on_turn[turn].push(trip);
                    let me = self.vehicle_mut(trip);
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
                    self.inbound[list] = (self.inbound[list] - room).max(0.0);
                    self.entered[trip] = self.tick;
                    self.on_turn[id].retain(|other| *other != trip);
                    self.on_lane[list].push(trip);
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
                    if me.speed > 1.5 {
                        continue;
                    }
                    longest = longest.max(link.length - me.rear());
                    let next = me.route.get(me.leg + 1);
                    let turn = next.and_then(|next| {
                        network.onward[id].iter().flatten().find(|turn| {
                            let turn = &network.turns[**turn];
                            turn.to == *next && turn.cycles == me.kind.is_bicycle()
                        })
                    });
                    let movement = turn.map(|turn| (link.to, network.turns[*turn].movement));
                    self.strain.stands(id, movement, me.kind, seconds);
                }
            }
            self.strain.reaches(id, longest / link.length, seconds);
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
            Control::Signals(programme) => Some(programme.light(turn.movement, self.clock())),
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
        for taken in &self.taken {
            hasher.real(*taken);
        }
        hasher.finish()
    }
}
