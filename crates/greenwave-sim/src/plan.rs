//! What the engineer changes: a plan is the difference between a district as imported and as it is
//! to be run, so taking something back costs nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::count::Counts;
use crate::foot::{Crossing, CrossingId, Guard, Help, Helps, TAME};
use crate::geometry::{bend, heading};
use crate::hash::Scatter;
use crate::network::{
    Class, Control, JunctionId, Lane, Link, LinkId, Markings, Network, Plain, Sign, Turn, Use, Way,
};
use crate::route::Chart;
use crate::section::{self, Tool};
use crate::signal::{Layout, Programme, Runs};
use crate::vehicle::Kind;

/// What things cost, in euros. Interim: Q8 in the decision atlas.
pub const RETIME: u32 = 1_500;
pub const REPHASE: u32 = 8_000;
/// Loops in the road that tell the signals who is there, before the line and also behind the
/// junction.
pub const DETECTORS: u32 = 8_000;
pub const DETECTORS_ALL: u32 = 14_000;
/// What buses tell signals by that they come: a sender in each and a receiver at the junction.
/// Interim: Q46.i11 in the decision atlas.
pub const BUSES_FIRST: u32 = 5_000;
pub const SIGNS: u32 = 3_000;
pub const SIGNALS_OFF: u32 = 10_000;
pub const NEW_SIGNALS: u32 = 60_000;
pub const LIMIT: u32 = 400;
pub const LIMIT_PER_METRE: f64 = 4.0;
/// Marking a road's lanes anew: for each road, and for each metre of each direction whose lanes
/// change. Interim, as those that follow: Q27.i5 in the decision atlas.
pub const MARKING: u32 = 800;
pub const MARKING_PER_METRE: f64 = 12.0;
/// Other arrows on the lanes there are.
pub const ARROWS: u32 = 1_500;
/// A short lane before the junction.
pub const SHORT_LANE: u32 = 4_000;
/// The signs and islands where a road is made one-way, or two-way again.
pub const ONE_WAY: u32 = 1_500;
/// The signs that close a road to lorries, and what keeps cars out as well, for each road.
/// Interim: Q8 in the decision atlas has them all.
pub const NO_LORRIES: u32 = 1_500;
pub const NO_MOTORS: u32 = 3_000;

/// What helps people over a road: the stripes, lamps and signs of a zebra crossing, an island in the
/// middle, a signal with a button. Interim, as all about people on foot: Q49.i14 in the decision
/// atlas.
pub const ZEBRA: u32 = 6_000;
pub const ISLAND: u32 = 9_000;
pub const BUTTON: u32 = 25_000;
/// Metres an island takes from the road.
pub const ISLAND_WIDE: f64 = 2.0;

/// The limits a road may be given, in kilometres an hour, up to the one it was imported with.
pub const LIMITS: [u32; 9] = [20, 30, 40, 50, 60, 70, 80, 100, 120];

/// The cycle signals run at before anybody has looked at them.
const FIRST_CYCLE: u32 = 80;

/// A district: the network as imported, and how it is run before the engineer comes.
#[derive(Clone, Debug, PartialEq)]
pub struct District {
    pub network: Network,
    pub chart: Chart,
    pub controls: Vec<Control>,
    /// What is expected to come on an average day.
    pub counts: Counts,
    /// Traffic against what the size of the roads suggests.
    pub traffic: f64,
    pub hash: u64,
    /// The lanes that are not as they were found.
    pub lanes: Markings,
    /// What people cross the roads by where that is not as it was found.
    pub helps: Helps,
    /// The district as found, where something is not.
    found: Option<Arc<District>>,
}

impl District {
    #[must_use]
    pub fn new(plain: Plain) -> Self {
        let network = Network::new(plain);
        let hash = network.hash();
        let chart = Chart::new(&network);
        let counts = Counts::new(&network, &chart);
        let choices: Vec<(JunctionId, Vec<Vec<u64>>)> = network
            .plain
            .signals
            .iter()
            .map(|junction| (*junction, layouts(&network, &counts, *junction)))
            .filter(|(_, layouts)| !layouts.is_empty())
            .collect();
        let traffic = counts.traffic(&network, &choices, FIRST_CYCLE);
        let counts = counts.scaled(&network, traffic);
        let mut scatter = Scatter::new(hash, 1);
        let controls = (0..network.junctions.len())
            .map(|junction| {
                let first = scatter.word();
                if network.plain.signals.contains(&junction) {
                    let mut programme = first_programme(&network, &counts, junction);
                    // Nobody has set these signals to each other.
                    programme.offset = (first % u64::from(programme.cycle().max(1))) as u32;
                    Control::Signals(programme)
                } else {
                    first_signs(&network, junction)
                }
            })
            .collect();
        Self::found(network, chart, counts, traffic, controls)
    }

    /// A district of which it is known how it is run.
    #[must_use]
    pub fn found(
        network: Network,
        chart: Chart,
        counts: Counts,
        traffic: f64,
        controls: Vec<Control>,
    ) -> Self {
        Self {
            hash: network.hash_with_lines(),
            chart,
            counts,
            traffic,
            controls,
            network,
            lanes: Markings::new(),
            helps: Helps::new(),
            found: None,
        }
    }

