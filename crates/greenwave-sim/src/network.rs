//! The road network as the game knows it: links from junction to junction, their lanes, and the
//! turns that lead from lane to lane. OpenStreetMap ends in [`crate::import`]; nothing here names
//! a tag. The junctions and the ground stay what they are; how a road's width is shared out among
//! lanes the engineer may change, and [`Network::marked`] is the network then.
//!
//! Traffic keeps to the right. Lanes are counted from the kerb: lane 0 is the rightmost.

use std::collections::{BTreeMap, BTreeSet};

use glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::bus::Line;
use crate::foot::{Helps, Paths, Place};
use crate::geometry::{self, Bend, along, bend, crossing, heading, length, side};
use crate::hash::Hasher;
use crate::scenery::{Building, Scenery};
use crate::section;
use crate::signal::Programme;
use crate::vehicle::Kind;

pub type JunctionId = usize;
pub type LinkId = usize;
pub type TurnId = usize;

/// How wide a lane is.
pub const LANE: f64 = 3.25;
/// How wide a bicycle lane is.
pub const CYCLE_LANE: f64 = 1.75;

/// Who a lane is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Use {
    /// Everybody with an engine, and bicycles where there is nothing of their own.
    Traffic,
    /// Bicycles alone: a lane, or a track beside the carriageway.
    Bicycles,
    /// Buses, and bicycles where they have nothing of their own.
    Buses,
}

/// What a road is for, from the motorway down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Class {
    Motorway,
    Trunk,
    Primary,
    Secondary,
    Tertiary,
    Street,
    Quiet,
    Cycleway,
}

/// The ways a lane may be left by, as arrows on it say. Without arrows, the network decides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arrows {
    pub left: bool,
    pub through: bool,
    pub right: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lane {
    pub of: Use,
    pub arrows: Option<Arrows>,
    /// Metres from side to side.
    pub wide: f64,
    /// Beside the carriageway and not on it, as a cycle track is.
    pub apart: bool,
    /// Only a short lane for those who turn: so many metres before the junction.
    pub short: Option<f64>,
}

impl Lane {
    #[must_use]
    pub fn plain(of: Use) -> Self {
        Self {
            of,
            arrows: None,
            wide: match of {
                Use::Bicycles => CYCLE_LANE,
                _ => LANE,
            },
            apart: false,
            short: None,
        }
    }

    /// A cycle track beside the carriageway.
    #[must_use]
    pub fn track() -> Self {
        Self {
            apart: true,
            ..Self::plain(Use::Bicycles)
        }
    }

    #[must_use]
    pub fn width(&self) -> f64 {
        self.wide
    }
}

/// How wide a road is from kerb to kerb, both directions together, and what of it is taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Room {
    pub wide: f64,
    /// Metres of it where cars are parked.
    pub parked: f64,
    /// The map did not say how wide the road is.
    pub is_guess: bool,
}

/// A stretch at one end of a link where its lanes lie closer together than elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pinch {
    pub metres: f64,
    /// Metres from the path to the right edge there.
    pub kerb: f64,
    /// How wide each lane is there against elsewhere.
    pub scale: f64,
}

/// Metres in which lanes come together before a pinch.
const TAPER: f64 = 12.0;

/// The lanes of the links the engineer has marked anew.
pub type Markings = BTreeMap<LinkId, Vec<Lane>>;

/// One direction of a road between two junctions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub from: JunctionId,
    pub to: JunctionId,
    /// The road's middle, or the carriageway's where it stands alone, in the direction of travel.
    pub path: Vec<DVec2>,
    pub length: f64,
    /// None where nobody may go this way, though the road is there.
    pub lanes: Vec<Lane>,
    /// The road's width, the same on both of its links.
    pub room: Room,
    /// Metres from the path to the right edge of the lanes.
    pub kerb: f64,
    /// Where it is pinched at its beginning and at its end, as a short lane takes room there.
    #[serde(default)]
    pub pinched: [Option<Pinch>; 2],
    /// Lanes that were made so narrow that people slow down.
    pub narrowed: bool,
    /// The speed limit as imported, in metres a second.
    pub limit: f64,
    pub class: Class,
    pub name: String,
    /// The other direction of the same road.
    pub opposite: Option<LinkId>,
    /// A piece of a roundabout.
    pub ring: bool,
    /// Whether bicycles may ride here.
    pub cycling: bool,
    /// Whether people walk along it.
    #[serde(default)]
    pub walking: bool,
    /// A halt is asked for at its end, or giving way.
    pub sign: Option<Sign>,
    /// People who live along it, and work, learn or shop there.
    pub homes: f64,
    pub jobs: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sign {
    GiveWay,
    Stop,
}

