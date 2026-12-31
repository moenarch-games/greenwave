//! Where people walk: a pavement on both sides of every road that allows it, corners where these
//! meet, and the places where one gets from one side to the other. All of it follows from the
//! links and their lanes, as the turns do.
//!
//! At a junction the roads lie around it like spokes. Between two of them is a corner, and over
//! each of them a crossing leads from the corner on its one side to that on its other.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::demand::{Hour, SPAN, moment};
use crate::geometry::{along, heading, length, side};
use crate::hash::Scatter;
use crate::network::{Class, JunctionId, Link, LinkId, Movement, Network, Turn, Use, Way};
use crate::vehicle::TICKS_PER_SECOND;

pub type CornerId = usize;
pub type CrossingId = usize;

/// Metres a second somebody walks on the average. Interim, as all about people on foot here:
/// Q49.i14 and those after it in the decision atlas.
pub const PACE: f64 = 1.3;
/// The pace the slowest still has to get across at before the others have green.
pub const SLOWEST: f64 = 1.0;
/// Who walks slower than this is old or a child or has one by the hand: one in five. They cross no
/// road by a gap where there is more than a lane each way or more than 50 km/h, unless it would be
/// very far round, and count on nobody's courtesy. Interim: Q49.i14 in the decision atlas.
const FRAIL: f64 = 1.12;
/// The least people see green for before it says that nobody should begin any more.
pub const WALK: u32 = 5;
/// Nearer than this to the houses or to each other, two crossings of a road are one.
const SAME: f64 = 25.0;
/// The same at the mouth of a junction.
const MOUTH: f64 = 10.0;
/// Roads faster than this nobody crosses between two junctions, in metres a second: 50 km/h.
pub const TAME: f64 = 50.5 / 3.6;

/// What helps people over a road where no signal of a junction does.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum Guard {
    /// Nothing: they wait for a gap.
    #[default]
    Gap,
    /// Whoever drives has to let them go.
    Zebra,
    /// A signal of its own, which stops those who drive once somebody has pressed its button.
    Button,
}

/// A place the map has where people cross a road.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub link: LinkId,
    /// Metres along the link.
    pub at: f64,
    pub guard: Guard,
    /// People can wait in the middle.
    pub island: bool,
}

/// What an engineer gives people to get over a road by, in place of what they found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Help {
    pub guard: Guard,
    /// They can wait in the middle.
    pub island: bool,
}

/// By crossing.
pub type Helps = BTreeMap<CrossingId, Help>;

/// The part of a crossing that one direction of the road takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Half {
    pub link: LinkId,
    /// Metres along the link.
    pub at: f64,
    pub wide: f64,
}

/// A way over a road.
#[derive(Clone, Debug, PartialEq)]
pub struct Crossing {
    /// The corners it joins.
    pub ends: [CornerId; 2],
    /// What one crosses, coming from the first of its ends. At a junction that is first the lanes
    /// that lead away from it.
    pub halves: Vec<Half>,
    /// The junction whose road it crosses right at its mouth; none between two junctions.
    pub junction: Option<JunctionId>,
    pub guard: Guard,
    pub island: bool,
    /// Its place among those of its junction.
    pub index: usize,
    /// Nobody with an engine comes there.
    pub is_free: bool,
    /// Whether people are allowed to cross there without a signal.
    pub is_open: bool,
}

impl Crossing {
    #[must_use]
    pub fn wide(&self) -> f64 {
        self.halves.iter().map(|half| half.wide).sum()
    }

    /// Seconds the slowest needs to get across: with an island, over the wider half of it.
    #[must_use]
    pub fn clears(&self) -> f64 {
        let widest = self.halves.iter().map(|half| half.wide).fold(0.0, f64::max);
        let wide = if self.island { widest } else { self.wide() };
        wide / SLOWEST
    }
}

/// A piece of pavement along one side of a road.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pavement {
    pub ends: [CornerId; 2],
    /// The road by the first of its links, and whether it lies on the right of that one's path.
    pub link: LinkId,
    pub right: bool,
    /// From where along the link to where.
    pub from: f64,
    pub to: f64,
}