    /// The district before anything was marked anew.
    #[must_use]
    pub fn as_found(&self) -> &Self {
        self.found.as_deref().unwrap_or(self)
    }

    /// Whether the roads are as `plan` has them.
    #[must_use]
    pub fn is_of(&self, plan: &Plan) -> bool {
        self.lanes == plan.lanes && self.helps == plan.helps
    }

    /// The district with the lanes and crossings of `plan` on some of its roads instead of those it
    /// was found with. Who lives where, the traffic and its name stay; signals keep their times.
    #[must_use]
    pub fn marked(self: &Arc<Self>, plan: &Plan) -> Arc<Self> {
        if self.is_of(plan) {
            return Arc::clone(self);
        }
        let found = self.found.as_ref().unwrap_or(self);
        let (lanes, helps) = (&plan.lanes, &plan.helps);
        if lanes.is_empty() && helps.is_empty() {
            return Arc::clone(found);
        }
        let network = found.network.marked(lanes, helps);
        let counts = found.counts.on(&network);
        let mut controls = found.controls.clone();
        for junction in touched(&network, lanes, helps) {
            controls[junction] = carried(
                &found.network,
                &network,
                &counts,
                junction,
                &found.controls[junction],
            );
        }
        Arc::new(Self {
            chart: Chart::new(&network),
            counts,
            traffic: found.traffic,
            controls,
            hash: found.hash,
            lanes: lanes.clone(),
            helps: helps.clone(),
            found: Some(Arc::clone(found)),
            network,
        })
    }

    /// A programme of this layout for an average day.
    #[must_use]
    pub fn programme(&self, junction: JunctionId, layout: Layout, cycle: u32) -> Programme {
        Programme::plain(&self.network, &self.counts, junction, layout, cycle)
    }

    /// The phases of `old` with times worked out from those who came in the `span` seconds of an
    /// hour that was played.
    #[must_use]
    pub fn worked_out(
        &self,
        junction: JunctionId,
        old: &Programme,
        came: &[u32],
        span: u64,
    ) -> Programme {
        let phases: Vec<u64> = old.phases.iter().map(|phase| phase.green).collect();
        let counts = Counts::seen(&self.network, came, span);
        let mut new = Programme::worked_out(&self.network, &counts, junction, &phases);
        new.offset = old.offset % new.cycle().max(1);
        new
    }

    /// Whether there is something to decide here: ways cross, or there were signals already, as
    /// where two roads only become one.
    #[must_use]
    pub fn is_managed(&self, junction: JunctionId) -> bool {
        self.network.junctions[junction].is_crossing(&self.network)
            || matches!(self.controls[junction], Control::Signals(_))
    }

    /// The limit a link was imported with, in whole kilometres an hour.
    #[must_use]
    pub fn limit(&self, link: LinkId) -> u32 {
        (self.network.link(link).limit * 3.6).round() as u32
    }
}

/// The junctions at the ends of these links, and those at which these crossings are.
fn touched(network: &Network, lanes: &Markings, helps: &Helps) -> BTreeSet<JunctionId> {
    let ends = |link: &LinkId| [network.link(*link).from, network.link(*link).to];
    let at = |id: &CrossingId| network.paths.crossings[*id].junction;
    let crossed = helps.keys().filter_map(at);
    lanes.keys().flat_map(ends).chain(crossed).collect()
}

/// How a junction is run after roads there were marked anew, if it was run by `control` before.
fn carried(
    old: &Network,
    new: &Network,
    counts: &Counts,
    junction: JunctionId,
    control: &Control,
) -> Control {
    match control {
        Control::RightFirst => Control::RightFirst,
        Control::Priority { major, halt } => {
            if *control == first_signs(old, junction) {
                return first_signs(new, junction);
            }
            let arriving = &new.junctions[junction].arriving;
            let was = |link: &LinkId| old.junctions[junction].arriving.contains(link);
            let named = |link: &LinkId| &new.link(*link).name;
            let goes_first = |link: &&LinkId| {
                major.contains(*link)
                    || (!was(link) && major.iter().any(|one| named(one) == named(link)))
            };
            let major: BTreeSet<LinkId> = arriving.iter().filter(goes_first).copied().collect();
            if major.is_empty() {
                Control::RightFirst
            } else {
                Control::Priority { major, halt: *halt }
            }
        }
        Control::Signals(programme) => {
            let same = programme.carried(old, new, junction);
            if same.check(new, junction).is_ok() {
                return Control::Signals(same);
            }
            // The roads may only have become wider for those on foot.
            let longer = same.stretched(new, junction, programme.cycle());
            if longer.check(new, junction).is_ok() {
                return Control::Signals(longer);
            }
            // The roads are not the same any more: other phases, as long as before together.
            let mut other = first_programme(new, counts, junction);
            if other.phases.is_empty() {
                return first_signs(new, junction);
            }
            other = other.stretched(new, junction, programme.cycle());
            other.offset = programme.offset % other.cycle().max(1);
            other.runs = programme.runs;
            other.buses = programme.buses;
            Control::Signals(other)
        }
    }
}

