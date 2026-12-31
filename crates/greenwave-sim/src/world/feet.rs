//! People on foot in the hour: they walk along the roads, wait at the kerb until the light or a gap
//! lets them go, and whoever drives lets those go first who have the right to.
//!
//! Every tick those at the kerb look first and those who drive after them: somebody who turns finds
//! people on the crossing and waits, and somebody who has the way already is let past.

use std::sync::Arc;

use glam::DVec2;

use super::{Ask, COURTESY, Course, PATIENCE, SLOW, STANDS, World};
use crate::controller::Afoot;
use crate::foot::{Crossing, CrossingId, Guard, Half, PACE, Step, TAME, WALK, lasts};
use crate::measure::Fared;
use crate::network::{Control, JunctionId, LinkId, Use, Way};
use crate::signal::{AMBER, CHANGE, Light, Programme, Runs};
use crate::vehicle::{DT, Place, TICKS_PER_SECOND, Vehicle, arrives, turns};

const TICK: u32 = TICKS_PER_SECOND as u32;
/// Seconds people keep between themselves and whoever lets them go.
const CARE: f64 = 1.5;
/// The same where nobody has to: to see the gap, and to be well over before the next one is there.
/// Together with the time they need this is the gap of the Highway Capacity Manual.
const WARY: f64 = 3.0;
/// Metres before a crossing at which those who drive stop.
const LINE: f64 = 1.0;
/// Metres ahead within which somebody at the kerb sees who comes.
const SEES: f64 = 130.0;
/// Seconds a crossing is thought to take before anybody has waited there: at a signal, at a gap and
/// at a zebra crossing.
const FIRST: [f64; 3] = [15.0, 5.0, 1.0];
/// Metres somebody walks round rather than cross where nobody should.
const SHUNS: f64 = 900.0;
/// Ticks at the kerb after which somebody looks for another way.
const GIVES_UP: u32 = 90;
/// Seconds those who drive have green at least before another button is heard.
const RESTS: u32 = 20;

/// Somebody on foot.
#[derive(Clone, Debug, PartialEq)]
pub struct Walker {
    pub way: Vec<Step>,
    pub leg: usize,
    /// Metres of the step he is on.
    pub gone: f64,
    /// Ticks he has waited at this crossing.
    pub waited: u32,
    /// At the kerb or on an island.
    pub waits: bool,
    /// He has the right to go now, and only those who can stop no more keep him.
    wants: bool,
    /// Metres behind him, and of the whole way.
    done: f64,
    whole: f64,
}

/// The signal of a crossing between two junctions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Button {
    pub shows: Shows,
    ticks: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shows {
    /// Green for those who drive.
    #[default]
    Cars,
    /// Amber for them, then red for all.
    Stops,
    /// Green for those on foot.
    Walk,
    /// Red for all, until the slowest is over.
    Clears,
}

/// All about people on foot that changes in an hour.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Feet {
    /// By stroll.
    pub walkers: Vec<Option<Walker>>,
    pub courses: Vec<Course>,
    next: usize,
    /// Who is on each crossing, and who waits at it.
    pub over: Vec<Vec<usize>>,
    pub kerb: Vec<Vec<usize>>,
    /// Seconds people have waited at each lately.
    waits: Vec<f64>,
    /// By junction with signals and phase, the crossings one may use, one bit each.
    opens: Vec<Vec<u64>>,
    /// Ticks until those who have begun to cross at the signals of a junction are over.
    holds: Vec<u32>,
    pub buttons: Vec<Button>,
}

/// What keeps somebody at the kerb.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kept {
    /// Somebody who cannot stop any more.
    Late,
    /// Somebody who goes first.
    First,
}