/// One step of a way on foot, from the first of the piece's ends to the other or back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Along { pavement: usize, back: bool },
    Over { crossing: CrossingId, back: bool },
}

/// All of it for a network.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paths {
    /// Where each corner is, about.
    pub corners: Vec<DVec2>,
    pub pavements: Vec<Pavement>,
    pub crossings: Vec<Crossing>,
    /// The steps that lead away from each corner, and where to.
    onward: Vec<Vec<(Step, CornerId)>>,
    /// The corners on both sides of a road before its houses, by the first of its links.
    doors: Vec<Option<[CornerId; 2]>>,
    /// The first corner of each junction.
    first: Vec<CornerId>,
    /// The crossings right at each junction.
    pub at: Vec<Vec<CrossingId>>,
    /// Those between junctions, by link.
    pub on: Vec<Vec<CrossingId>>,
    /// The crossing at the beginning and at the end of each link.
    pub mouths: Vec<[Option<CrossingId>; 2]>,
}

/// Metres of a road without houses from which on it has a place to cross in the middle too.
const LONG: f64 = 120.0;

/// Whether people walk beside a link of this kind.
fn is_walked(network: &Network, link: LinkId) -> bool {
    let link = network.link(link);
    link.walking && link.class > Class::Trunk
}

impl Paths {
    #[must_use]
    pub fn new(network: &Network) -> Self {
        let links = network.links();
        let mut paths = Self {
            at: vec![Vec::new(); network.junctions.len()],
            on: vec![Vec::new(); links.len()],
            mouths: vec![[None; 2]; links.len()],
            doors: vec![None; links.len()],
            ..Self::default()
        };
        // Each road once, by its first link.
        let roads: Vec<LinkId> = (0..links.len())
            .filter(|link| links[*link].opposite.is_none_or(|back| *link < back))
            .collect();
        // The spokes of each junction: the road, and whether it is the end of its path.
        let mut spokes: Vec<Vec<(f64, LinkId, bool)>> = vec![Vec::new(); network.junctions.len()];
        for road in &roads {
            let link = &links[*road];
            for (junction, end) in [(link.from, false), (link.to, true)] {
                let ahead = heading(&link.path, end);
                let out = if end { -ahead } else { ahead };
                spokes[junction].push((libm::atan2(out.y, out.x), *road, end));
            }
        }
        // The corner to the right and to the left of each end of a road, looking out from the
        // junction.
        let mut beside = vec![[[0; 2]; 2]; links.len()];
        for (junction, spokes) in spokes.iter_mut().enumerate() {
            spokes.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
            let first = paths.corners.len();
            paths.first.push(first);
            let count = spokes.len();
            for (index, (_, road, end)) in spokes.iter().enumerate() {
                // The corner after a spoke, against the clock, lies on its left.
                beside[*road][usize::from(*end)] =
                    [first + (index + count - 1) % count, first + index];
                paths.corners.push(network.junctions[junction].at);
            }
        }
        let mut is_met = vec![false; network.junctions.len()];
        for road in roads.iter().filter(|road| is_walked(network, **road)) {
            is_met[links[*road].from] = true;
            is_met[links[*road].to] = true;
        }
        for road in &roads {
            paths.lay(network, *road, beside[*road], &is_met);
        }
        paths.connect();
        paths
    }