impl Link {
    /// The lane bicycles ride in: their own, one they share with buses, or the one at the kerb.
    #[must_use]
    pub fn cycle_lane(&self) -> Option<usize> {
        if !self.cycling {
            return None;
        }
        let own = |of| self.lanes.iter().position(|lane| lane.of == of);
        own(Use::Bicycles)
            .or_else(|| own(Use::Buses))
            .or_else(|| own(Use::Traffic))
    }

    /// The lanes cars may use, a short one for turning among them.
    pub fn car_lanes(&self) -> impl DoubleEndedIterator<Item = usize> + Clone + '_ {
        (0..self.lanes.len()).filter(|lane| self.lanes[*lane].of == Use::Traffic)
    }

    /// The lanes cars may use from the one end to the other.
    pub fn full_lanes(&self) -> impl DoubleEndedIterator<Item = usize> + Clone + '_ {
        self.car_lanes()
            .filter(|lane| self.lanes[*lane].short.is_none())
    }

    #[must_use]
    pub fn for_cars(&self) -> bool {
        self.car_lanes().next().is_some()
    }

    /// Whether anybody may go this way.
    #[must_use]
    pub fn is_open(&self) -> bool {
        !self.lanes.is_empty()
    }

    /// The lanes for buses alone.
    pub fn bus_lanes(&self) -> impl DoubleEndedIterator<Item = usize> + Clone + '_ {
        (0..self.lanes.len()).filter(|lane| self.lanes[*lane].of == Use::Buses)
    }

    /// The lanes somebody with an engine may use from the one end to the other, from the kerb.
    pub fn lanes_for(&self, kind: Kind) -> impl DoubleEndedIterator<Item = usize> + Clone + '_ {
        (0..self.lanes.len()).filter(move |lane| {
            let lane = &self.lanes[*lane];
            let is_own = lane.of == Use::Buses && kind == Kind::Bus;
            lane.short.is_none() && (lane.of == Use::Traffic || is_own)
        })
    }

    /// Whether this kind of vehicle may go this way.
    #[must_use]
    pub fn takes(&self, kind: Kind) -> bool {
        if kind.is_bicycle() {
            self.cycle_lane().is_some()
        } else {
            self.lanes_for(kind).next().is_some()
        }
    }

    /// Metres from the link's beginning to where the lane begins.
    #[must_use]
    pub fn begins(&self, lane: usize) -> f64 {
        self.lanes[lane]
            .short
            .map_or(0.0, |short| (self.length - short).max(0.0))
    }

    /// The width of all lanes that go from end to end.
    #[must_use]
    pub fn width(&self) -> f64 {
        let full = self.lanes.iter().filter(|lane| lane.short.is_none());
        full.map(Lane::width).sum()
    }

    /// How far the middle of `lane` lies to the right of the path `metres` from the beginning,
    /// and how wide the lane is there.
    #[must_use]
    pub fn across(&self, lane: usize, metres: f64) -> (f64, f64) {
        let to_kerb: f64 = self.lanes[..lane].iter().map(Lane::width).sum();
        let wide = self.lanes[lane].width();
        let middle = to_kerb + wide / 2.0;
        let mut found = (self.kerb - middle, wide);
        for (pinch, away) in self.pinched.iter().zip([metres, self.length - metres]) {
            if let Some(pinch) = pinch {
                let share = ((pinch.metres + TAPER - away) / TAPER).clamp(0.0, 1.0);
                let there = (pinch.kerb - middle * pinch.scale, wide * pinch.scale);
                found.0 += (there.0 - found.0) * share;
                found.1 += (there.1 - found.1) * share;
            }
        }
        found
    }

    /// Where something on `lane` is after `metres`, and where it heads.
    #[must_use]
    pub fn place(&self, lane: usize, metres: f64) -> (DVec2, DVec2) {
        let (at, to) = along(
            &self.path,
            metres * length(&self.path) / self.length.max(0.1),
        );
        (at + side(to) * self.across(lane, metres).0, to)
    }
}

