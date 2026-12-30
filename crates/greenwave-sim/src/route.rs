//! The way somebody takes from one link to another.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::network::{Class, LinkId, Network};
use crate::vehicle::{DT, Kind};

/// Which links follow each other for each kind of vehicle, and what each costs, in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    /// By link, for cars and lorries, for bicycles and for buses.
    onward: [Vec<Vec<LinkId>>; 3],
}

/// Seconds a turn costs before anybody is in the way, for choosing between ways.
const TURN: f64 = 3.0;

/// Which of them a kind of vehicle goes by.
fn list(kind: Kind) -> usize {
    match kind {
        Kind::Car | Kind::Lorry => 0,
        Kind::Bicycle => 1,
        Kind::Bus => 2,
    }
}

impl Chart {
    #[must_use]
    pub fn new(network: &Network) -> Self {
        let mut onward = [(); 3].map(|()| vec![Vec::new(); network.links().len()]);
        for turn in &network.turns {
            for kind in [Kind::Car, Kind::Bicycle, Kind::Bus] {
                let next: &mut Vec<LinkId> = &mut onward[list(kind)][turn.from];
                if turn.takes(kind) && !next.contains(&turn.to) {
                    next.push(turn.to);
                }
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
        let onward = &self.onward[list(kind)];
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

    /// The links somebody can get to from `from` at all.
    #[must_use]
    pub fn reaches(&self, kind: Kind, from: LinkId) -> Vec<bool> {
        let onward = &self.onward[list(kind)];
        let mut seen = vec![false; onward.len()];
        let mut open = vec![from];
        seen[from] = true;
        while let Some(link) = open.pop() {
            for next in &onward[link] {
                if !std::mem::replace(&mut seen[*next], true) {
                    open.push(*next);
                }
            }
        }
        seen
    }

    /// The cheapest ways from `from` to everywhere: the links in the order they are reached, and
    /// the link before each.
    #[must_use]
    pub fn tree(&self, kind: Kind, from: LinkId, cost: &[f64]) -> (Vec<LinkId>, Vec<LinkId>) {
        let onward = &self.onward[list(kind)];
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

/// Seconds `kind` needs for a link nobody else is on, at this limit, its bends included.
#[must_use]
pub fn empty(network: &Network, kind: Kind, link: LinkId, limit: f64) -> f64 {
    let most = limit.min(kind.fastest()).max(1.0);
    let bends: f64 = network.bends[link]
        .iter()
        .map(|bend| {
            let slow = kind.round(bend.radius);
            if slow >= most {
                return 0.0;
            }
            let change = 1.0 / kind.ease() + 1.0 / kind.pull((slow + most) / 2.0);
            (most - slow).powi(2) / (2.0 * most) * change
                + (bend.end - bend.begin) * (1.0 / slow - 1.0 / most)
        })
        .sum();
    network.link(link).length / most + bends
}

/// Nobody is faster than this between two places along a way.
struct Cap {
    begin: f64,
    end: f64,
    most: f64,
}

/// So near to the place where it halts a bus stands.
pub const HALTS: f64 = 0.8;

/// A way with nobody else on it and every light green.
pub struct Alone {
    kind: Kind,
    caps: Vec<Cap>,
    /// Metres from the beginning to each link of the way.
    begins: Vec<f64>,
    long: f64,
}

impl Alone {
    /// `limit` tells each link's, in metres a second.
    #[must_use]
    pub fn new(
        network: &Network,
        kind: Kind,
        way: &[LinkId],
        limit: impl Fn(LinkId) -> f64,
    ) -> Self {
        let mut caps = Vec::new();
        let mut begins = Vec::new();
        let mut run = 0.0;
        for (index, id) in way.iter().enumerate() {
            let link = network.link(*id);
            let most = limit(*id).min(kind.fastest()).max(1.0);
            begins.push(run);
            caps.push(Cap {
                begin: run,
                end: run + link.length,
                most,
            });
            caps.extend(network.bends[*id].iter().map(|bend| Cap {
                begin: run + bend.begin,
                end: run + bend.end + kind.length(),
                most: kind.round(bend.radius),
            }));
            run += link.length;
            let turn = way.get(index + 1).and_then(|next| {
                let turns = network.onward[*id].iter().flatten();
                turns
                    .map(|turn| &network.turns[*turn])
                    .find(|turn| turn.to == *next && turn.takes(kind))
            });
            if let Some(turn) = turn {
                caps.push(Cap {
                    begin: run,
                    end: run + turn.length + kind.length(),
                    most: kind.round(turn.radius).min(limit(turn.to)),
                });
                run += turn.length;
            }
        }
        caps.sort_by(|a, b| a.begin.total_cmp(&b.begin));
        Self {
            kind,
            caps,
            begins,
            long: run,
        }
    }

    /// Metres from the beginning of the first link to the end of the last.
    #[must_use]
    pub fn long(&self) -> f64 {
        self.long
    }

    /// Metres from there to where the link at `leg` of the way begins.
    #[must_use]
    pub fn begins(&self, leg: usize) -> f64 {
        self.begins[leg]
    }

    /// Seconds from `begin` to `end`, both in metres along the way, setting out at `speed`.
    #[must_use]
    pub fn seconds(&self, begin: f64, end: f64, speed: f64) -> f64 {
        self.drives(begin, end, speed, false)
    }

    /// The same if one stands still in the end.
    #[must_use]
    pub fn halts(&self, begin: f64, end: f64, speed: f64) -> f64 {
        self.drives(begin, end - HALTS, speed, true)
    }

    fn drives(&self, begin: f64, end: f64, speed: f64, halts: bool) -> f64 {
        let (mut at, mut speed, mut ticks) = (begin, speed, 0_u32);
        while at < end && ticks < 20_000 {
            let mut most = speed + self.kind.pull(speed) * DT;
            let sight = speed * speed / (2.0 * self.kind.ease()) + 2.0 * speed;
            for cap in &self.caps {
                if cap.begin > at + sight {
                    break;
                }
                if at < cap.begin {
                    most = most.min(self.kind.slows(speed, cap.begin - at, cap.most));
                } else if at < cap.end {
                    most = most.min(cap.most.max(speed - self.kind.need() * DT));
                }
            }
            if halts {
                most = most.min(self.kind.slows(speed, end + HALTS - at, 0.0));
            }
            speed = most;
            at += speed * DT;
            ticks += 1;
        }
        f64::from(ticks) * DT - (at - end).max(0.0) / speed.max(0.5)
    }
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