    /// The pavements of a road, and what crosses it. `beside` has the corners at its beginning and
    /// at its end, to the right and to the left of who looks out from there.
    fn lay(
        &mut self,
        network: &Network,
        road: LinkId,
        beside: [[CornerId; 2]; 2],
        is_met: &[bool],
    ) {
        let link = network.link(road);
        let back = link.opposite;
        let long = link.length;
        let [begin, end] = beside;
        // Along the path: what is right at the beginning is left for who looks back from the end.
        let (mut right, mut left) = (vec![(0.0, begin[0])], vec![(0.0, begin[1])]);
        let is_open = |id: LinkId| network.link(id).is_open();
        let half = |id: LinkId, at: f64| Half {
            link: id,
            at,
            wide: on_foot_over(network, id),
        };
        let is_free = [Some(road), back].into_iter().flatten().all(|id| {
            !network.link(id).for_cars() && network.link(id).bus_lanes().next().is_none()
        });
        // What the map has on it, by metres along the path.
        let on_map: Vec<Place> = (network.plain.crossings.iter())
            .filter_map(|place| {
                let at = if place.link == road {
                    place.at
                } else if Some(place.link) == back {
                    long - place.at
                } else {
                    return None;
                };
                // A signal of its own stands before the junction, however near.
                let at = if place.guard == Guard::Button && long > 3.0 * MOUTH {
                    at.clamp(MOUTH, long - MOUTH)
                } else {
                    at
                };
                Some(Place { at, ..*place })
            })
            .collect();
        let is_between = |place: &Place| {
            let near = if place.guard == Guard::Gap {
                SAME
            } else {
                MOUTH - 0.01
            };
            place.at > near && place.at < long - near
        };
        // At both of its ends, coming from the right of who looks out: first those who leave.
        for (is_end, corners, junction) in [(false, begin, link.from), (true, end, link.to)] {
            // Nobody walks there, or the road ends and one goes round it.
            if corners[0] == corners[1] || !is_met[junction] {
                continue;
            }
            let (away, towards) = if is_end {
                (back, Some(road))
            } else {
                (Some(road), back)
            };
            let mut halves = Vec::new();
            if let Some(id) = away.filter(|id| is_open(*id)) {
                halves.push(half(id, 0.0));
            }
            if let Some(id) = towards.filter(|id| is_open(*id)) {
                halves.push(half(id, network.link(id).length));
            }
            let mouth = if is_end { long } else { 0.0 };
            let near = |place: &&Place| (place.at - mouth).abs() < SAME && !is_between(place);
            let known: Vec<&Place> = on_map.iter().filter(near).collect();
            let id = self.crossings.len();
            for half in &halves {
                self.mouths[half.link][usize::from(half.at > 0.0)] = Some(id);
            }
            let index = self.at[junction].len();
            self.at[junction].push(id);
            self.crossings.push(Crossing {
                index,
                ends: corners,
                halves,
                junction: Some(junction),
                guard: if known.iter().any(|place| place.guard == Guard::Zebra) {
                    Guard::Zebra
                } else {
                    Guard::Gap
                },
                island: known.iter().any(|place| place.island),
                is_free,
                is_open: link.class > Class::Trunk,
            });
        }
        // Between them, where the map has one and before the houses.
        let mut middle: Vec<(f64, Guard, bool, bool)> = Vec::new();
        for place in on_map.iter().filter(|place| is_between(place)) {
            match middle
                .iter_mut()
                .find(|one| (one.0 - place.at).abs() < SAME)
            {
                Some(one) => {
                    if place.guard > one.1 {
                        (one.0, one.1) = (place.at, place.guard);
                    }
                    one.2 |= place.island;
                }
                None => middle.push((place.at, place.guard, place.island, true)),
            }
        }
        let has_doors = is_walked(network, road)
            && (link.homes + link.jobs > 0.0
                || back.is_some_and(|back| {
                    let back = network.link(back);
                    back.homes + back.jobs > 0.0
                }));
        let door = long / 2.0;
        let is_long = is_walked(network, road) && long > LONG;
        if (has_doors || is_long) && middle.iter().all(|one| (one.0 - door).abs() > SAME) {
            let narrow = [Some(road), back].into_iter().flatten().all(|id| {
                network.link(id).car_lanes().count() < 2 && network.link(id).limit < TAME
            });
            middle.push((door, Guard::Gap, false, narrow));
        }
        middle.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (at, guard, island, may_cross) in middle {
            let (place, to) = along(&link.path, at * length(&link.path) / long.max(0.1));
            let corners = [self.corners.len(), self.corners.len() + 1];
            for hand in [1.0, -1.0] {
                self.corners
                    .push(place + side(to) * hand * (link.width() + 1.5));
            }
            right.push((at, corners[0]));
            left.push((at, corners[1]));
            // From the right of the path: first those who drive along it.
            let mut halves = Vec::new();
            if is_open(road) {
                halves.push(half(road, at));
            }
            if let Some(back) = back.filter(|back| is_open(*back)) {
                halves.push(half(back, network.link(back).length - at));
            }
            let id = self.crossings.len();
            for half in &halves {
                self.on[half.link].push(id);
            }
            self.crossings.push(Crossing {
                index: 0,
                ends: corners,
                halves,
                junction: None,
                guard,
                island,
                is_free,
                is_open: may_cross,
            });
            if has_doors {
                let was = self.doors[road];
                let near = |corner: CornerId| {
                    right
                        .iter()
                        .find(|one| one.1 == corner)
                        .map_or(f64::MAX, |one| (one.0 - door).abs())
                };
                if was.is_none_or(|was| near(was[0]) > (at - door).abs()) {
                    self.doors[road] = Some(corners);
                }
            }
        }
        right.push((long, end[1]));
        left.push((long, end[0]));
        if !is_walked(network, road) {
            return;
        }
        for (list, is_right) in [(right, true), (left, false)] {
            for pair in list.windows(2) {
                self.pavements.push(Pavement {
                    ends: [pair[0].1, pair[1].1],
                    link: road,
                    right: is_right,
                    from: pair[0].0,
                    to: pair[1].0,
                });
            }
        }
    }