impl Feet {
    pub(super) fn new(world: &World) -> Self {
        let (network, strolls) = (&world.district.network, world.demand.strolls.len());
        let crossings = &network.paths.crossings;
        let waits = crossings.iter().map(|crossing| {
            let has_signal = |at: JunctionId| {
                matches!(world.plan.control(&world.district, at), Control::Signals(_))
            };
            FIRST[match crossing.guard {
                _ if crossing.junction.is_some_and(has_signal) => 0,
                Guard::Button => 0,
                Guard::Gap => 1,
                Guard::Zebra => 2,
            }]
        });
        Self {
            walkers: vec![None; strolls],
            courses: vec![Course::default(); strolls],
            next: 0,
            over: vec![Vec::new(); crossings.len()],
            kerb: vec![Vec::new(); crossings.len()],
            waits: waits.collect(),
            opens: vec![Vec::new(); network.junctions.len()],
            holds: vec![0; network.junctions.len()],
            buttons: vec![Button::default(); crossings.len()],
        }
    }
}

impl World {
    /// Works out when people may cross at a junction whose signals have changed.
    pub(super) fn set_walks(&mut self, junction: JunctionId) {
        let network = &self.district.network;
        self.feet.opens[junction] = match self.plan.control(&self.district, junction) {
            Control::Signals(programme) => {
                let phases = programme.phases.iter();
                let open = |green| network.paths.open_with(network, junction, green);
                phases.map(|phase| open(phase.green)).collect()
            }
            _ => Vec::new(),
        };
    }

    /// Whether a signal lets people begin to cross now; none where no signal speaks to them.
    #[must_use]
    pub fn walk(&self, id: CrossingId) -> Option<bool> {
        let crossing = &self.district.network.paths.crossings[id];
        if crossing.is_free {
            return None;
        }
        let Some(junction) = crossing.junction else {
            let button = &self.feet.buttons[id];
            return (crossing.guard == Guard::Button).then_some(button.shows == Shows::Walk);
        };
        let Control::Signals(programme) = self.plan.control(&self.district, junction) else {
            return None;
        };
        let opens = &self.feet.opens[junction];
        let bit = 1 << crossing.index;
        if opens.iter().all(|open| open & bit == 0) {
            return None;
        }
        Some(self.may_begin(programme, junction, crossing, opens, bit))
    }

    /// What the signal at a crossing with a button shows those who drive.
    #[must_use]
    pub fn button(&self, id: CrossingId) -> Option<Light> {
        let has_one = self.district.network.paths.crossings[id].guard == Guard::Button;
        let button = &self.feet.buttons[id];
        has_one.then_some(match button.shows {
            Shows::Cars => Light::Green,
            Shows::Stops if button.ticks <= TICK * AMBER => Light::Amber,
            _ => Light::Red,
        })
    }

    fn may_begin(
        &self,
        programme: &Programme,
        junction: JunctionId,
        crossing: &Crossing,
        opens: &[u64],
        bit: u64,
    ) -> bool {
        let shown = &self.shown[junction];
        let has = |phase: usize| opens[phase % opens.len()] & bit != 0;
        if !has(shown.phase) || shown.next.is_some_and(|next| !has(next)) {
            return false;
        }
        if programme.runs != Runs::Fixed {
            // As the green begins, and for as long as nobody else waits for his.
            return shown.next.is_some() || shown.ticks < TICK * WALK || shown.waited == 0;
        }
        if shown.early.is_some_and(|early| early != shown.phase) {
            // The green is about to be cut short for a bus.
            return shown.next.is_none() && shown.ticks < TICK * WALK;
        }
        let count = programme.phases.len();
        let long = |phase: usize| TICK * programme.phases[phase % count].seconds;
        let mut left = match shown.next {
            None => long(shown.phase).saturating_sub(shown.ticks),
            Some(next) => (TICK * CHANGE + long(next)).saturating_sub(shown.ticks),
        };
        let first = shown.next.unwrap_or(shown.phase);
        for phase in (first + 1..first + count).take_while(|phase| has(*phase)) {
            left += TICK * CHANGE + long(phase);
        }
        left >= TICK * lasts(crossing)
    }

    /// Who presses the buttons at the signals of a junction, and how long those on a crossing need.
    pub(super) fn afoot(&self, junction: JunctionId) -> Afoot {
        let opens = &self.feet.opens[junction];
        let mut waiting = vec![0; opens.len()];
        for (index, id) in self.district.network.paths.at[junction].iter().enumerate() {
            let count = self.feet.kerb[*id].len() as u32;
            for (waiting, open) in waiting.iter_mut().zip(opens) {
                if open & (1 << index) != 0 {
                    *waiting += count;
                }
            }
        }
        Afoot {
            waiting,
            holds: self.feet.holds[junction],
        }
    }