/// The phases of the layouts a junction's signals could have.
fn layouts(network: &Network, counts: &Counts, junction: JunctionId) -> Vec<Vec<u64>> {
    Layout::ALL
        .into_iter()
        .filter(|layout| {
            let programme = Programme::plain(network, counts, junction, *layout, FIRST_CYCLE);
            programme.check(network, junction).is_ok()
        })
        .map(|layout| layout.phases(network, junction))
        .collect()
}

/// OpenStreetMap does not know programmes: this is the one with which the junction is least busy
/// on the average day that was counted.
fn first_programme(network: &Network, counts: &Counts, junction: JunctionId) -> Programme {
    let plain = |layout| Programme::plain(network, counts, junction, layout, FIRST_CYCLE);
    Layout::ALL
        .into_iter()
        .filter(|layout| plain(*layout).check(network, junction).is_ok())
        .min_by(|a, b| {
            let load = |layout: &Layout| {
                let phases = layout.phases(network, junction);
                counts.load(network, junction, &phases, FIRST_CYCLE)
            };
            load(a).total_cmp(&load(b))
        })
        .map_or_else(|| plain(Layout::OneByOne), plain)
}

fn first_signs(network: &Network, junction: JunctionId) -> Control {
    let arriving = &network.junctions[junction].arriving;
    let link = |id: &LinkId| network.link(*id);
    let ring: BTreeSet<LinkId> = arriving
        .iter()
        .copied()
        .filter(|id| link(id).ring)
        .collect();
    if !ring.is_empty() {
        return Control::Priority {
            major: ring,
            halt: false,
        };
    }
    if arriving.iter().any(|id| link(id).sign.is_some()) {
        let halt = arriving.iter().any(|id| link(id).sign == Some(Sign::Stop));
        let major = arriving
            .iter()
            .copied()
            .filter(|id| link(id).sign.is_none() && link(id).class != Class::Cycleway)
            .collect();
        return Control::Priority { major, halt };
    }
    let best = arriving
        .iter()
        .map(|id| link(id).class)
        .min()
        .unwrap_or(Class::Street);
    let worst = arriving
        .iter()
        .map(|id| link(id).class)
        .max()
        .unwrap_or(Class::Street);
    if best == worst || (best >= Class::Street && worst < Class::Cycleway) {
        Control::RightFirst
    } else {
        Control::Priority {
            major: arriving
                .iter()
                .copied()
                .filter(|id| link(id).class == best)
                .collect(),
            halt: false,
        }
    }
}

/// The lanes to cross at once on foot, where these are too many without signals. The time people
/// lose does not say so: signals are there for more than time, and the game counts no accidents.
/// Interim: Q12.i1 in the decision atlas.
#[must_use]
pub fn keeps_signals(network: &Network, junction: JunctionId) -> Option<usize> {
    let place = &network.junctions[junction];
    let both = place.arriving.iter().chain(&place.leaving);
    let most = both
        .map(|link| network.link(*link).car_lanes().count())
        .max()?;
    (most > 1).then_some(most)
}

/// The roads to a junction that are the largest of those there.
#[must_use]
pub fn main_road(network: &Network, junction: JunctionId) -> BTreeSet<LinkId> {
    let arriving = &network.junctions[junction].arriving;
    let class = |link: &LinkId| network.link(*link).class;
    let best = arriving.iter().map(class).min();
    arriving
        .iter()
        .copied()
        .filter(|link| Some(class(link)) == best)
        .collect()
}

/// Whether `a` has to let `b` go where their paths meet, both having green or neither a signal.
#[must_use]
pub fn yields(network: &Network, control: &Control, a: &Turn, b: &Turn) -> bool {
    let first = |turn: &Turn| (turn.from, turn.from_lane, turn.to, turn.to_lane);
    if a.from == b.from {
        return match ((a.cycles, a.buses), (b.cycles, b.buses)) {
            // A car that turns lets the bicycles beside it go on; one that turns left lets the cars.
            ((false, _), (true, _)) => a.way == Way::Right && b.way != Way::Left,
            ((true, _), (false, _)) => !(b.way == Way::Right && a.way != Way::Left),
            // A bus comes out of its lane before the cars.
            ((_, false), (_, true)) => b.way != Way::Left,
            ((_, true), (_, false)) => a.way == Way::Left,
            _ => first(a) > first(b),
        };
    }
    if let Control::Priority { major, .. } = control {
        let (mine, theirs) = (major.contains(&a.from), major.contains(&b.from));
        if mine != theirs {
            return theirs;
        }
    }
    let angle = bend(
        heading(&network.link(a.from).path, true),
        heading(&network.link(b.from).path, true),
    );
    if angle.abs() > 2.3 {
        // They face each other: whoever turns left waits.
        let left = |turn: &Turn| turn.way >= Way::Left;
        if left(a) != left(b) {
            return left(a);
        }
        // Into the same road, the right turn goes first.
        if (a.way == Way::Right) != (b.way == Way::Right) {
            return b.way == Way::Right;
        }
        return first(a) > first(b);
    }
    if angle.abs() < 0.6 {
        // Side by side: the smaller road waits.
        let class = |turn: &Turn| (network.link(turn.from).class, turn.cycles, first(turn));
        return class(a) > class(b);
    }
    angle > 0.0
}