    fn connect(&mut self) {
        self.onward = vec![Vec::new(); self.corners.len()];
        let steps = (0..self.pavements.len())
            .map(|pavement| (self.pavements[pavement].ends, true, pavement))
            .chain((0..self.crossings.len()).map(|one| (self.crossings[one].ends, false, one)));
        for (ends, is_along, id) in steps.collect::<Vec<_>>() {
            for back in [false, true] {
                let step = if is_along {
                    Step::Along { pavement: id, back }
                } else {
                    Step::Over { crossing: id, back }
                };
                let [from, to] = if back { [ends[1], ends[0]] } else { ends };
                self.onward[from].push((step, to));
            }
        }
    }

    /// The corners on both sides of a road where its people come out of their houses.
    #[must_use]
    pub fn doors(&self, link: LinkId) -> Option<[CornerId; 2]> {
        self.doors[link]
    }

    /// A corner of a junction, the only one where a road ends.
    #[must_use]
    pub fn corner(&self, junction: JunctionId) -> CornerId {
        self.first[junction]
    }

    /// Metres of a step.
    #[must_use]
    pub fn metres(&self, step: Step) -> f64 {
        match step {
            Step::Along { pavement, .. } => {
                let pavement = &self.pavements[pavement];
                pavement.to - pavement.from
            }
            Step::Over { crossing, .. } => self.crossings[crossing].wide(),
        }
    }

    /// The quickest way from one corner to another, if one costs `cost` metres more than the
    /// steps are long; and how long it is, with these.
    pub fn way(
        &self,
        from: CornerId,
        to: CornerId,
        cost: impl Fn(CrossingId) -> Option<f64>,
    ) -> Option<(Vec<Step>, f64)> {
        // Whole millimetres, so that sums do not depend on their order.
        let whole = |metres: f64| (metres * 1000.0) as u64;
        // Never more than what is left: roads end a little before their junction's middle.
        let left = |at: CornerId| whole(0.7 * self.corners[at].distance(self.corners[to]));
        let mut best = vec![u64::MAX; self.corners.len()];
        let mut before: Vec<Option<(Step, CornerId)>> = vec![None; self.corners.len()];
        let mut open = BinaryHeap::from([Reverse((left(from), from))]);
        best[from] = 0;
        while let Some(Reverse((guess, at))) = open.pop() {
            if at == to {
                let mut way = Vec::new();
                let mut corner = to;
                while let Some((step, last)) = before[corner] {
                    way.push(step);
                    corner = last;
                }
                way.reverse();
                return Some((way, best[to] as f64 / 1000.0));
            }
            if guess > best[at].saturating_add(left(at)) {
                continue;
            }
            for (step, next) in &self.onward[at] {
                let more = match step {
                    Step::Along { .. } => 0.0,
                    Step::Over { crossing, .. } => match cost(*crossing) {
                        Some(more) => more,
                        None => continue,
                    },
                };
                let spent = best[at] + whole(self.metres(*step) + more);
                if spent < best[*next] {
                    best[*next] = spent;
                    before[*next] = Some((*step, at));
                    open.push(Reverse((spent + left(*next), *next)));
                }
            }
        }
        None
    }

