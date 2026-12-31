//! A place drawn by hand: junctions, the roads between them, who drives where, and how it is run
//! before the engineer comes. Lessons are written this way; the simulation sees the same
//! [`Plain`] as from an OpenStreetMap file.

use std::collections::{BTreeMap, BTreeSet};

use glam::DVec2;
use serde::Deserialize;

use crate::bus::{Line, Service, Stop};
use crate::count::Counts;
use crate::foot::CornerId;
use crate::geometry::{cut, length};
use crate::network::{
    Class, Control, Gate, JunctionId, Lane, Link, LinkId, Network, Plain, Room, Use,
};
use crate::plan::District;
use crate::route::Chart;
use crate::signal::{Layout, Programme, Runs};

/// Metres from a junction's middle to where its roads end, beside half the width of the widest.
const MOUTH: f64 = 5.0;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sketch {
    pub name: String,
    /// In metres, to the east and to the north.
    pub junctions: Vec<[f64; 2]>,
    pub roads: Vec<Road>,
    #[serde(default)]
    pub signals: Vec<Signals>,
    #[serde(default)]
    pub signs: Vec<Signs>,
    pub streams: Vec<Stream>,
    #[serde(default)]
    pub buses: Vec<Buses>,
    #[serde(default)]
    pub walkers: Vec<Walkers>,
}

/// Those who walk from one junction to another, an hour, and as many back.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Walkers {
    pub from: JunctionId,
    pub to: JunctionId,
    /// They only cross the road that joins the two, in its middle.
    #[serde(default)]
    pub over: bool,
    pub people: f64,
}

/// A bus line in one direction.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Buses {
    pub line: String,
    /// The junctions it passes, from one end of the place to another.
    pub along: Vec<JunctionId>,
    pub stops: Vec<Halt>,
    /// Minutes between two buses.
    pub every: f64,
    /// How many ride in it as it comes, and how many get on at each stop.
    pub riders: [f64; 2],
}

/// Where a bus stops: on the way to a junction it passes, so many metres before the road's end.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Halt {
    pub name: String,
    pub to: JunctionId,
    pub before: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Road {
    pub name: String,
    pub class: Class,
    /// In kilometres an hour.
    pub limit: f64,
    /// Lanes for cars in the direction it is drawn in, and in the other.
    pub lanes: [usize; 2],
    /// Whether bicycles may ride here.
    #[serde(default = "yes")]
    pub cycling: bool,
    /// Whether people walk along it.
    #[serde(default)]
    pub walking: bool,
    /// Metres from kerb to kerb; as much as its lanes take if it is not said.
    #[serde(default)]
    pub wide: Option<f64>,
    pub along: Vec<Point>,
}

fn yes() -> bool {
    true
}

/// A junction by its number, or a place the road passes in between.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(untagged)]
pub enum Point {
    Junction(JunctionId),
    At([f64; 2]),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signals {
    pub at: JunctionId,
    pub layout: Layout,
    /// Seconds of green, the busiest road's first.
    pub greens: Vec<u32>,
    #[serde(default)]
    pub offset: u32,
    #[serde(default)]
    pub runs: Runs,
}

/// Which roads go first at a junction without signals; none means right before left.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signs {
    pub at: JunctionId,
    pub first: Vec<String>,
}

/// Those who go from one end of the place to another, an hour.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stream {
    pub from: JunctionId,
    pub to: JunctionId,
    #[serde(default)]
    pub cars: f64,
    #[serde(default)]
    pub lorries: f64,
    #[serde(default)]
    pub bicycles: f64,
}