    /// Everything about people on foot in a tick, before those who drive look.
    pub(super) fn go_on_foot(&mut self) {
        if self.demand.strolls.is_empty() {
            return;
        }
        for holds in &mut self.feet.holds {
            *holds = holds.saturating_sub(1);
        }
        self.run_buttons();
        while let Some(stroll) = self.demand.strolls.get(self.feet.next)
            && stroll.due <= self.tick
        {
            let number = self.feet.next;
            self.feet.next += 1;
            let (from, to) = (stroll.from, stroll.to);
            let Some(way) = self.way_on_foot(from, to, Some(stroll.is_frail())) else {
                continue;
            };
            let paths = &self.district.network.paths;
            let metres = |way: &[Step]| -> f64 { way.iter().map(|step| paths.metres(*step)).sum() };
            let whole = metres(&way);
            if let Some(straight) = self.way_on_foot(from, to, None) {
                let round = (whole - metres(&straight)) / stroll.pace;
                for step in straight {
                    let Step::Over { crossing: id, .. } = step else {
                        continue;
                    };
                    if round > 1.0 && self.is_shunned(&paths.crossings[id], stroll.is_frail()) {
                        self.strain.shunned[id][0] += round;
                        self.strain.shunned[id][1] += 1.0;
                    }
                }
            }
            self.feet.courses[number].begun = Some(self.tick);
            self.feet.walkers[number] = Some(Walker {
                way,
                leg: 0,
                gone: 0.0,
                waited: 0,
                waits: false,
                wants: false,
                done: 0.0,
                whole,
            });
            self.comes_to(number);
        }
        for number in 0..self.feet.next {
            self.steps(number);
        }
        for id in 0..self.feet.kerb.len() {
            for number in self.feet.kerb[id].clone() {
                self.looks_to_cross(id, number);
            }
        }
    }

    /// The way that takes least time by what people know of the crossings, for somebody frail or
    /// somebody else; or, for nobody, if every road could be crossed anywhere.
    fn way_on_foot(&self, from: usize, to: usize, is_frail: Option<bool>) -> Option<Vec<Step>> {
        let paths = &self.district.network.paths;
        let cost = |id: CrossingId| {
            let crossing = &paths.crossings[id];
            if crossing.is_free {
                return Some(0.0);
            }
            let first = self.feet.kerb[id]
                .iter()
                .filter_map(|one| self.feet.walkers[*one].as_ref());
            let longest = first.map(|one| one.waited).max().unwrap_or(0);
            let waits = self.feet.waits[id].max(f64::from(longest) * DT);
            let is_shunned = is_frail.is_some_and(|frail| self.is_shunned(crossing, frail));
            Some(waits * PACE + if is_shunned { SHUNS } else { 0.0 })
        };
        paths.way(from, to, cost).map(|(way, _)| way)
    }

    /// Whether somebody goes a long way round rather than cross there.
    fn is_shunned(&self, crossing: &Crossing, is_frail: bool) -> bool {
        let is_helped = crossing.guard != Guard::Gap
            || crossing
                .junction
                .is_some_and(|at| !self.feet.opens[at].is_empty());
        !is_helped
            && !crossing.is_free
            && (!crossing.is_open || (is_frail && self.is_hard(crossing)))
    }

    /// Whether one has to cross more than a lane each way at once, or fast traffic.
    fn is_hard(&self, crossing: &Crossing) -> bool {
        let network = &self.district.network;
        let lanes = |half: &Half| {
            let lanes = network.link(half.link).lanes.iter();
            lanes.filter(|lane| lane.of != Use::Bicycles).count()
        };
        let halves = crossing.halves.iter();
        let most = if has_island(crossing) {
            halves.clone().map(lanes).max().unwrap_or(0)
        } else {
            halves.clone().map(lanes).sum()
        };
        let mut limits = halves.map(|half| self.limits[half.link]);
        most > 2 || limits.any(|limit| limit > TAME)
    }