    /// The same if nobody were on the roads: one may cross anywhere at once.
    #[must_use]
    pub fn empty(&self, from: CornerId, to: CornerId) -> Option<f64> {
        self.way(from, to, |_| Some(0.0)).map(|(_, metres)| metres)
    }

    /// Where somebody is who has gone `share` of a step, and where he looks.
    #[must_use]
    pub fn place(&self, network: &Network, step: Step, share: f64) -> (DVec2, DVec2) {
        let edge = |link: LinkId, right: bool, at: f64| {
            let road = network.link(link);
            let (place, to) = along(&road.path, at * length(&road.path) / road.length.max(0.1));
            let kerb = if right {
                road.kerb
            } else {
                match road.opposite.filter(|back| network.link(*back).is_open()) {
                    Some(back) => network.link(back).kerb,
                    None => road.width() - road.kerb,
                }
            };
            let out = side(to) * if right { 1.0 } else { -1.0 };
            (place + out * (kerb + 1.2), to)
        };
        match step {
            Step::Along { pavement, back } => {
                let one = &self.pavements[pavement];
                let share = if back { 1.0 - share } else { share };
                let (at, to) = edge(one.link, one.right, one.from + share * (one.to - one.from));
                (at, if back { -to } else { to })
            }
            Step::Over { crossing, back } => {
                let one = &self.crossings[crossing];
                let Some(first) = one.halves.first() else {
                    return (self.corners[one.ends[0]], DVec2::X);
                };
                // The right of the link that is crossed first is where one begins.
                let inset = if one.junction.is_some() { 1.5 } else { 0.0 };
                let road = network.link(first.link);
                let at = first.at.clamp(inset, (road.length - inset).max(inset));
                // Whoever crosses only those who come begins on their left.
                let is_away = one.junction.is_none() || first.at <= 0.0;
                let [mut a, mut b] = [is_away, !is_away].map(|right| edge(first.link, right, at).0);
                if back {
                    std::mem::swap(&mut a, &mut b);
                }
                (a + (b - a) * share, (b - a).normalize_or_zero())
            }
        }
    }

    /// The crossings of a junction that people may use while these movements have green, one bit
    /// each in the order of [`Paths::at`]: nobody comes from the road they cross, and whoever goes
    /// into it has turned and lets them go. Who turns left while the rest of his road has
    /// red has an arrow, and lets nobody.
    #[must_use]
    pub fn open_with(&self, network: &Network, junction: JunctionId, green: u64) -> u64 {
        let place = &network.junctions[junction];
        let has = |movement: usize| green & (1 << movement) != 0;
        let goes = |turn: &&Turn| has(turn.movement);
        let turns = || {
            place
                .turns
                .iter()
                .map(|turn| &network.turns[*turn])
                .filter(goes)
        };
        let has_arrow = |turn: &Turn| {
            let is_other = |(index, one): (usize, &Movement)| {
                one.from == turn.from && index != turn.movement && !has(index)
            };
            place.movements[turn.movement].left && place.movements.iter().enumerate().any(is_other)
        };
        let is_open = |crossing: &Crossing| {
            crossing.halves.iter().all(|half| {
                if half.at > 0.0 {
                    turns().all(|turn| turn.from != half.link)
                } else {
                    turns()
                        .filter(|turn| turn.to == half.link)
                        .all(|turn| turn.way != Way::Through && !has_arrow(turn))
                }
            })
        };
        let all = self.at[junction].iter().enumerate();
        all.filter(|(_, id)| {
            let crossing = &self.crossings[**id];
            crossing.is_free || is_open(crossing)
        })
        .fold(0, |bits, (index, _)| bits | 1 << index)
    }

    /// The crossings of a junction that people may use in each of these phases. Where they have one
    /// for themselves, they go in no other.
    #[must_use]
    pub fn opens(&self, network: &Network, junction: JunctionId, phases: &[u64]) -> Vec<u64> {
        let is_own = phases.contains(&0);
        let phases = phases.iter().map(|green| {
            if is_own && *green != 0 {
                0
            } else {
                self.open_with(network, junction, *green)
            }
        });
        phases.collect()
    }