impl Sketch {
    /// Reads a sketch and opens the district it describes.
    ///
    /// # Errors
    ///
    /// What is wrong with it.
    pub fn open(&self) -> Result<District, String> {
        let network = Network::new(self.plain()?);
        let chart = Chart::new(&network);
        let mut pairs = BTreeMap::new();
        for stream in &self.streams {
            let (from, to) = self.ends(&network, stream)?;
            *pairs.entry((from, to)).or_default() += stream.cars + stream.lorries;
        }
        for walkers in &self.walkers {
            let [from, to] = Self::corners(&network, walkers)?;
            if network.paths.empty(from, to).is_none() {
                return Err(format!(
                    "nobody can walk from {} to {}",
                    walkers.from, walkers.to
                ));
            }
        }
        let counts = Counts::expected(&network, &chart, &pairs);
        let mut controls: Vec<Control> = vec![Control::RightFirst; network.junctions.len()];
        for signs in &self.signs {
            let arriving = &network.junctions[signs.at].arriving;
            let major: BTreeSet<LinkId> = arriving
                .iter()
                .copied()
                .filter(|link| signs.first.contains(&network.link(*link).name))
                .collect();
            if major.is_empty() && !signs.first.is_empty() {
                return Err(format!("no road of that name at {}", signs.at));
            }
            if !major.is_empty() {
                let halt = false;
                controls[signs.at] = Control::Priority { major, halt };
            }
        }
        for signals in &self.signals {
            let layout = signals.layout;
            let mut programme = Programme::plain(&network, &counts, signals.at, layout, 80);
            if programme.phases.len() != signals.greens.len() {
                return Err(format!(
                    "signals {} have {} phases",
                    signals.at,
                    programme.phases.len()
                ));
            }
            for (phase, seconds) in programme.phases.iter_mut().zip(&signals.greens) {
                phase.seconds = *seconds;
            }
            programme.offset = signals.offset;
            programme.runs = signals.runs;
            programme.check(&network, signals.at)?;
            controls[signals.at] = Control::Signals(programme);
        }
        Ok(District::found(network, chart, counts, 1.0, controls))
    }

    /// The links a stream comes in by and goes out by.
    /// The corners between which these walk.
    pub(crate) fn corners(network: &Network, walkers: &Walkers) -> Result<[CornerId; 2], String> {
        let Walkers { from, to, .. } = *walkers;
        let paths = &network.paths;
        if !walkers.over {
            return Ok([from, to].map(|junction| paths.corner(junction)));
        }
        paths
            .between(network, [from, to])
            .map(|crossing| paths.crossings[crossing].ends)
            .ok_or_else(|| format!("nobody can cross between {from} and {to}"))
    }

    pub(crate) fn ends(
        &self,
        network: &Network,
        stream: &Stream,
    ) -> Result<(LinkId, LinkId), String> {
        let gate = |junction| {
            let gates = &network.plain.gates;
            gates.iter().find(|gate: &&Gate| gate.junction == junction)
        };
        let from = gate(stream.from).and_then(|gate| gate.into);
        let to = gate(stream.to).and_then(|gate| gate.out);
        from.zip(to)
            .ok_or_else(|| format!("nobody can go from {} to {}", stream.from, stream.to))
    }