/// How a turn leaves the road it comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Way {
    Right,
    Through,
    Left,
    Back,
}

/// Another turn whose path meets this one's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Conflict {
    pub with: TurnId,
    /// Where on this turn, and where on the other.
    pub at: f64,
    pub there: f64,
    /// Both end in the same lane.
    pub merges: bool,
}

/// The way over a junction from one lane to another.
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub junction: JunctionId,
    pub from: LinkId,
    pub from_lane: usize,
    pub to: LinkId,
    pub to_lane: usize,
    pub way: Way,
    /// For bicycles alone.
    pub cycles: bool,
    /// For buses alone, out of a lane of their own.
    pub buses: bool,
    pub path: Vec<DVec2>,
    pub length: f64,
    /// The radius of its bend; without end where it goes straight on.
    pub radius: f64,
    /// Which of its junction's movements it belongs to.
    pub movement: usize,
    pub conflicts: Vec<Conflict>,
}

impl Turn {
    /// Whether everybody with an engine may take it.
    #[must_use]
    pub fn for_cars(&self) -> bool {
        !self.cycles && !self.buses
    }

    #[must_use]
    pub fn takes(&self, kind: Kind) -> bool {
        match kind {
            Kind::Bicycle => self.cycles,
            Kind::Bus => !self.cycles,
            Kind::Car | Kind::Lorry => self.for_cars(),
        }
    }
}

/// What a signal head at a junction speaks to: all who come from one road and turn alike.
#[derive(Clone, Debug, PartialEq)]
pub struct Movement {
    pub from: LinkId,
    /// Turning left, apart from the rest where it has a lane of its own.
    pub left: bool,
    pub turns: Vec<TurnId>,
}

/// Who goes first at a junction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Control {
    /// Whoever comes from the right.
    RightFirst,
    /// The roads named here; the others give way, or halt first where `halt` is set.
    Priority {
        major: BTreeSet<LinkId>,
        halt: bool,
    },
    Signals(Programme),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Junction {
    pub at: DVec2,
    pub arriving: Vec<LinkId>,
    pub leaving: Vec<LinkId>,
    pub movements: Vec<Movement>,
    pub turns: Vec<TurnId>,
}

impl Junction {
    /// Whether ways meet here, or one road only changes its lanes, its limit or its name.
    #[must_use]
    pub fn is_crossing(&self, network: &Network) -> bool {
        self.turns
            .iter()
            .any(|turn| network.turns[*turn].conflicts.iter().any(|c| !c.merges))
            || self.arriving.len() > 2
    }
}

/// Where a road leads out of the district.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gate {
    pub junction: JunctionId,
    pub into: Option<LinkId>,
    pub out: Option<LinkId>,
}

/// What the import hands over, and what a save of a district of one's own holds: the links and
/// junctions without the turns, which follow from them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plain {
    pub name: String,
    pub junctions: Vec<DVec2>,
    pub links: Vec<Link>,
    /// Which link may be left for which others.
    pub onward: Vec<Vec<LinkId>>,
    /// The junctions that have signals.
    pub signals: BTreeSet<JunctionId>,
    pub gates: Vec<Gate>,
    #[serde(default)]
    pub lines: Vec<Line>,
    /// Where people cross a road by the map.
    #[serde(default)]
    pub crossings: Vec<Place>,
    pub buildings: Vec<Building>,
    #[serde(default)]
    pub scenery: Scenery,
}

impl Plain {
    /// Lays the lanes about the roads' middles, as they are found: two directions on either side of
    /// it, one alone with its own middle on it.
    pub fn settle(&mut self) {
        for id in 0..self.links.len() {
            let link = &self.links[id];
            let is_both = link.opposite.is_some_and(|back| self.links[back].is_open());
            let share = if is_both { 1.0 } else { 0.5 };
            self.links[id].kerb = share * self.links[id].width();
        }
    }
}

