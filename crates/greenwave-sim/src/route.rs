//! The way somebody takes from one link to another.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::network::{Class, LinkId, Network};
use crate::vehicle::Kind;

/// Which links follow each other for cars and for bicycles, and what each costs, in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    /// By link, for cars and lorries and for bicycles.
    onward: [Vec<Vec<LinkId>>; 2],
}

/// Seconds a turn costs before anybody is in the way, for choosing between ways.
const TURN: f64 = 3.0;

impl Chart {
    #[must_use]
    pub fn new(network: &Network) -> Self {
        let mut onward = [(); 2].map(|()| vec![Vec::new(); network.links().len()]);
        for turn in &network.turns {
            let next: &mut Vec<LinkId> = &mut onward[usize::from(turn.cycles)][turn.from];
            if !next.contains(&turn.to) {
                next.push(turn.to);
            }
        }
        for next in onward.iter_mut().flatten() {
            next.sort_unstable();
        }
        Self { onward }
    }

    /// The cheapest way from the link `from` to the link `to`, both included, and its cost.
    #[must_use]
    pub fn way(
        &self,
        kind: Kind,
        from: LinkId,
        to: LinkId,
        cost: &[f64],
    ) -> Option<(Vec<LinkId>, f64)> {
        let onward = &self.onward[usize::from(kind.is_bicycle())];
        // Whole milliseconds, so that sums do not depend on their order.
        let price = |link: LinkId| ((cost[link] + TURN) * 1000.0) as u64;
        let mut best = vec![u64::MAX; onward.len()];
        let mut before = vec![usize::MAX; onward.len()];
        let mut open = BinaryHeap::from([Reverse((0, from))]);
        best[from] = 0;
        while let Some(Reverse((spent, link))) = open.pop() {
            if link == to {
                let mut way = vec![to];
                let mut at = to;
                while at != from {
                    at = before[at];
                    way.push(at);
                }
                way.reverse();
                return Some((way, spent as f64 / 1000.0));
            }
            if spent > best[link] {
                continue;
            }
            for &next in &onward[link] {
                let sum = spent + price(next);
                if sum < best[next] {
                    best[next] = sum;
                    before[next] = link;
                    open.push(Reverse((sum, next)));
                }
            }
        }
        None
    }

    /// The cheapest ways from `from` to everywhere: the links in the order they are reached, and
    /// the link before each.
    #[must_use]
    pub fn tree(&self, kind: Kind, from: LinkId, cost: &[f64]) -> (Vec<LinkId>, Vec<LinkId>) {
        let onward = &self.onward[usize::from(kind.is_bicycle())];
        let price = |link: LinkId| ((cost[link] + TURN) * 1000.0) as u64;
        let mut best = vec![u64::MAX; onward.len()];
        let mut before = vec![usize::MAX; onward.len()];
        let mut order = Vec::new();
        let mut open = BinaryHeap::from([Reverse((0, from))]);
        best[from] = 0;
        while let Some(Reverse((spent, link))) = open.pop() {
            if spent > best[link] {
                continue;
            }
            order.push(link);
            for &next in &onward[link] {
                let sum = spent + price(next);
                if sum < best[next] {
                    best[next] = sum;
                    before[next] = link;
                    open.push(Reverse((sum, next)));
                }
            }
        }
        (order, before)
    }
}

/// Seconds `kind` needs for a link nobody else is on, at this limit.
#[must_use]
pub fn empty(network: &Network, kind: Kind, link: LinkId, limit: f64) -> f64 {
    network.link(link).length / limit.min(kind.fastest()).max(1.0)
}

/// How much longer a road feels on a bicycle than it is: people on bicycles go round roads where
/// cars are fast and there is no lane for them.
#[must_use]
pub fn unease(network: &Network, link: LinkId, limit: f64) -> f64 {
    let road = network.link(link);
    let has_own = road
        .cycle_lane()
        .is_some_and(|lane| road.lanes[lane].of != crate::network::Use::Traffic);
    if has_own || road.class == Class::Cycleway || limit < 8.5 {
        1.0
    } else if limit < 11.5 {
        1.25
    } else if limit < 14.0 {
        1.6
    } else {
        2.6
    }
}

/// Seconds lost by setting out from standing.
pub const START: f64 = 3.0;