    /// Notes that somebody has come to the beginning of a step.
    fn comes_to(&mut self, number: usize) {
        let me = self.feet.walkers[number].as_mut().expect("he walks");
        match me.way.get(me.leg) {
            None => {
                self.feet.walkers[number] = None;
                self.feet.courses[number].ended = Some(self.tick);
            }
            Some(Step::Over { crossing, .. }) => {
                me.waits = true;
                me.waited = 0;
                self.feet.kerb[*crossing].push(number);
            }
            Some(Step::Along { .. }) => {}
        }
    }

    /// Lets somebody walk for a tick.
    fn steps(&mut self, number: usize) {
        let paths = &self.district.network.paths;
        let pace = self.demand.strolls[number].pace;
        let Some(me) = self.feet.walkers[number].as_mut().filter(|me| !me.waits) else {
            return;
        };
        let step = me.way[me.leg];
        let long = paths.metres(step);
        let before = me.gone;
        me.gone += pace * DT;
        if let Step::Over { crossing, back } = step {
            let one = &paths.crossings[crossing];
            let middle = one.halves[usize::from(back) * (one.halves.len() - 1)].wide;
            if has_island(one) && before < middle && me.gone >= middle {
                // On the island: he looks again.
                me.gone = middle;
                me.waits = true;
                me.waited = 0;
                self.feet.over[crossing].retain(|other| *other != number);
                self.feet.kerb[crossing].push(number);
                return;
            }
        }
        if me.gone < long {
            return;
        }
        me.gone = 0.0;
        me.done += long;
        me.leg += 1;
        if let Step::Over { crossing, .. } = step {
            self.feet.over[crossing].retain(|other| *other != number);
        }
        self.comes_to(number);
    }

    /// Lets somebody at the kerb go if he may and nobody comes.
    fn looks_to_cross(&mut self, id: CrossingId, number: usize) {
        let light = self.walk(id);
        let kept = match light {
            Some(false) => Some(Kept::First),
            _ => self.keeps_at_the_kerb(id, number, light),
        };
        let paths = &self.district.network.paths;
        let crossing = &paths.crossings[id];
        let me = self.feet.walkers[number].as_mut().expect("he waits");
        if kept.is_some() {
            me.waited += 1;
            me.wants = kept == Some(Kept::Late);
            let waited = me.waited;
            if light.is_none() && me.gone == 0.0 && waited.is_multiple_of(GIVES_UP) {
                self.looks_elsewhere(id, number);
            }
            return;
        }
        me.waits = false;
        me.wants = false;
        let waited = f64::from(me.waited) * DT;
        self.feet.waits[id] += (waited - self.feet.waits[id]) * 0.1;
        self.strain.crossings[id][0] += waited;
        self.strain.crossings[id][1] += 1.0;
        if let Some(junction) = crossing.junction.filter(|_| light.is_some()) {
            let holds = &mut self.feet.holds[junction];
            *holds = (*holds).max(TICK * lasts(crossing));
        }
        self.feet.kerb[id].retain(|other| *other != number);
        self.feet.over[id].push(number);
    }

    /// Somebody who has waited long goes to another crossing if that is quicker by now.
    fn looks_elsewhere(&mut self, id: CrossingId, number: usize) {
        let paths = &self.district.network.paths;
        let me = self.feet.walkers[number].as_ref().expect("he waits");
        let Step::Over { back, .. } = me.way[me.leg] else {
            return;
        };
        let here = paths.crossings[id].ends[usize::from(back)];
        let stroll = &self.demand.strolls[number];
        let Some(way) = self.way_on_foot(here, stroll.to, Some(stroll.is_frail())) else {
            return;
        };
        if way.first() == Some(&me.way[me.leg]) {
            return;
        }
        let left: f64 = way.iter().map(|step| paths.metres(*step)).sum();
        self.strain.crossings[id][0] += f64::from(me.waited) * DT;
        self.feet.kerb[id].retain(|other| *other != number);
        let me = self.feet.walkers[number].as_mut().expect("he waits");
        me.waits = false;
        me.whole = me.done + left;
        me.way = way;
        me.leg = 0;
        self.comes_to(number);
    }