/// The network with its turns.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Network {
    pub plain: Plain,
    pub junctions: Vec<Junction>,
    pub turns: Vec<Turn>,
    /// For every link and lane, the turns that begin there.
    pub onward: Vec<Vec<Vec<TurnId>>>,
    /// The number of the first lane of each link, counted through the network.
    pub first_lane: Vec<usize>,
    pub lanes: usize,
    /// The bends of each link.
    pub bends: Vec<Vec<Bend>>,
    /// Where people walk.
    pub paths: Paths,
}

impl Network {
    #[must_use]
    pub fn new(plain: Plain) -> Self {
        let mut network = Self {
            junctions: plain
                .junctions
                .iter()
                .map(|at| Junction {
                    at: *at,
                    ..Junction::default()
                })
                .collect(),
            ..Self::default()
        };
        for (id, link) in plain.links.iter().enumerate() {
            if link.is_open() {
                network.junctions[link.to].arriving.push(id);
                network.junctions[link.from].leaving.push(id);
            }
            network.first_lane.push(network.lanes);
            network.lanes += link.lanes.len();
            network.onward.push(vec![Vec::new(); link.lanes.len()]);
            network.bends.push(geometry::bends(&link.path));
        }
        network.plain = plain;
        for from in 0..network.plain.links.len() {
            network.turn_off(from);
        }
        for junction in 0..network.junctions.len() {
            network.find_conflicts(junction);
        }
        network.paths = Paths::new(&network);
        network
    }

    /// The network with these lanes on some of its links. Links, junctions and what is built stay;
    /// turns, movements and conflicts follow from the lanes and get new numbers.
    #[must_use]
    pub fn marked(&self, markings: &Markings, helps: &Helps) -> Self {
        let mut plain = self.plain.clone();
        for (id, lanes) in markings {
            plain.links[*id].lanes.clone_from(lanes);
        }
        for id in markings.keys().copied() {
            let (old, new) = (&self.plain.links, &plain.links);
            let back = old[id].opposite;
            let wide = |links: &[Link], id: Option<LinkId>| -> f64 {
                let lanes = id.iter().flat_map(|id| &links[*id].lanes);
                lanes.map(Lane::width).sum()
            };
            // The edges of the road stay where they are unless it takes more than there was.
            let left = match back.filter(|back| old[*back].is_open()) {
                Some(back) => old[back].kerb,
                None => wide(old, Some(id)) - old[id].kerb,
            };
            let right = match (old[id].is_open(), back) {
                (false, Some(back)) => wide(old, Some(back)) - old[back].kerb,
                _ => old[id].kerb,
            };
            let more = wide(new, Some(id)) + wide(new, back) - left - right;
            plain.links[id].kerb = right + more.max(0.0) / 2.0;
            let old = &self.plain.links[id];
            let narrowest = |link: &Link| {
                let lanes = link.full_lanes().map(|lane| link.lanes[lane].wide);
                lanes.fold(f64::MAX, f64::min)
            };
            let found = section::found_width(old, back.map(|back| &self.plain.links[back]));
            let each = narrowest(&plain.links[id]);
            plain.links[id].narrowed = each < section::EASY - 1e-6 && each < found - 0.01;
        }
        for id in markings.keys().copied() {
            let Some(short) = plain.links[id].lanes.last().and_then(|lane| lane.short) else {
                continue;
            };
            let back = plain.links[id].opposite;
            let link = &plain.links[id];
            // All lanes side by side where the short one is, between the edges there can be.
            let full = back.map_or(0.0, |back| plain.links[back].width());
            let wanted = link.width() + full + link.lanes.last().map_or(0.0, Lane::width);
            let now =
                link.kerb + back.map_or(link.width() - link.kerb, |back| plain.links[back].kerb);
            let there = wanted.min(link.room.wide.max(now));
            let more = (there - now).max(0.0) / 2.0;
            let pinch = |kerb: f64| Pinch {
                metres: short,
                kerb: kerb + more,
                scale: (there / wanted).min(1.0),
            };
            plain.links[id].pinched[1] = Some(pinch(link.kerb));
            if let Some(back) = back {
                plain.links[back].pinched[0] = Some(pinch(plain.links[back].kerb));
            }
        }
        let mut network = Self::new(plain);
        network.paths.help(helps);
        network
    }