    /// Gives people other help at some crossings.
    pub fn help(&mut self, helps: &Helps) {
        for (id, help) in helps {
            let crossing = &mut self.crossings[*id];
            (crossing.guard, crossing.island) = (help.guard, help.island);
            crossing.is_open |= help.guard != Guard::Gap || help.island;
        }
    }

    /// The place nearest to the middle of the road from one junction to the next at which one crosses it.
    #[must_use]
    pub fn between(&self, network: &Network, [from, to]: [JunctionId; 2]) -> Option<CrossingId> {
        let mut links = network.links().iter().enumerate();
        let joins = |link: &Link| link.from == from && link.to == to && link.is_open();
        let (id, link) = links.find(|(_, link)| joins(link))?;
        let off = |crossing: &CrossingId| {
            let halves = &self.crossings[*crossing].halves;
            let half = halves.iter().find(|half| half.link == id);
            half.map_or(f64::MAX, |half| (half.at - link.length / 2.0).abs())
        };
        let on = self.on[id].iter().copied();
        on.min_by(|a, b| off(a).total_cmp(&off(b)))
    }

    /// Seconds each of these phases has to have green at least so that everybody gets over every
    /// road in one of them: in the first in which he may.
    #[must_use]
    pub fn least(&self, network: &Network, junction: JunctionId, phases: &[u64]) -> Vec<u32> {
        let mut least = vec![0; phases.len()];
        let open = self.opens(network, junction, phases);
        for (index, id) in self.at[junction].iter().enumerate() {
            let crossing = &self.crossings[*id];
            if crossing.is_free {
                continue;
            }
            if let Some(phase) = open.iter().position(|bits| bits & (1 << index) != 0) {
                least[phase] = least[phase].max(needs(crossing));
            }
        }
        least
    }
}

/// Seconds of green in which people get over a crossing: some to see it, and what the slowest needs
/// beyond the change to the next phase.
#[must_use]
pub fn needs(crossing: &Crossing) -> u32 {
    WALK + lasts(crossing)
}

/// Seconds before the end of the green from which nobody begins to cross any more.
#[must_use]
pub fn lasts(crossing: &Crossing) -> u32 {
    (crossing.clears() - f64::from(crate::signal::CHANGE))
        .max(0.0)
        .ceil() as u32
}

/// Metres one walks over the lanes of a link; a track beside the road is none of it.
fn on_foot_over(network: &Network, link: LinkId) -> f64 {
    let lanes = network.link(link).lanes.iter();
    let on_it =
        lanes.filter(|lane| lane.short.is_none() && (!lane.apart || lane.of != Use::Bicycles));
    on_it.map(|lane| lane.wide).sum()
}

/// Somebody who walks all the way.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroll {
    /// The tick he wants to set out at.
    pub due: u64,
    pub from: CornerId,
    pub to: CornerId,
    /// Metres a second he walks.
    pub pace: f64,
    /// Seconds the way takes if he could cross every road anywhere at once.
    pub empty: f64,
}

impl Stroll {
    /// Whether he keeps away from wide and fast roads where nothing helps him over.
    #[must_use]
    pub fn is_frail(&self) -> bool {
        self.pace < FRAIL
    }

    /// Somebody of any age who has so many metres to walk.
    pub(crate) fn new(
        due: u64,
        [from, to]: [CornerId; 2],
        metres: f64,
        scatter: &mut Scatter,
    ) -> Self {
        let pace = some_pace(scatter);
        Self {
            due,
            from,
            to,
            pace,
            empty: metres / pace,
        }
    }
}

fn some_pace(scatter: &mut Scatter) -> f64 {
    scatter.between(SLOWEST, 2.0 * PACE - SLOWEST)
}

/// Of those who set out from their houses, how many walk against how many go by car or bicycle.
/// The district's traffic is not as much as its roads suggest, but its people are all there.
/// Interim, as all that follows: Q49.i14 in the decision atlas.
const ON_FOOT: f64 = 0.3;
/// Those who come into the district on foot, against those who set out in it.
const FROM_OUTSIDE: f64 = 0.5;
/// Metres after which few still walk, and the least anybody does.
const FAR: f64 = 400.0;
const NEAR: f64 = 80.0;

