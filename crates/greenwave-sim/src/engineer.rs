//! Scripted engineers. They change a district by the commands a person has, within the same
//! budget, and know nothing a person cannot see. They judge the rules: see `examples/engineers`.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::demand::Demand;
use crate::measure::Report;
use crate::network::{Class, Control, JunctionId, LinkId, Network, Way};
use crate::plan::{Command, District, Plan, main_road};
use crate::scenario::Goal;
use crate::signal::{GREEN, Layout, Programme};
use crate::trial::{Verdict, run};
use crate::wave::approaches;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Engineer {
    /// Leaves everything as imported.
    Idle,
    /// Gives every signal this cycle, whatever goes on there.
    Cycle(u32),
    /// Puts this layout at every signal.
    Layout(Layout),
    /// Makes everything but motorways this slow.
    Slow(u32),
    /// Switches every signal off.
    Dark,
    /// Switches signals off where people stand longest, as far as that is allowed and the money goes.
    Darkest,
    /// Looks where people stand, changes one thing there, runs the hour again and keeps what helps.
    Looks { trials: u32 },
    /// Sets the signals along the main road to each other, for the direction with more traffic.
    Wave,
    /// A wave first, then looks.
    Both { trials: u32 },
}

impl Engineer {
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::Idle => "as imported".into(),
            Self::Cycle(cycle) => format!("cycle {cycle} s everywhere"),
            Self::Layout(Layout::Facing) => "two phases everywhere".into(),
            Self::Layout(Layout::LeftApart) => "left turns apart everywhere".into(),
            Self::Layout(Layout::OneByOne) => "each road alone everywhere".into(),
            Self::Slow(limit) => format!("{limit} km/h everywhere"),
            Self::Dark => "all signals off".into(),
            Self::Darkest => "signals off where most stand".into(),
            Self::Looks { trials } => format!("looks at the queues ({trials} trials)"),
            Self::Wave => "green wave".into(),
            Self::Both { trials } => format!("green wave, then looks ({trials})"),
        }
    }

    /// The plan this engineer makes. The careless rules ignore the budget; the table says what
    /// they cost.
    #[must_use]
    pub fn plan(self, district: &Arc<District>, demand: &Arc<Demand>, goal: &Goal) -> Plan {
        let network = &district.network;
        let mut plan = Plan::default();
        let mut give = |command: Command| {
            if let Ok(next) = plan.with(district, &command) {
                plan = next;
            }
        };
        match self {
            Self::Idle => {}
            Self::Cycle(cycle) => {
                for (junction, programme) in signals(district, &Plan::default()) {
                    give(set(junction, programme.stretched(cycle)));
                }
            }
            Self::Layout(layout) => {
                for (junction, old) in signals(district, &Plan::default()) {
                    let mut programme = district.programme(junction, layout, old.cycle());
                    programme.offset = old.offset;
                    give(set(junction, programme));
                }
            }
            Self::Slow(limit) => {
                let links = (0..network.links().len())
                    .filter(|link| network.link(*link).class > Class::Trunk)
                    .collect();
                give(Command::SetLimit { links, limit });
            }
            Self::Dark => {
                for (junction, _) in signals(district, &Plan::default()) {
                    give(dark(network, junction));
                }
            }
            Self::Darkest => {
                let strain = run(district, demand, plan.clone()).strain;
                let stood = |junction: usize| strain.movements[junction].iter().sum::<f64>();
                let mut all: Vec<JunctionId> = signals(district, &plan)
                    .into_iter()
                    .map(|(junction, _)| junction)
                    .collect();
                all.sort_by(|a, b| stood(*b).total_cmp(&stood(*a)).then(a.cmp(b)));
                for junction in all {
                    if let Ok(next) = plan.with(district, &dark(network, junction))
                        && next.cost(district) <= goal.budget
                    {
                        plan = next;
                    }
                }
            }
            Self::Looks { trials } => return look(district, demand, goal, plan, trials),
            Self::Wave => return wave(district, demand, goal),
            Self::Both { trials } => {
                let plan = wave(district, demand, goal);
                return look(district, demand, goal, plan, trials);
            }
        }
        plan
    }
}