    #[must_use]
    pub fn links(&self) -> &[Link] {
        &self.plain.links
    }

    #[must_use]
    pub fn link(&self, id: LinkId) -> &Link {
        &self.plain.links[id]
    }

    /// The direction of a road this kind of vehicle uses to get to a house there: the link's own,
    /// or the other one where this is closed to it.
    #[must_use]
    pub fn open_for(&self, link: LinkId, kind: Kind) -> Option<LinkId> {
        let back = self.link(link).opposite;
        let mut both = [Some(link), back].into_iter().flatten();
        both.find(|link| self.link(*link).takes(kind))
    }

    #[must_use]
    pub fn lane(&self, link: LinkId, lane: usize) -> usize {
        self.first_lane[link] + lane
    }

    /// The names of the bus lines that go along a link.
    #[must_use]
    pub fn lines_on(&self, link: LinkId) -> Vec<&str> {
        let lines = self.plain.lines.iter();
        let on_it = lines.filter(|line| line.way.contains(&link));
        let mut names: Vec<&str> = on_it.map(|line| line.name.as_str()).collect();
        names.dedup();
        names
    }

    /// What tells one network from another. Its bus lines and the turns that only buses take are
    /// left out, for the signals a place is found with follow from it.
    #[must_use]
    pub fn hash(&self) -> u64 {
        let mut hasher = Hasher::default();
        let open = |(_, link): &(usize, &Link)| link.is_open();
        for (id, link) in self.links().iter().enumerate().filter(open) {
            hasher.word(link.from as u64);
            hasher.word(link.to as u64);
            hasher.word(link.lanes.len() as u64);
            hasher.real(link.length);
            hasher.real(link.limit);
            hasher.word(self.bends[id].len() as u64);
            for bend in &self.bends[id] {
                hasher.real(bend.radius);
            }
            hasher.real(link.homes);
            hasher.real(link.jobs);
        }
        for turn in self.turns.iter().filter(|turn| !turn.buses) {
            hasher.word(turn.from_lane as u64);
            hasher.word(turn.to_lane as u64);
            hasher.real(turn.length);
            hasher.real(turn.radius.min(1e9));
            let others = turn.conflicts.iter();
            let others = others.filter(|other| !self.turns[other.with].buses);
            hasher.word(others.count() as u64);
        }
        hasher.finish()
    }

    /// The same with its bus lines and where people walk, which a save depends on as well.
    #[must_use]
    pub fn hash_with_lines(&self) -> u64 {
        let mut hasher = Hasher::default();
        hasher.word(self.hash());
        for line in &self.plain.lines {
            hasher.word(line.way.len() as u64);
            for link in &line.way {
                hasher.word(*link as u64);
            }
            for stop in &line.stops {
                hasher.word(stop.leg as u64);
                hasher.real(stop.at);
            }
        }
        for link in self.links() {
            hasher.word(u64::from(link.walking));
        }
        for place in &self.plain.crossings {
            hasher.word(place.link as u64);
            hasher.real(place.at);
            hasher.word((place.guard as u64) << 1 | u64::from(place.island));
        }
        hasher.finish()
    }