    /// Who keeps somebody at the kerb whom no light does.
    fn keeps_at_the_kerb(
        &self,
        id: CrossingId,
        number: usize,
        light: Option<bool>,
    ) -> Option<Kept> {
        let crossing = &self.district.network.paths.crossings[id];
        if crossing.is_free {
            return None;
        }
        let me = self.feet.walkers[number].as_ref().expect("he waits");
        let halves = self.halves_ahead(id, number);
        let lets = light.is_some() || crossing.guard == Guard::Zebra;
        let is_courteous = me.waited > COURTESY && !self.demand.strolls[number].is_frail();
        // Nobody sets out before the whole road is free, up to the island if there is one.
        let over = halves.last().map_or(0.0, |(.., to)| *to);
        let kept = halves.into_iter().filter_map(|(half, from, to)| {
            let when = if lets {
                [from, to + CARE]
            } else {
                [0.0, over + WARY]
            };
            self.keeps_off(crossing, &half, when, lets, is_courteous)
        });
        kept.max()
    }

    /// The parts of a crossing somebody has before him without an island between, and the seconds
    /// after which he comes onto each and is over it.
    fn halves_ahead(&self, id: CrossingId, number: usize) -> Vec<(Half, f64, f64)> {
        let crossing = &self.district.network.paths.crossings[id];
        let me = self.feet.walkers[number].as_ref().expect("he crosses");
        let pace = self.demand.strolls[number].pace;
        let is_back = matches!(me.way[me.leg], Step::Over { back: true, .. });
        let mut ahead = Vec::new();
        let mut from = -me.gone;
        for index in 0..crossing.halves.len() {
            let last = crossing.halves.len() - 1;
            let half = crossing.halves[if is_back { last - index } else { index }];
            let to = from + half.wide;
            if to > 0.01 {
                ahead.push((half, from.max(0.0) / pace, to / pace));
                if has_island(crossing) {
                    break;
                }
            }
            from = to;
        }
        ahead
    }

    /// Who keeps people off one half of a crossing for some seconds. Where whoever drives `lets`
    /// them go, only those do who cannot stop any more.
    fn keeps_off(
        &self,
        crossing: &Crossing,
        half: &Half,
        [from, to]: [f64; 2],
        lets: bool,
        is_courteous: bool,
    ) -> Option<Kept> {
        let network = &self.district.network;
        let link = network.link(half.link);
        let limit = self.limits[half.link];
        let meets = |them: &Vehicle, metres: f64| {
            let most = limit.min(them.kind.fastest());
            arrives(them.kind, metres, them.speed, most) < to
                && arrives(them.kind, metres + them.kind.length(), them.speed, most) + 0.5 > from
        };
        let stands = |them: &Vehicle| them.speed < STANDS && them.stood > PATIENCE;
        let is_mouth = crossing.junction.is_some();
        let is_entry = is_mouth && half.at <= 0.0;
        let mut kept = None;
        for lane in 0..link.lanes.len() {
            if link.lanes[lane].apart && link.lanes[lane].of == Use::Bicycles {
                continue;
            }
            for trip in &self.on_lane[network.lane(half.link, lane)] {
                let them = self.vehicle(*trip);
                let metres = half.at - them.at;
                if metres > SEES {
                    break;
                }
                if metres < 0.0 {
                    // Its rear is still there; round one that stands people walk.
                    let is_on_it = them.rear() < half.at && them.speed >= STANDS;
                    let leaves = (half.at - them.rear()) / them.speed.max(STANDS);
                    if is_on_it && leaves > from {
                        kept = kept.max(Some(Kept::Late));
                    }
                    continue;
                }
                if stands(them) || !meets(them, metres) {
                    continue;
                }
                let has_way = is_mouth && !them.granted.is_empty();
                let stops = them.speed * them.speed / (2.0 * them.kind.firm()) + LINE;
                if has_way || stops > metres {
                    kept = kept.max(Some(Kept::Late));
                } else if !lets && !(is_courteous && them.speed < SLOW) {
                    return Some(Kept::First);
                }
            }
        }
        // Those who come over the junction before the link.
        if !is_entry && half.at > SEES {
            return kept;
        }
        for id in &network.junctions[link.from].turns {
            let turn = &network.turns[*id];
            if turn.to != half.link {
                continue;
            }
            for trip in self.on_turn[*id].iter().chain(&self.claims[*id]) {
                let them = self.vehicle(*trip);
                let metres = match them.place {
                    Place::Turn(on) if on == *id => turn.length - them.at,
                    _ => self.distance(them, *id) + turn.length,
                };
                let is_free = stands(them) || them.waits_at.is_some();
                if !is_free && meets(them, metres + half.at) {
                    kept = kept.max(Some(Kept::Late));
                }
            }
        }
        if !is_entry || lets {
            return kept;
        }
        // Those who go straight on into the road have not asked yet, but they go first.
        for from in &network.junctions[link.from].arriving {
            let road = network.link(*from);
            for lane in 0..road.lanes.len() {
                for trip in &self.on_lane[network.lane(*from, lane)] {
                    let them = self.vehicle(*trip);
                    let metres = road.length - them.at;
                    if metres > SEES {
                        break;
                    }
                    if !them.granted.is_empty()
                        || stands(them)
                        || them.route.get(them.leg + 1) != Some(&half.link)
                        || (is_courteous && them.speed < SLOW)
                    {
                        continue;
                    }
                    let Some(turn) = self.first_turn(*from, them) else {
                        continue;
                    };
                    let turn = &network.turns[turn];
                    if turn.way == Way::Through && meets(them, metres + turn.length) {
                        return Some(Kept::First);
                    }
                }
            }
        }
        kept
    }