fn dark(network: &Network, junction: JunctionId) -> Command {
    Command::SetControl {
        junction,
        control: Some(Control::Priority {
            major: main_road(network, junction),
            halt: false,
        }),
    }
}

fn set(junction: JunctionId, programme: Programme) -> Command {
    Command::SetControl {
        junction,
        control: Some(Control::Signals(programme)),
    }
}

/// The junctions with signals and what these run by.
#[must_use]
pub fn signals(district: &District, plan: &Plan) -> Vec<(JunctionId, Programme)> {
    (0..district.network.junctions.len())
        .filter_map(|junction| match plan.control(district, junction) {
            Control::Signals(programme) => Some((junction, programme.clone())),
            _ => None,
        })
        .collect()
}

/// Seconds people lose on the average, those who have not arrived counted by what they have lost.
fn lost(report: &Report) -> f64 {
    report.all().lost()
}

/// Goes to the junctions where most time is stood, tries what a person would, and keeps it if the
/// same hour goes better by it.
fn look(
    district: &Arc<District>,
    demand: &Arc<Demand>,
    goal: &Goal,
    start: Plan,
    trials: u32,
) -> Plan {
    let network = &district.network;
    let mut plan = start;
    let mut verdict = run(district, demand, plan.clone());
    let mut left = trials.saturating_sub(1);
    // What has been tried at a junction since it last changed.
    let mut tried: Vec<usize> = vec![0; network.junctions.len()];
    while left > 0 {
        let stood = |junction: usize| verdict.strain.movements[junction].iter().sum::<f64>();
        let worst = (0..network.junctions.len())
            .filter(|junction| tried[*junction] < ideas(district, &plan, &verdict, *junction).len())
            .max_by(|a, b| {
                let worth = |junction: usize| stood(junction) / (1 + tried[junction]) as f64;
                worth(*a).total_cmp(&worth(*b)).then(b.cmp(a))
            });
        let Some(junction) = worst.filter(|junction| stood(*junction) > 0.0) else {
            break;
        };
        let idea = ideas(district, &plan, &verdict, junction)[tried[junction]].clone();
        tried[junction] += 1;
        let Ok(next) = plan.with(
            district,
            &Command::SetControl {
                junction,
                control: Some(idea),
            },
        ) else {
            continue;
        };
        if next == plan || next.cost(district) > goal.budget {
            continue;
        }
        left -= 1;
        let after = run(district, demand, next.clone());
        if lost(&after.report) < lost(&verdict.report) - 0.05 {
            plan = next;
            verdict = after;
            tried[junction] = 0;
        }
    }
    plan
}