    fn turn_off(&mut self, from: LinkId) {
        let links = &self.plain.links;
        let link = &links[from];
        let end = heading(&link.path, true);
        let mut exits: Vec<(f64, LinkId)> = self.plain.onward[from]
            .iter()
            .map(|to| (bend(end, heading(&links[*to].path, false)), *to))
            .collect();
        // From the rightmost to the leftmost.
        exits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut found = Vec::new();

        let cars: Vec<_> = exits
            .iter()
            .filter(|(_, to)| links[*to].for_cars())
            .copied()
            .collect();
        if link.for_cars() && !cars.is_empty() {
            for (lane, to, to_lane, way) in lanes_onward(link, &cars, links) {
                found.push((lane, to, to_lane, way, Use::Traffic));
            }
        }
        if let Some(lane) = link.cycle_lane() {
            for &(angle, to) in &exits {
                if let Some(to_lane) = links[to].cycle_lane() {
                    found.push((lane, to, to_lane, way_of(angle, &exits), Use::Bicycles));
                }
            }
        }

        found.extend(buses_onward(link, &exits, links));

        // A signal can speak to those turning left apart from the rest only if they have a lane.
        let own_left = link.car_lanes().any(|lane| {
            let mut ways = found
                .iter()
                .filter(|(at, .., of)| *at == lane && *of == Use::Traffic)
                .map(|(_, _, _, way, _)| *way)
                .peekable();
            ways.peek().is_some() && ways.all(|way| way >= Way::Left)
        });
        let junction = link.to;
        for (from_lane, to, to_lane, way, of) in found {
            let (start, out) =
                self.plain.links[from].place(from_lane, link_end(&self.plain.links[from]));
            let (end, into) = self.plain.links[to].place(to_lane, 0.0);
            let path = geometry::curve(start, out, end, into);
            let length = length(&path).max(1.0);
            let angle = bend(out, into).abs();
            // The bend may begin before the junction and end behind it.
            let near = |link: &Link, end: bool| {
                let path = &link.path;
                let last = if end { path.len() - 1 } else { 1 };
                path[last].distance(path[last - 1]) / 2.0
            };
            let links = &self.plain.links;
            let room = length / 2.0 + near(&links[from], true).min(near(&links[to], false));
            let radius = if angle < 0.02 {
                f64::MAX
            } else {
                geometry::fillet(angle, room).max(length / angle)
            };
            let left = own_left && way >= Way::Left && of == Use::Traffic;
            let id = self.turns.len();
            let movements = &mut self.junctions[junction].movements;
            let movement = movements
                .iter()
                .position(|movement| movement.from == from && movement.left == left)
                .unwrap_or_else(|| {
                    movements.push(Movement {
                        from,
                        left,
                        turns: Vec::new(),
                    });
                    movements.len() - 1
                });
            movements[movement].turns.push(id);
            self.junctions[junction].turns.push(id);
            self.onward[from][from_lane].push(id);
            self.turns.push(Turn {
                junction,
                from,
                from_lane,
                to,
                to_lane,
                way,
                cycles: of == Use::Bicycles,
                buses: of == Use::Buses,
                path,
                length,
                radius,
                movement,
                conflicts: Vec::new(),
            });
        }
    }

    fn find_conflicts(&mut self, junction: JunctionId) {
        let turns = self.junctions[junction].turns.clone();
        for (index, &a) in turns.iter().enumerate() {
            for &b in &turns[index + 1..] {
                let (one, other) = (&self.turns[a], &self.turns[b]);
                if (one.from, one.from_lane) == (other.from, other.from_lane) {
                    continue;
                }
                let merges = (one.to, one.to_lane) == (other.to, other.to_lane);
                let met = if merges {
                    // Where they come within a car's width of each other.
                    Some(geometry::joining(&one.path, &other.path, 2.0))
                } else {
                    crossing(&one.path, &other.path)
                };
                let Some((at, there)) = met else { continue };
                self.turns[a].conflicts.push(Conflict {
                    with: b,
                    at,
                    there,
                    merges,
                });
                self.turns[b].conflicts.push(Conflict {
                    with: a,
                    at: there,
                    there: at,
                    merges,
                });
            }
        }
    }
}

fn link_end(link: &Link) -> f64 {
    link.length
}

/// Where buses go on from a lane of their own: straight on, and to a side where no lane for cars
/// lies between; else they have to change lanes before. As [`lanes_onward`].
fn buses_onward(
    link: &Link,
    exits: &[(f64, LinkId)],
    links: &[Link],
) -> Vec<(usize, LinkId, usize, Way, Use)> {
    let mut found = Vec::new();
    for lane in link.bus_lanes() {
        let cars = |lanes: &[Lane]| lanes.iter().any(|lane| lane.of == Use::Traffic);
        for (angle, to) in exits {
            let way = way_of(*angle, exits);
            let is_open = match way {
                Way::Through => true,
                Way::Right => !cars(&link.lanes[..lane]),
                Way::Left | Way::Back => !cars(&link.lanes[lane + 1..]),
            };
            let road = &links[*to];
            let there = road.bus_lanes().next().or_else(|| road.full_lanes().next());
            if let Some(there) = there.filter(|_| is_open) {
                found.push((lane, *to, there, way, Use::Buses));
            }
        }
    }
    found
}