    /// Whether anybody is on that part of a crossing between two moments from now, or, where
    /// whoever drives `lets` people go, is about to be.
    fn is_walked(&self, id: CrossingId, link: LinkId, begins: f64, ends: f64, lets: bool) -> bool {
        let meets = |number: &usize| {
            let halves = self.halves_ahead(id, *number);
            let mine = halves.iter().find(|(half, ..)| half.link == link);
            mine.is_some_and(|(_, from, to)| begins < to + 0.5 && ends + 0.5 > *from)
        };
        let wants = |number: &&usize| {
            let me = self.feet.walkers[**number].as_ref();
            me.is_some_and(|me| me.wants)
        };
        self.feet.over[id].iter().any(meets)
            || (lets && self.feet.kerb[id].iter().filter(wants).any(meets))
    }

    /// The crossing at which people keep somebody from going over the junction, whose turn begins
    /// `ahead` metres off, or began so many behind.
    pub(super) fn walked(&self, ask: &Ask, ahead: f64) -> Option<CrossingId> {
        if self.demand.strolls.is_empty() {
            return None;
        }
        let network = &self.district.network;
        let me = self.vehicle(ask.trip);
        let turn = &network.turns[ask.turn];
        let most = self.rounds(me.kind, ask.turn).0.min(self.limits[turn.to]);
        let most = most.min(me.kind.fastest());
        let gone = (-ahead).max(0.0);
        let reach = |metres: f64| turns(me.kind, ahead.max(0.0), metres - gone, me.speed, most);
        let long = me.kind.length() + LINE;
        let is_zebra = |id: CrossingId| {
            network.paths.crossings[id].guard == Guard::Zebra && self.walk(id).is_none()
        };
        let [_, out_of] = network.paths.mouths[turn.from];
        if let Some(id) = out_of.filter(|_| ahead > 0.0)
            && self.is_walked(id, turn.from, reach(0.0), reach(long), is_zebra(id))
        {
            return Some(id);
        }
        let [into, _] = network.paths.mouths[turn.to];
        let (begins, ends) = (reach(turn.length), reach(turn.length + long));
        into.filter(|id| {
            let lets = turn.way != Way::Through || is_zebra(*id);
            self.is_walked(*id, turn.to, begins, ends, lets)
        })
    }