/// To whom a road is closed. Whoever lives on it, or can get to where he goes by no other way,
/// still may.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Shut {
    Lorries,
    /// Cars and lorries.
    Motors,
    /// Everybody, on bicycles too.
    All,
}

impl Shut {
    pub const ALL: [Self; 3] = [Self::Lorries, Self::Motors, Self::All];

    #[must_use]
    pub fn bars(self, kind: Kind) -> bool {
        match kind {
            Kind::Lorry => true,
            Kind::Car => self >= Self::Motors,
            Kind::Bicycle => self == Self::All,
            // Its line goes there, whatever the sign says.
            Kind::Bus => false,
        }
    }

    #[must_use]
    pub fn cost(self) -> u32 {
        match self {
            Self::Lorries => NO_LORRIES,
            Self::Motors | Self::All => NO_MOTORS,
        }
    }
}

/// One change, as a person or a scripted engineer gives it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Command {
    /// How a junction is run; `None` is how it was found.
    SetControl {
        junction: JunctionId,
        control: Option<Control>,
    },
    /// The limit on some links, in kilometres an hour.
    SetLimit { links: Vec<LinkId>, limit: u32 },
    /// The lanes of some links; `None` is as they were found. Their widths follow from the road's.
    /// The hour begins again, for nobody marks a road while people drive on it.
    SetLanes {
        lanes: Vec<(LinkId, Option<Vec<Lane>>)>,
    },
    /// Closes roads to whoever only comes through; `None` opens them.
    SetShut {
        links: Vec<LinkId>,
        shut: Option<Shut>,
    },
    /// What helps people over a road; `None` is as it was found. The hour begins again.
    SetHelp {
        crossing: CrossingId,
        help: Option<Help>,
    },
}

impl Command {
    /// Whether it changes the road itself, which is done at night: the hour begins again.
    #[must_use]
    pub fn is_built(&self) -> bool {
        matches!(self, Self::SetLanes { .. } | Self::SetHelp { .. })
    }
}

/// What a tool would do to a road or a street.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    pub lanes: Vec<(LinkId, Option<Vec<Lane>>)>,
    /// Euros more than the plan costs now.
    pub cost: i64,
    /// Stretches it fits on, and on which it does not.
    pub fits: usize,
    pub refused: usize,
}

/// All that differs from the district as imported.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub controls: BTreeMap<JunctionId, Control>,
    pub limits: BTreeMap<LinkId, u32>,
    /// The lanes of both links of every road that was marked anew.
    pub lanes: Markings,
    /// The links that are closed, and to whom.
    pub shut: BTreeMap<LinkId, Shut>,
    /// What people cross roads by where that is not as it was found.
    #[serde(default)]
    pub helps: Helps,
}

impl Plan {
    /// How a junction is run in `district`, which has the plan's lanes.
    #[must_use]
    pub fn control<'a>(&'a self, district: &'a District, junction: JunctionId) -> &'a Control {
        debug_assert!(district.is_of(self), "a district with other roads");
        self.controls
            .get(&junction)
            .unwrap_or(&district.controls[junction])
    }

    /// The limit on a link in kilometres an hour.
    #[must_use]
    pub fn limit(&self, district: &District, link: LinkId) -> u32 {
        self.limits
            .get(&link)
            .copied()
            .unwrap_or_else(|| district.limit(link))
    }

    /// Metres a second people go at most on a link: its limit, and less where lanes are narrow.
    #[must_use]
    pub fn goes(&self, district: &District, link: LinkId) -> f64 {
        let road = district.network.link(link);
        let limit = match self.limits.get(&link) {
            Some(limit) => f64::from(*limit) / 3.6,
            None => road.limit,
        };
        if road.narrowed {
            limit.min(section::SLOWED)
        } else {
            limit
        }
    }