/// What one might try at a junction, given where people stand: the likeliest first.
fn ideas(
    district: &District,
    plan: &Plan,
    verdict: &Verdict,
    junction: JunctionId,
) -> Vec<Control> {
    let network = &district.network;
    let stood = &verdict.strain.movements[junction];
    let mut ideas = Vec::new();
    match plan.control(district, junction) {
        Control::Signals(programme) => {
            let phases: Vec<f64> = programme
                .phases
                .iter()
                .map(|phase| {
                    (0..stood.len())
                        .filter(|index| phase.green & (1 << index) != 0)
                        .map(|index| stood[index])
                        .sum()
                })
                .collect();
            let most = (0..phases.len()).max_by(|a, b| phases[*a].total_cmp(&phases[*b]));
            let least = (0..phases.len()).min_by(|a, b| phases[*a].total_cmp(&phases[*b]));
            if let (Some(most), Some(least)) = (most, least) {
                for step in [8, 4] {
                    // From those who hardly wait to those who do.
                    let mut moved = programme.clone();
                    let give = step.min(moved.phases[least].seconds.saturating_sub(*GREEN.start()));
                    if most != least && give > 0 {
                        moved.phases[least].seconds -= give;
                        moved.phases[most].seconds += give;
                        ideas.push(Control::Signals(moved));
                    }
                }
                let mut longer = programme.clone();
                longer.phases[most].seconds += 6;
                ideas.push(Control::Signals(longer));
            }
            let cycle = programme.cycle();
            ideas.push(Control::Signals(programme.stretched(cycle * 3 / 4)));
            for shift in [cycle / 4, cycle / 2, cycle * 3 / 4] {
                let mut later = programme.clone();
                later.offset = (later.offset + shift) % cycle;
                ideas.push(Control::Signals(later));
            }
            for layout in Layout::ALL {
                let mut other = district.programme(junction, layout, cycle);
                other.offset = programme.offset;
                ideas.push(Control::Signals(other));
            }
        }
        Control::RightFirst => ideas.push(Control::Priority {
            major: main_road(network, junction),
            halt: false,
        }),
        Control::Priority { .. } => ideas.push(Control::RightFirst),
    }
    ideas
}

/// The main road's signals from one end to the other: the longest chain in which each comes
/// straight on from the one before, along the largest roads.
#[must_use]
pub fn arterial(district: &District, plan: &Plan) -> Vec<JunctionId> {
    let network = &district.network;
    let mut best: (Class, Vec<JunctionId>) = (Class::Cycleway, Vec::new());
    let all: Vec<_> = signals(district, plan)
        .into_iter()
        .flat_map(|(junction, _)| approaches(district, plan, junction))
        .collect();
    let class = |links: &[LinkId]| links.iter().map(|link| network.link(*link).class).max();
    for start in &all {
        let mut chain = vec![start.from, start.to];
        let mut worst = class(&start.links).unwrap_or(Class::Cycleway);
        let mut last = start;
        loop {
            // Straight on: the link after the junction follows the one before it.
            let from = last.links[last.links.len() - 1];
            let next = all
                .iter()
                .filter(|next| next.from == last.to && !chain.contains(&next.to))
                .filter(|next| {
                    network.onward[from].iter().flatten().any(|turn| {
                        let turn = &network.turns[*turn];
                        turn.to == next.links[0] && turn.way == Way::Through && !turn.cycles
                    })
                })
                .min_by_key(|next| (class(&next.links), next.to));
            let Some(next) = next else { break };
            worst = worst.max(class(&next.links).unwrap_or(worst));
            chain.push(next.to);
            last = next;
        }
        if (chain.len(), std::cmp::Reverse(worst)) > (best.1.len(), std::cmp::Reverse(best.0)) {
            best = (worst, chain);
        }
    }
    best.1
}

/// One cycle for all signals along the main road, each turning green as those the one before has
/// let go arrive. Both directions are tried, and the better one is kept.
fn wave(district: &Arc<District>, demand: &Arc<Demand>, goal: &Goal) -> Plan {
    let there = arterial(district, &Plan::default());
    let mut back = there.clone();
    back.reverse();
    let mut best = (
        Plan::default(),
        lost(&run(district, demand, Plan::default()).report),
    );
    for chain in [there, back] {
        let mut plan = Plan::default();
        for pair in chain.windows(2) {
            let approach = approaches(district, &plan, pair[1])
                .into_iter()
                .find(|approach| approach.from == pair[0]);
            let programme = approach.and_then(|approach| approach.matched(district, &plan));
            if let Some(programme) = programme
                && let Ok(next) = plan.with(district, &set(pair[1], programme))
                && next.cost(district) <= goal.budget
            {
                plan = next;
            }
        }
        let after = lost(&run(district, demand, plan.clone()).report);
        if after < best.1 {
            best = (plan, after);
        }
    }
    best.0
}