fn way_of(angle: f64, exits: &[(f64, LinkId)]) -> Way {
    // Where a road forks, what bends least goes straight on.
    let straightest = exits
        .iter()
        .map(|(angle, _)| angle.abs())
        .fold(f64::MAX, f64::min);
    if angle.abs() > 2.75 {
        Way::Back
    } else if angle.abs() < 0.45 || (angle.abs() <= straightest && angle.abs() < 0.8) {
        Way::Through
    } else if angle > 0.0 {
        Way::Left
    } else {
        Way::Right
    }
}

/// Which lane leads to which lane of which of the `exits`, which lie from right to left.
fn lanes_onward(
    link: &Link,
    exits: &[(f64, LinkId)],
    links: &[Link],
) -> Vec<(usize, LinkId, usize, Way)> {
    let lanes: Vec<usize> = link.car_lanes().collect();
    let ways: Vec<Way> = exits
        .iter()
        .map(|(angle, _)| way_of(*angle, exits))
        .collect();
    let has = |way| ways.contains(&way);
    let count = lanes.len();
    let mut found = Vec::new();
    // What each lane may be used for.
    let allowed: Vec<Arrows> = lanes
        .iter()
        .enumerate()
        .map(|(index, lane)| {
            let guess = Arrows {
                right: index == 0,
                // With three lanes or more the leftmost is for the left turn, where there is one.
                through: !(has(Way::Left) && count >= 3 && index == count - 1),
                left: index == count - 1,
            };
            let arrows = link.lanes[*lane].arrows.unwrap_or(guess);
            // Arrows that lead nowhere say nothing.
            let leads = (arrows.right && has(Way::Right))
                || (arrows.through && has(Way::Through))
                || (arrows.left && has(Way::Left));
            if leads { arrows } else { guess }
        })
        .collect();
    for ((_, to), way) in exits.iter().zip(&ways) {
        let targets: Vec<usize> = links[*to].full_lanes().collect();
        let serves = |arrows: &Arrows| match way {
            Way::Right => arrows.right,
            Way::Through => arrows.through,
            Way::Left | Way::Back => arrows.left,
        };
        let mut from: Vec<usize> = (0..count)
            .filter(|index| serves(&allowed[*index]))
            .collect();
        if from.is_empty() {
            // No arrow points there, and yet the road may be taken: from the nearest lane.
            from.push(match way {
                Way::Right => 0,
                Way::Through => count / 2,
                Way::Left | Way::Back => count - 1,
            });
        }
        // Several roads may lead the same way, as at a fork: the lanes are shared out among them.
        let same: Vec<usize> = (0..exits.len()).filter(|e| ways[*e] == *way).collect();
        if same.len() > 1 && *way != Way::Back {
            let place = same.iter().position(|e| exits[*e].1 == *to).unwrap_or(0);
            let wanted: usize = same
                .iter()
                .map(|e| links[exits[*e].1].full_lanes().count())
                .sum();
            let before: usize = same[..place]
                .iter()
                .map(|e| links[exits[*e].1].full_lanes().count())
                .sum();
            let share = |lanes_before: usize| (lanes_before * from.len() + wanted / 2) / wanted;
            let first = share(before).min(from.len() - 1);
            let last = share(before + targets.len()).clamp(first + 1, from.len());
            from = from[first..last].to_vec();
        }
        let (many, few) = (from.len(), targets.len());
        if many <= few {
            // Each lane goes on; the lanes there are more of lead off the outermost.
            for (index, target) in targets.iter().enumerate() {
                let origin = match way {
                    Way::Right => index.min(many - 1),
                    Way::Left | Way::Back => index.saturating_sub(few - many),
                    Way::Through => {
                        // A lane added at the left when a left turn follows, else at the right.
                        index * many / few
                    }
                };
                found.push((lanes[from[origin]], *to, *target, *way));
            }
        } else {
            for (index, origin) in from.iter().enumerate() {
                let target = match way {
                    Way::Right => index.min(few - 1),
                    Way::Left | Way::Back => index.saturating_sub(many - few),
                    Way::Through => index.min(few - 1),
                };
                found.push((lanes[*origin], *to, targets[target], *way));
            }
        }
    }
    found.sort_by_key(|(lane, to, to_lane, _)| (*lane, *to, *to_lane));
    found
}