    /// The plan with `command` carried out.
    ///
    /// # Errors
    ///
    /// Why it cannot be, in words for the player.
    pub fn with(&self, district: &Arc<District>, command: &Command) -> Result<Self, String> {
        let district = &district.marked(self);
        let network = &district.network;
        let mut plan = self.clone();
        match command {
            Command::SetControl { junction, control } => {
                let place = network
                    .junctions
                    .get(*junction)
                    .ok_or("there is no such junction")?;
                let control = control.as_ref().unwrap_or(&district.controls[*junction]);
                match control {
                    Control::Signals(programme) => {
                        if !district.is_managed(*junction) {
                            return Err("nothing crosses here".into());
                        }
                        programme.check(network, *junction)?;
                    }
                    Control::Priority { major, .. } => {
                        if !major.iter().all(|link| place.arriving.contains(link)) {
                            return Err("that road does not lead here".into());
                        }
                        if major.is_empty() {
                            return Err("some road has to go first".into());
                        }
                    }
                    Control::RightFirst => {}
                }
                if matches!(district.controls[*junction], Control::Signals(_))
                    && !matches!(control, Control::Signals(_))
                    && let Some(lanes) = keeps_signals(network, *junction)
                {
                    return Err(format!(
                        "the signals have to stay: people on foot cross {lanes} lanes here"
                    ));
                }
                if *control == district.controls[*junction] {
                    plan.controls.remove(junction);
                } else {
                    plan.controls.insert(*junction, control.clone());
                }
            }
            Command::SetLimit { links, limit } => {
                for link in links {
                    if *link >= network.links().len() {
                        return Err("there is no such road".into());
                    }
                    if !network.link(*link).is_open() {
                        continue;
                    }
                    let first = district.limit(*link);
                    if *limit >= first {
                        // No road is made for more than it had.
                        plan.limits.remove(link);
                    } else if LIMITS.contains(limit) {
                        plan.limits.insert(*link, *limit);
                    } else {
                        return Err("there is no sign for that limit".into());
                    }
                }
            }
            Command::SetLanes { lanes } => return self.marked(district, lanes),
            Command::SetHelp { crossing, help } => return self.helped(district, *crossing, *help),
            Command::SetShut { links, shut } => {
                let mut why = None;
                let mut is_done = false;
                for link in links {
                    if *link >= network.links().len() {
                        return Err("there is no such road".into());
                    }
                    let Some(shut) = shut else {
                        plan.shut.remove(link);
                        is_done = true;
                        continue;
                    };
                    match closes(network, *link) {
                        Ok(()) => {
                            plan.shut.insert(*link, *shut);
                            is_done = true;
                        }
                        Err(reason) => {
                            why.get_or_insert(reason);
                        }
                    }
                }
                if !is_done {
                    return Err(why.unwrap_or("there is no such road").into());
                }
            }
        }
        Ok(plan)
    }

    /// Whether `kind` may only use a link to get to somebody there.
    #[must_use]
    pub fn bars(&self, link: LinkId, kind: Kind) -> bool {
        self.shut.get(&link).is_some_and(|shut| shut.bars(kind))
    }

    /// The lanes the plan has if some links get others, with their widths.
    ///
    /// # Errors
    ///
    /// Why they do not fit, in words for the player.
    pub fn fits(
        &self,
        district: &District,
        wanted: &[(LinkId, Option<Vec<Lane>>)],
    ) -> Result<Markings, String> {
        let found = &district.as_found().network;
        let mut asked: BTreeMap<LinkId, &[Lane]> = BTreeMap::new();
        for (link, lanes) in wanted {
            if *link >= found.links().len() {
                return Err("there is no such road".into());
            }
            let as_found = &found.link(*link).lanes;
            asked.insert(*link, lanes.as_ref().unwrap_or(as_found));
        }
        let mut marked = self.lanes.clone();
        let roads: BTreeSet<LinkId> = asked
            .keys()
            .map(|link| {
                found
                    .link(*link)
                    .opposite
                    .map_or(*link, |back| back.min(*link))
            })
            .collect();
        for link in roads {
            let back = found.link(link).opposite;
            let get = |link: LinkId| -> Vec<Lane> {
                match (asked.get(&link), self.lanes.get(&link)) {
                    (Some(lanes), _) => lanes.to_vec(),
                    (None, Some(lanes)) => lanes.clone(),
                    (None, None) => found.link(link).lanes.clone(),
                }
            };
            let new = [get(link), back.map(get).unwrap_or_default()];
            let is_found =
                |link: LinkId, lanes: &[Lane]| section::is_same(&found.link(link).lanes, lanes);
            if is_found(link, &new[0]) && back.is_none_or(|back| is_found(back, &new[1])) {
                marked.remove(&link);
                back.map(|back| marked.remove(&back));
                continue;
            }
            let (road, other) = (found.link(link), back.map(|back| found.link(back)));
            allows(found, link, &new[0])?;
            if let Some(back) = back {
                allows(found, back, &new[1])?;
            }
            if road.for_cars() || other.is_some_and(Link::for_cars) {
                let drives = |lanes: &[Lane]| lanes.iter().any(|lane| lane.of == Use::Traffic);
                if !new.iter().any(|lanes| drives(lanes)) {
                    return Err("one lane has to stay for those who live there".into());
                }
            }
            let [there, against] = section::fit(road, other, [&new[0], &new[1]])?.lanes;
            marked.insert(link, there);
            if let Some(back) = back {
                marked.insert(back, against);
            }
        }
        Ok(marked)
    }