    fn plain(&self) -> Result<Plain, String> {
        let mut plain = Plain {
            name: self.name.clone(),
            junctions: self.junctions.iter().map(|at| DVec2::from(*at)).collect(),
            signals: self.signals.iter().map(|signals| signals.at).collect(),
            ..Plain::default()
        };
        // How wide the roads at each junction are, and how many lead there.
        let mut wide = vec![0.0_f64; plain.junctions.len()];
        let mut arms = vec![0; plain.junctions.len()];
        for road in &self.roads {
            for (index, point) in road.along.iter().enumerate() {
                if let Point::Junction(at) = point {
                    let width = Lane::plain(Use::Traffic).width() * f64::from(road.wide());
                    let wide = wide.get_mut(*at).ok_or("there is no such junction")?;
                    *wide = wide.max(width);
                    arms[*at] += if index == 0 || index + 1 == road.along.len() {
                        1
                    } else {
                        2
                    };
                }
            }
        }
        let mouth = |at: JunctionId| match arms[at] {
            // The road's end, or where only its lanes change.
            1 => 0.0,
            2 => 1.0,
            _ => wide[at] / 2.0 + MOUTH,
        };
        for road in &self.roads {
            let mut path: Vec<DVec2> = Vec::new();
            let mut from = None;
            for point in &road.along {
                match point {
                    Point::At(at) => path.push(DVec2::from(*at)),
                    Point::Junction(to) => {
                        path.push(plain.junctions[*to]);
                        if let Some(from) = from.replace(*to) {
                            let long = length(&path);
                            if long < mouth(from) + mouth(*to) + 5.0 {
                                return Err(format!("{} is too short at {to}", road.name));
                            }
                            let path = cut(&path, mouth(from), long - mouth(*to));
                            road.build(&mut plain.links, from, *to, path);
                        }
                        path = vec![plain.junctions[*to]];
                    }
                }
            }
        }
        for (id, link) in plain.links.iter().enumerate() {
            let onward = (0..plain.links.len())
                .filter(|next| plain.links[*next].from == link.to && link.opposite != Some(*next));
            plain.onward.push(onward.collect());
            debug_assert_eq!(plain.onward.len(), id + 1);
        }
        for junction in (0..plain.junctions.len()).filter(|junction| arms[*junction] == 1) {
            let find = |end: &dyn Fn(&Link) -> JunctionId| {
                plain.links.iter().position(|link| end(link) == junction)
            };
            plain.gates.push(Gate {
                junction,
                into: find(&|link| link.from),
                out: find(&|link| link.to),
            });
        }
        for buses in &self.buses {
            let line = buses.lay(&plain)?;
            plain.lines.push(line);
        }
        plain.settle();
        crate::scenery::invent(&mut plain);
        Ok(plain)
    }
}

impl Buses {
    fn lay(&self, plain: &Plain) -> Result<Line, String> {
        let name = &self.line;
        let way: Vec<LinkId> = self
            .along
            .windows(2)
            .map(|ends| {
                let is_it = |link: &Link| link.from == ends[0] && link.to == ends[1];
                let found = plain.links.iter().position(is_it);
                found.ok_or_else(|| format!("line {name} has no road to {}", ends[1]))
            })
            .collect::<Result<_, _>>()?;
        let stops = self.stops.iter().map(|halt| {
            let leg = way.iter().position(|link| plain.links[*link].to == halt.to);
            let leg = leg.ok_or_else(|| format!("line {name} does not go to {}", halt.to))?;
            let at = plain.links[way[leg]].length - halt.before;
            let name = halt.name.clone();
            Ok(Stop { name, leg, at })
        });
        Ok(Line {
            name: name.clone(),
            service: Service::City,
            stops: stops.collect::<Result<_, String>>()?,
            way,
            every: Some(60.0 * self.every),
            hours: None,
            share: 1,
            riders: Some(self.riders),
        })
    }
}

impl Road {
    /// Lanes both ways.
    fn wide(&self) -> u32 {
        (self.lanes[0] + self.lanes[1]) as u32
    }

    fn build(&self, links: &mut Vec<Link>, from: JunctionId, to: JunctionId, path: Vec<DVec2>) {
        let first = links.len();
        let mut back = path.clone();
        back.reverse();
        let is_both = self.lanes.iter().all(|lanes| *lanes > 0);
        for (lanes, path, from, to) in [
            (self.lanes[0], path, from, to),
            (self.lanes[1], back, to, from),
        ] {
            if lanes == 0 {
                continue;
            }
            let opposite = is_both.then_some(if links.len() == first {
                first + 1
            } else {
                first
            });
            links.push(Link {
                from,
                to,
                length: length(&path),
                path,
                lanes: vec![Lane::plain(Use::Traffic); lanes],
                room: Room {
                    wide: self
                        .wide
                        .unwrap_or(Lane::plain(Use::Traffic).wide * f64::from(self.wide())),
                    parked: 0.0,
                    is_guess: false,
                },
                kerb: 0.0,
                pinched: [None; 2],
                narrowed: false,
                limit: self.limit / 3.6,
                class: self.class,
                name: self.name.clone(),
                opposite,
                ring: false,
                cycling: self.cycling,
                walking: self.walking,
                sign: None,
                homes: 0.0,
                jobs: 0.0,
            });
        }
    }
}