impl Network {
    /// The ways cars may leave a link by.
    #[must_use]
    pub fn ways(&self, link: LinkId) -> Arrows {
        let lanes = 0..self.onward[link].len();
        lanes.fold(Arrows::default(), |all, lane| {
            let one = self.arrows(link, lane);
            Arrows {
                left: all.left || one.left,
                through: all.through || one.through,
                right: all.right || one.right,
            }
        })
    }

    /// The ways cars in this lane go on by, whether arrows say so or not.
    #[must_use]
    pub fn arrows(&self, link: LinkId, lane: usize) -> Arrows {
        let mut arrows = Arrows::default();
        for turn in &self.onward[link][lane] {
            let turn = &self.turns[*turn];
            match turn.way {
                _ if !turn.for_cars() => {}
                Way::Right => arrows.right = true,
                Way::Through => arrows.through = true,
                Way::Left | Way::Back => arrows.left = true,
            }
        }
        arrows
    }

    /// The links of the street `link` belongs to that go on in its direction, from the first to
    /// the last.
    #[must_use]
    pub fn course(&self, link: LinkId) -> Vec<LinkId> {
        let name = &self.link(link).name;
        let mut course = vec![link];
        if name.is_empty() {
            return course;
        }
        let next = |at: LinkId, ahead: bool| {
            let out = heading(&self.link(at).path, ahead);
            let joins = |other: &LinkId| {
                let road = self.link(*other);
                road.name == *name && Some(*other) != self.link(at).opposite
            };
            let all = 0..self.links().len();
            all.filter(|other| {
                let road = self.link(*other);
                if ahead {
                    road.from == self.link(at).to
                } else {
                    road.to == self.link(at).from
                }
            })
            .filter(joins)
            .map(|other| {
                let turn = bend(out, heading(&self.link(other).path, !ahead)).abs();
                (turn, other)
            })
            .filter(|(turn, _)| *turn < 0.9)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, other)| other)
        };
        while let Some(after) = next(course[course.len() - 1], true) {
            if course.contains(&after) {
                break;
            }
            course.push(after);
        }
        while let Some(before) = next(course[0], false) {
            if course.contains(&before) {
                break;
            }
            course.insert(0, before);
        }
        course
    }

    /// What people call a junction: the names of the roads that meet there, the largest first.
    #[must_use]
    pub fn name(&self, junction: JunctionId) -> String {
        let place = &self.junctions[junction];
        let mut roads: Vec<&Link> = place
            .arriving
            .iter()
            .chain(&place.leaving)
            .map(|link| self.link(*link))
            .filter(|link| !link.name.is_empty())
            .collect();
        roads.sort_by_key(|link| link.class);
        let mut names: Vec<&str> = Vec::new();
        for road in roads {
            if !names.contains(&road.name.as_str()) {
                names.push(&road.name);
            }
        }
        names.truncate(2);
        if names.is_empty() {
            "A junction".into()
        } else {
            names.join(" / ")
        }
    }

    /// The links of the street `link` belongs to: all of the same name that hang together, in both
    /// directions.
    #[must_use]
    pub fn street(&self, link: LinkId) -> Vec<LinkId> {
        let name = &self.link(link).name;
        let mut street: Vec<LinkId> = Vec::new();
        let mut open = vec![link];
        while let Some(link) = open.pop() {
            if street.contains(&link) {
                continue;
            }
            street.push(link);
            let road = self.link(link);
            if name.is_empty() {
                open.extend(road.opposite.filter(|back| self.link(*back).is_open()));
                continue;
            }
            for junction in [road.from, road.to] {
                let place = &self.junctions[junction];
                let near = place.arriving.iter().chain(&place.leaving);
                open.extend(
                    near.copied()
                        .filter(|other| self.link(*other).name == *name),
                );
            }
        }
        street.sort_unstable();
        street
    }
}