    /// How a road, or where `whole` is set every stretch of its street where it fits, is marked by
    /// `tool`.
    ///
    /// # Errors
    ///
    /// Why it does not fit anywhere, in words for the player.
    pub fn offer(
        &self,
        district: &District,
        tool: Tool,
        link: LinkId,
        whole: bool,
    ) -> Result<Offer, String> {
        let network = &district.network;
        let mut links = vec![link];
        if whole && tool.is_one_sided() {
            let along = network.course(link).into_iter();
            links.extend(along.filter(|other| *other != link));
        } else if whole && tool.is_for_streets() {
            links.extend(
                network
                    .street(link)
                    .into_iter()
                    .filter(|other| *other != link),
            );
        }
        let mut done: BTreeSet<LinkId> = BTreeSet::new();
        let mut offer = Offer::default();
        let mut refused = None;
        for link in links {
            let road = network
                .link(link)
                .opposite
                .map_or(link, |back| back.min(link));
            if !done.insert(road) {
                continue;
            }
            let Some(marks) = tool.marks(network, link) else {
                continue;
            };
            let marks: Vec<_> = marks
                .into_iter()
                .map(|(link, lanes)| (link, Some(lanes)))
                .collect();
            match self.fits(district, &marks) {
                Ok(_) => {
                    offer.fits += 1;
                    offer.lanes.extend(marks);
                }
                Err(why) => {
                    offer.refused += 1;
                    refused.get_or_insert(why);
                }
            }
        }
        if offer.fits == 0 {
            return Err(refused.unwrap_or_else(|| "there is nothing to mark".into()));
        }
        let lanes = self.fits(district, &offer.lanes)?;
        let found = &district.as_found().network;
        offer.cost = i64::from(markings(found, &lanes)) - i64::from(markings(found, &self.lanes));
        Ok(offer)
    }

    /// The plan with other lanes on some links, and all else brought into line with them.
    fn marked(
        &self,
        district: &Arc<District>,
        wanted: &[(LinkId, Option<Vec<Lane>>)],
    ) -> Result<Self, String> {
        let mut plan = self.clone();
        plan.lanes = self.fits(district, wanted)?;
        let new = district.marked(&plan);
        still_reaches(district.as_found(), &new)?;
        for (crossing, help) in &plan.helps {
            helps(&new, &plan, &new.network.paths.crossings[*crossing], *help)?;
        }
        plan.follow(district, &new)?;
        Ok(plan)
    }

    /// The plan with other help at a crossing.
    fn helped(
        &self,
        district: &Arc<District>,
        crossing: CrossingId,
        help: Option<Help>,
    ) -> Result<Self, String> {
        let found = &district.as_found().network.paths.crossings;
        let as_found = found.get(crossing).ok_or("there is no such crossing")?;
        let as_found = Help {
            guard: as_found.guard,
            island: as_found.island,
        };
        let mut plan = self.clone();
        match help.filter(|help| *help != as_found) {
            Some(help) => {
                let here = &district.network.paths.crossings[crossing];
                helps(district, self, here, help)?;
                plan.helps.insert(crossing, help);
            }
            None => {
                plan.helps.remove(&crossing);
            }
        }
        let new = district.marked(&plan);
        plan.follow(district, &new)?;
        Ok(plan)
    }

    /// Brings signals, signs and limits set for the lanes of `old` into line with those of `new`.
    fn follow(&mut self, old: &District, new: &District) -> Result<(), String> {
        let mut junctions = touched(&new.network, &old.lanes, &old.helps);
        junctions.extend(touched(&new.network, &new.lanes, &new.helps));
        for junction in junctions {
            let Some(control) = self.controls.remove(&junction) else {
                continue;
            };
            let (networks, counts) = ((&old.network, &new.network), &new.counts);
            let control = carried(networks.0, networks.1, counts, junction, &control);
            if matches!(new.controls[junction], Control::Signals(_))
                && !matches!(control, Control::Signals(_))
                && let Some(lanes) = keeps_signals(&new.network, junction)
            {
                return Err(format!(
                    "the signals are off at {}, and people on foot would cross {lanes} lanes there",
                    new.network.name(junction)
                ));
            }
            if control != new.controls[junction] {
                self.controls.insert(junction, control);
            }
        }
        for (link, road) in new.network.links().iter().enumerate() {
            let was_open = old.network.link(link).is_open();
            if !road.is_open() {
                self.limits.remove(&link);
                self.shut.remove(&link);
            } else if let Some(back) = road.opposite.filter(|_| !was_open) {
                if let Some(limit) = self.limits.get(&back).copied() {
                    self.limits.insert(link, limit);
                }
                if let Some(shut) = self.shut.get(&back).copied() {
                    self.shut.insert(link, shut);
                }
            }
        }
        Ok(())
    }

    /// What the plan costs, in euros.
    #[must_use]
    pub fn cost(&self, district: &Arc<District>) -> u32 {
        let district = district.marked(self);
        let controls: u32 = self
            .controls
            .iter()
            .map(|(junction, control)| price(&district.controls[*junction], control))
            .sum();
        let limits: f64 = self
            .limits
            .keys()
            .map(|link| {
                let link = district.network.link(*link);
                let whole = f64::from(LIMIT) + LIMIT_PER_METRE * link.length;
                let back = link.opposite.map(|back| district.network.link(back));
                if back.is_some_and(Link::is_open) {
                    whole / 2.0
                } else {
                    whole
                }
            })
            .sum();
        let mut shut: BTreeMap<LinkId, u32> = BTreeMap::new();
        for (link, one) in &self.shut {
            let back = district.network.link(*link).opposite;
            let road = shut
                .entry(back.map_or(*link, |back| back.min(*link)))
                .or_default();
            *road = one.cost().max(*road);
        }
        let found = &district.as_found().network.paths.crossings;
        let helps = self.helps.iter();
        let helps = helps.map(|(id, help)| help_price(&found[*id], *help));
        controls
            + helps.sum::<u32>()
            + limits.round() as u32
            + shut.values().sum::<u32>()
            + markings(&district.as_found().network, &self.lanes)
    }
}

