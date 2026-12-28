//! What the engineer changes: a plan is the difference between a district as imported and as it is
//! to be run, so taking something back costs nothing.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::count::Counts;
use crate::geometry::{bend, heading};
use crate::hash::Scatter;
use crate::network::{Class, Control, JunctionId, LinkId, Network, Plain, Sign, Turn, Way};
use crate::route::Chart;
use crate::signal::{Layout, Programme, Runs};

/// What things cost, in euros. Interim: Q8 in the decision atlas.
pub const RETIME: u32 = 1_500;
pub const REPHASE: u32 = 8_000;
/// Loops in the road that tell the signals who is there, before the line and also behind the
/// junction.
pub const DETECTORS: u32 = 5_000;
pub const DETECTORS_ALL: u32 = 12_000;
pub const SIGNS: u32 = 3_000;
pub const SIGNALS_OFF: u32 = 10_000;
pub const NEW_SIGNALS: u32 = 60_000;
pub const LIMIT: u32 = 400;
pub const LIMIT_PER_METRE: f64 = 4.0;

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
        let counts = counts.scaled(traffic);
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
            hash: network.hash(),
            chart,
            counts,
            traffic,
            controls,
            network,
        }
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

/// The lanes to cross at once on foot, where these are too many without signals.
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
        return match (a.cycles, b.cycles) {
            // A car that turns lets the bicycles beside it go on; one that turns left lets the cars.
            (false, true) => a.way == Way::Right && b.way != Way::Left,
            (true, false) => !(b.way == Way::Right && a.way != Way::Left),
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
}

/// All that differs from the district as imported.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub controls: BTreeMap<JunctionId, Control>,
    pub limits: BTreeMap<LinkId, u32>,
}

impl Plan {
    #[must_use]
    pub fn control<'a>(&'a self, district: &'a District, junction: JunctionId) -> &'a Control {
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

    /// The plan with `command` carried out.
    ///
    /// # Errors
    ///
    /// Why it cannot be, in words for the player.
    pub fn with(&self, district: &District, command: &Command) -> Result<Self, String> {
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
        }
        Ok(plan)
    }

    /// What the plan costs, in euros.
    #[must_use]
    pub fn cost(&self, district: &District) -> u32 {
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
                if link.opposite.is_some() {
                    whole / 2.0
                } else {
                    whole
                }
            })
            .sum();
        controls + limits.round() as u32
    }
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
            timing + detectors(new.runs).saturating_sub(detectors(old.runs))
        }
        (_, Control::Signals(new)) => NEW_SIGNALS + detectors(new.runs),
        (Control::Signals(_), _) => SIGNALS_OFF,
        _ => SIGNS,
    }
}