    /// Metres to the line somebody has to stop at before people who cross a link that begins
    /// `ahead` metres off, or began so many behind, as far as `sight`.
    pub(super) fn line_for_walkers(
        &self,
        me: &Vehicle,
        link: LinkId,
        ahead: f64,
        sight: f64,
    ) -> Option<f64> {
        let paths = &self.district.network.paths;
        let entry = paths.mouths[link][0].into_iter();
        let crossings = entry.chain(paths.on[link].iter().copied());
        let lines = crossings.filter_map(|id| {
            let crossing = &paths.crossings[id];
            let half = crossing.halves.iter().find(|half| half.link == link)?;
            let metres = ahead + half.at - LINE;
            if metres <= 0.0 || metres > sight || crossing.is_free {
                return None;
            }
            let can_stop = me.speed * me.speed / (2.0 * me.kind.firm()) <= metres;
            let button = &self.feet.buttons[id];
            let is_red = match button.shows {
                Shows::Cars => false,
                Shows::Stops => can_stop || button.ticks > TICK * AMBER,
                Shows::Walk | Shows::Clears => true,
            };
            if is_red {
                return Some(metres);
            }
            if self.feet.over[id].is_empty() && self.feet.kerb[id].is_empty() {
                return None;
            }
            let most = self.limits[link].min(me.kind.fastest());
            let reach = |metres: f64| arrives(me.kind, metres, me.speed, most);
            let lets = crossing.guard == Guard::Zebra && can_stop && self.walk(id).is_none();
            let long = me.kind.length() + 2.0 * LINE;
            self.is_walked(id, link, reach(metres), reach(metres + long), lets)
                .then_some(metres)
        });
        lines.min_by(f64::total_cmp)
    }

    fn run_buttons(&mut self) {
        let district = Arc::clone(&self.district);
        for (id, crossing) in district.network.paths.crossings.iter().enumerate() {
            if crossing.guard != Guard::Button {
                continue;
            }
            let is_pressed = !self.feet.kerb[id].is_empty();
            let button = &mut self.feet.buttons[id];
            button.ticks += 1;
            let clears = crossing.wide() / crate::foot::SLOWEST;
            let next = match button.shows {
                Shows::Cars => {
                    // At the hour's beginning the last green is long ago.
                    let is_rested =
                        button.ticks >= TICK * RESTS || self.tick < u64::from(TICK * RESTS);
                    (is_pressed && is_rested).then_some(Shows::Stops)
                }
                Shows::Stops => (button.ticks >= TICK * CHANGE).then_some(Shows::Walk),
                Shows::Walk => (button.ticks >= TICK * WALK).then_some(Shows::Clears),
                Shows::Clears => (f64::from(button.ticks) * DT >= clears).then_some(Shows::Cars),
            };
            if let Some(shows) = next {
                *button = Button { shows, ticks: 0 };
            }
        }
    }

    /// Where somebody on foot is, and where he heads.
    #[must_use]
    pub fn on_foot(&self, me: &Walker) -> (DVec2, DVec2) {
        let network = &self.district.network;
        let step = me.way[me.leg];
        let share = me.gone / network.paths.metres(step).max(0.1);
        network.paths.place(network, step, share.clamp(0.0, 1.0))
    }

    /// How those fared who walk.
    pub(crate) fn walkers_fared(&self) -> Fared {
        let mut fared = Fared::default();
        for ((stroll, course), walker) in
            (self.demand.strolls.iter().zip(&self.feet.courses)).zip(&self.feet.walkers)
        {
            if stroll.due >= self.tick {
                break;
            }
            fared.due += 1;
            let until = course.ended.unwrap_or(self.tick);
            fared.taken += (until - stroll.due) as f64 * DT;
            if course.ended.is_some() {
                fared.arrived += 1;
                fared.empty += stroll.empty;
            } else if let Some(me) = walker {
                fared.empty += stroll.empty * ((me.done + me.gone) / me.whole.max(1.0)).min(1.0);
            }
        }
        fared
    }
}

/// Whether one stops in the middle: at a signal between two junctions one goes over at once.
fn has_island(crossing: &Crossing) -> bool {
    crossing.island && crossing.halves.len() > 1 && crossing.guard != Guard::Button
}