/// Whether people can be given this help at a crossing.
pub fn helps(district: &District, plan: &Plan, at: &Crossing, help: Help) -> Result<(), String> {
    let network = &district.network;
    if at.is_free || at.halves.is_empty() {
        return Err("nobody drives there".into());
    }
    let links = || at.halves.iter().map(|half| network.link(half.link));
    if links().any(|link| link.class <= Class::Trunk) {
        return Err("nobody crosses that road on foot".into());
    }
    match help.guard {
        Guard::Gap => {}
        Guard::Zebra => {
            let has_signals =
                |junction| matches!(plan.control(district, junction), Control::Signals(_));
            if at.junction.is_some_and(has_signals) {
                return Err("the signals there tell people when to cross".into());
            }
            if links().any(|link| link.car_lanes().count() > 1) {
                return Err("in two lanes side by side one car would hide who crosses".into());
            }
            if at
                .halves
                .iter()
                .any(|half| plan.goes(district, half.link) > TAME)
            {
                return Err("people drive too fast there: more than 50 km/h".into());
            }
        }
        Guard::Button => {
            if at.junction.is_some() {
                return Err("right at a junction the signals have to be the junction's".into());
            }
            if help.island {
                return Err("with a signal people go over at once".into());
            }
        }
    }
    if help.island && !at.island {
        if at.halves.len() < 2 {
            return Err("everybody comes from one side, and there is no middle".into());
        }
        // Cars that are parked beside the lanes go.
        let wide = links().next().map_or(0.0, |link| link.room.wide);
        let least = section::NARROWEST;
        let lanes = links().flat_map(|link| &link.lanes);
        let taken = lanes.filter(|lane| lane.short.is_none() && !lane.apart);
        let taken: f64 = taken.map(|lane| lane.wide.min(least)).sum();
        let missing = taken + ISLAND_WIDE - wide;
        if missing > 1e-6 {
            return Err(format!(
                "the road is too narrow for an island: {missing:.1} m are missing"
            ));
        }
    }
    Ok(())
}

/// What it costs to give people this help at a crossing.
#[must_use]
pub fn help_price(found: &Crossing, help: Help) -> u32 {
    let guard = match help.guard {
        guard if guard == found.guard => 0,
        Guard::Gap => SIGNS,
        Guard::Zebra => ZEBRA,
        Guard::Button => BUTTON,
    };
    let island = match (found.island, help.island) {
        (false, true) => ISLAND,
        (true, false) => SIGNS,
        _ => 0,
    };
    guard + island
}

/// Whether a link is one that can be closed.
fn closes(network: &Network, link: LinkId) -> Result<(), &'static str> {
    let road = network.link(link);
    let is_gate = |gate: &crate::network::Gate| [gate.into, gate.out].contains(&Some(link));
    if !road.is_open() || !road.for_cars() {
        Err("no car goes there")
    } else if road.class <= Class::Trunk {
        Err("that road is the country's, not the city's")
    } else if network.plain.gates.iter().any(is_gate) {
        Err("everybody here comes into the district or leaves it")
    } else {
        Ok(())
    }
}

/// What it costs to mark the lanes of these links.
#[must_use]
pub fn markings(found: &Network, lanes: &Markings) -> u32 {
    let roads = lanes.keys().filter(|link| {
        let back = found.link(**link).opposite;
        back.is_none_or(|back| back > **link)
    });
    let costs = roads.map(|link| {
        let back = found.link(*link).opposite;
        marking(
            found,
            *link,
            [&lanes[link], back.map_or(&[], |back| &lanes[&back])],
        )
    });
    costs.sum::<f64>().round() as u32
}

/// What it costs to give a road these lanes, those of `link` and those of the other direction.
fn marking(found: &Network, link: LinkId, lanes: [&[Lane]; 2]) -> f64 {
    let road = found.link(link);
    let old = [
        &road.lanes[..],
        road.opposite.map_or(&[], |back| &found.link(back).lanes),
    ];
    let of = |lanes: &[Lane]| -> Vec<(Use, bool)> {
        let full = lanes.iter().filter(|lane| lane.short.is_none());
        full.map(|lane| (lane.of, lane.apart)).collect()
    };
    let drives = |lanes: &[Lane]| lanes.iter().any(|lane| lane.of == Use::Traffic);
    let (mut cost, mut is_marked, mut turns) = (0.0, false, false);
    for (old, new) in old.into_iter().zip(lanes) {
        let is_other = of(old) != of(new);
        if is_other {
            cost += MARKING_PER_METRE * road.length;
        }
        if new.iter().any(|lane| lane.short.is_some()) {
            cost += f64::from(SHORT_LANE);
        } else if !is_other && !section::is_same(old, new) {
            cost += f64::from(ARROWS);
        }
        is_marked |= is_other;
        turns |= drives(old) != drives(new);
    }
    if is_marked {
        cost += f64::from(MARKING);
    }
    if turns {
        cost += f64::from(ONE_WAY);
    }
    cost
}