/// A place where people begin to walk, or stop.
struct Door {
    /// On both sides of the road, or twice the same corner.
    corners: [CornerId; 2],
    at: DVec2,
    weight: f64,
}

/// Those who walk in `hour`, who are the same whatever the engineer does. `volume` makes them more
/// or fewer.
#[must_use]
pub fn strolls(network: &Network, hour: Hour, seed: u64, volume: f64) -> Vec<Stroll> {
    let [origins, targets] = doors(network, hour);
    let mut strolls = Vec::new();
    if origins.is_empty() || targets.is_empty() || volume <= 0.0 {
        return strolls;
    }
    let mut scatter = Scatter::new(seed ^ (hour as u64) << 40, 14);
    let totals = |weights: &mut dyn Iterator<Item = f64>| -> Vec<f64> {
        let sums = weights.scan(0.0, |sum, weight| {
            *sum += weight;
            Some(*sum)
        });
        sums.collect()
    };
    let from = totals(&mut origins.iter().map(|door| door.weight));
    let count = from[from.len() - 1] * volume * SPAN as f64 / 3600.0;
    let mut known: BTreeMap<(CornerId, CornerId), Option<f64>> = BTreeMap::new();
    for _ in 0..count.round() as usize {
        let origin = &origins[scatter.by(&from)];
        let to = totals(&mut targets.iter().map(|target| {
            let apart = origin.at.distance(target.at);
            if apart < NEAR {
                0.0
            } else {
                target.weight * libm::exp(-apart / FAR)
            }
        }));
        let due = (moment(&mut scatter) * TICKS_PER_SECOND as f64) as u64;
        let pace = some_pace(&mut scatter);
        let sides = [scatter.unit(), scatter.unit()].map(|side| usize::from(side < 0.5));
        if to[to.len() - 1] <= 0.0 {
            continue;
        }
        let target = &targets[scatter.by(&to)];
        let (from, to) = (origin.corners[sides[0]], target.corners[sides[1]]);
        let metres = known
            .entry((from, to))
            .or_insert_with(|| network.paths.empty(from, to));
        // Where the other place cannot be got to on foot, somebody does not walk there.
        let Some(metres) = metres.filter(|metres| *metres > 0.0) else {
            continue;
        };
        strolls.push(Stroll {
            due,
            from,
            to,
            pace,
            empty: metres / pace,
        });
    }
    strolls.sort_by_key(|one| (one.due, one.from, one.to));
    strolls
}

/// Where people set out on foot and where they go, each with how many an hour.
fn doors(network: &Network, hour: Hour) -> [Vec<Door>; 2] {
    let paths = &network.paths;
    let mut both = [Vec::new(), Vec::new()];
    let shares = [hour.leaving(), hour.drawing()];
    for (road, link) in network.links().iter().enumerate() {
        let Some(corners) = paths.doors(road) else {
            continue;
        };
        let back = link.opposite.map(|back| network.link(back));
        let homes = link.homes + back.map_or(0.0, |back| back.homes);
        let jobs = link.jobs + back.map_or(0.0, |back| back.jobs);
        let at = along(&link.path, length(&link.path) / 2.0).0;
        for (doors, (live, work)) in both.iter_mut().zip(shares) {
            let weight = (homes * live + jobs * work) * ON_FOOT;
            if weight > 0.0 {
                doors.push(Door {
                    corners,
                    at,
                    weight,
                });
            }
        }
    }
    // As many come over each of the streets that lead out as over the others.
    let gates: Vec<JunctionId> = (network.plain.gates.iter())
        .filter(|gate| {
            let ways = [gate.into, gate.out].into_iter().flatten();
            ways.into_iter()
                .any(|link| is_walked(network, link) && network.link(link).class != Class::Cycleway)
        })
        .map(|gate| gate.junction)
        .collect();
    for doors in &mut both {
        let all: f64 = doors.iter().map(|door| door.weight).sum();
        doors.extend(gates.iter().map(|gate| Door {
            corners: [paths.corner(*gate); 2],
            at: network.junctions[*gate].at,
            weight: all * FROM_OUTSIDE / gates.len() as f64,
        }));
    }
    both
}