/// Whether a link may have these lanes at all, however wide the road is.
fn allows(found: &Network, link: LinkId, lanes: &[Lane]) -> Result<(), String> {
    let road = found.link(link);
    let kept = |lanes: &[Lane]| lanes.iter().filter(|lane| lane.apart).count();
    if kept(&road.lanes) != kept(lanes) {
        return Err("the track beside the road stays".into());
    }
    let order = |lane: &Lane| match lane.of {
        Use::Bicycles => 0,
        Use::Buses => 1,
        Use::Traffic => 2,
    };
    if !lanes.iter().map(order).is_sorted() {
        return Err("bicycles keep to the kerb, and buses beside them".into());
    }
    if lanes.iter().filter(|lane| order(lane) == 0).count() > 1 {
        return Err("bicycles need one lane of their own, not two".into());
    }
    let is_gate = |gate: &crate::network::Gate| [gate.into, gate.out].contains(&Some(link));
    if found.plain.gates.iter().any(is_gate) {
        let has = |lanes: &[Lane], of: Use| lanes.iter().any(|lane| lane.of == of);
        if has(&road.lanes, Use::Traffic) && !has(lanes, Use::Traffic) {
            return Err("this road leads out of the district and has to stay open".into());
        }
    }
    let mut last = Way::Right;
    for arrows in lanes.iter().filter_map(|lane| lane.arrows) {
        let ways = [
            (arrows.right, Way::Right),
            (arrows.through, Way::Through),
            (arrows.left, Way::Left),
        ];
        let mut shown = ways.into_iter().filter(|(is_shown, _)| *is_shown);
        let Some((_, first)) = shown.next() else {
            continue;
        };
        if first < last {
            return Err("those who turn would cross the ones beside them".into());
        }
        last = shown.next_back().map_or(first, |(_, way)| way);
    }
    Ok(())
}

/// Refuses lanes by which somebody could no longer get to where he goes.
fn still_reaches(old: &District, new: &District) -> Result<(), String> {
    let (before, after) = (&old.network, &new.network);
    if let Some(line) = after.plain.lines.iter().find(|line| !line.is_open(after)) {
        return Err(format!("the buses of line {} go that way", line.name));
    }
    for kind in [Kind::Car, Kind::Bicycle] {
        let closes =
            |link: &LinkId| before.link(*link).takes(kind) && !after.link(*link).takes(kind);
        if !new.lanes.keys().any(closes) {
            continue;
        }
        let gates = &before.plain.gates;
        let ends = |link: &LinkId| {
            let road = before.link(*link);
            let leads = |gate: &crate::network::Gate| [gate.into, gate.out].contains(&Some(*link));
            road.takes(kind) && (road.homes + road.jobs >= 1.0 || gates.iter().any(leads))
        };
        let ends: Vec<LinkId> = (0..before.links().len()).filter(ends).collect();
        let now = |link: LinkId| after.open_for(link, kind);
        for from in &ends {
            let reached = old.chart.reaches(kind, *from);
            let still = now(*from).map(|from| new.chart.reaches(kind, from));
            for to in ends.iter().filter(|to| reached[**to]) {
                let is_reached = still
                    .as_ref()
                    .zip(now(*to))
                    .is_some_and(|(still, to)| still[to]);
                if !is_reached {
                    let name = |link: LinkId| match &before.link(link).name[..] {
                        "" => "a road without a name",
                        name => name,
                    };
                    let who = if kind.is_bicycle() { "ride" } else { "drive" };
                    return Err(format!(
                        "nobody could {who} from {} to {} any more",
                        name(*from),
                        name(*to)
                    ));
                }
            }
        }
    }
    Ok(())
}

/// What the loops cost that signals need to run so.
#[must_use]
pub fn detectors(runs: Runs) -> u32 {
    match runs {
        Runs::Fixed => 0,
        Runs::Answers => DETECTORS,
        Runs::Pressure => DETECTORS_ALL,
    }
}

/// What it costs to run a junction by `new` instead of `old`.
#[must_use]
pub fn price(old: &Control, new: &Control) -> u32 {
    match (old, new) {
        _ if old == new => 0,
        (Control::Signals(old), Control::Signals(new)) => {
            let phases = |programme: &Programme| -> Vec<u64> {
                programme.phases.iter().map(|phase| phase.green).collect()
            };
            let timing = if phases(old) != phases(new) {
                REPHASE
            } else if (&old.phases, old.offset) != (&new.phases, new.offset) {
                RETIME
            } else {
                0
            };
            let buses = if new.buses && !old.buses {
                BUSES_FIRST
            } else {
                0
            };
            timing + buses + detectors(new.runs).saturating_sub(detectors(old.runs))
        }
        (_, Control::Signals(new)) => {
            NEW_SIGNALS + detectors(new.runs) + if new.buses { BUSES_FIRST } else { 0 }
        }
        (Control::Signals(_), _) => SIGNALS_OFF,
        _ => SIGNS,
    }
}
