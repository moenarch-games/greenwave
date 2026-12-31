//! Roads: carriageway, kerb and pavement, what is painted on them, and the posts beside them.

use std::collections::BTreeSet;

use glam::{DVec2, Vec3};
use greenwave_sim::foot::{Crossing, Guard};
use greenwave_sim::geometry::{cut, length, side};
use greenwave_sim::network::Control;
use greenwave_sim::network::{Class, Junction, Link, LinkId, Network, Sign, Use, Way};
use greenwave_sim::plan::{District, LIMITS, Plan};
use greenwave_sim::scenery::Item;

use super::ground::{Planted, Taken, at_road};
use super::mold::Mold;
use crate::kit::Kit;
use crate::ui::rgb;

/// How high things lie over the ground, one over the other. Every road's pavement lies under every
/// road's kerb and that under every carriageway, so that crossing roads grow together.
const PAVEMENT_UP: f32 = 0.160;
const KERB_UP: f32 = 0.178;
pub const ROAD_UP: f32 = 0.196;
const CYCLE_UP: f32 = 0.210;
const PAINT_UP: f32 = 0.226;
const QUEUE_UP: f32 = 0.250;
pub const LIGHT_UP: f32 = 0.285;

const PAINT: u32 = 0xe9e7df;
const KERB: f64 = 0.28;

/// The meshes of a part of the roads.
#[derive(Default)]
pub struct Roads {
    pub asphalt: Mold,
    pub paving: Mold,
    pub setts: Mold,
    /// Kerbs, and what is painted on the road.
    pub plain: Mold,
    pub paint: Mold,
}

/// The colour of a carriageway.
fn tarmac(class: Class) -> Vec3 {
    rgb(match class {
        Class::Motorway | Class::Trunk => 0x7d8082,
        Class::Primary | Class::Secondary => 0x70757a,
        Class::Tertiary => 0x777b7e,
        _ => 0x84878a,
    })
}

/// How wide the pavement is on the right of a link.
fn pavement(link: &Link) -> f64 {
    match link.class {
        Class::Motorway | Class::Trunk | Class::Cycleway | Class::Quiet => 0.0,
        Class::Primary | Class::Secondary => 2.8,
        _ => 2.2,
    }
}

/// Whether others come towards those who drive here, on the same road.
fn is_two_way(network: &Network, link: &Link) -> bool {
    let back = link.opposite.map(|back| network.link(back));
    back.is_some_and(Link::is_open)
}

/// From where to where the lanes of a link lie to the right of its path, `metres` from its beginning.
fn edges(link: &Link, metres: f64) -> [f64; 2] {
    let lanes = (0..link.lanes.len()).filter(|lane| link.begins(*lane) <= metres + 0.01);
    let found = lanes
        .map(|lane| link.across(lane, metres))
        .map(|(middle, wide)| [middle - wide / 2.0, middle + wide / 2.0])
        .reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])]);
    found.unwrap_or_default()
}

/// The same for the whole road, whichever way its lanes run.
fn whole(network: &Network, link: &Link, metres: f64) -> [f64; 2] {
    let [left, right] = edges(link, metres);
    let back = link.opposite.map(|back| network.link(back));
    match back.filter(|back| back.is_open()) {
        Some(back) => [-edges(back, back.length - metres)[1], right],
        None => [left, right],
    }
}

/// Lays a strip along a part of a link, from left to right of its path as `across` tells for every
/// place on it.
fn lay(
    mold: &mut Mold,
    link: &Link,
    [from, to]: [f64; 2],
    across: impl Fn(f64) -> [f64; 2],
    [up, repeat]: [f64; 2],
    color: Vec3,
) {
    let up = up as f32;
    if to - from < 0.05 {
        return;
    }
    if link.pinched.iter().all(Option::is_none) {
        let sides = across((from + to) / 2.0);
        mold.band(&cut(&link.path, from, to), sides, up, repeat, color);
        return;
    }
    // Where the road widens before a junction its edges run askew.
    let count = ((to - from) / 3.0).ceil() as usize;
    let mut last: Option<[DVec2; 2]> = None;
    for index in 0..=count {
        let metres = from + (to - from) * index as f64 / count as f64;
        let (at, ahead) = greenwave_sim::geometry::along(&link.path, metres);
        let now = across(metres).map(|aside| at + side(ahead) * aside);
        if let Some(before) = last.replace(now) {
            mold.sheet(
                &[before[1], now[1], now[0], before[0]],
                &[],
                up,
                repeat,
                |_| color,
            );
        }
    }
}

/// Paves a link and paints its lanes. `found` is the network as it was before the player marked its
/// lanes anew: what was road then is road still.
pub fn link(kit: &Kit, roads: &mut Roads, network: &Network, found: &Network, id: LinkId) {
    let link = network.link(id);
    let old = found.link(id);
    let is_shared = is_two_way(network, link);
    // The other direction of a one-way street is drawn with it; a road that is closed is a road.
    if !link.is_open() && (is_shared || !old.is_open()) {
        return;
    }
    let is_shared = is_shared || (!link.is_open() && is_two_way(found, old));
    let long = length(&link.path);
    let all = [0.0, long];
    let paved = |at: f64| {
        let [mut left, mut right] = edges(link, at);
        if old.is_open() {
            let [old_left, old_right] = edges(old, at);
            (left, right) = (left.min(old_left), right.max(old_right));
        }
        if is_shared {
            // Over the middle, so that no seam shows.
            left = left.min(0.0) - 0.05;
        } else if is_two_way(found, old) {
            left = left.min(whole(found, old, at)[0]);
        }
        [left, right]
    };
    let wider = |more: f64| {
        move |at: f64| {
            let [left, right] = paved(at);
            [if is_shared { left } else { left - more }, right + more]
        }
    };
    let tar = kit.asphalt.repeat;
    let road_up = f64::from(ROAD_UP);
    let beside = pavement(link);
    if link.class == Class::Cycleway {
        let red = rgb(0xb07a68);
        lay(
            &mut roads.asphalt,
            link,
            all,
            wider(0.1),
            [road_up - 0.006, tar],
            red,
        );
        return;
    }
    if link.class == Class::Quiet {
        // Everybody shares it, from house to house.
        let up = [road_up - 0.003, kit.setts.repeat];
        lay(&mut roads.setts, link, all, wider(1.2), up, rgb(0xb9ada0));
        return;
    }
    let kerb_up = f64::from(KERB_UP);
    if beside > 0.0 {
        let up = [f64::from(PAVEMENT_UP), kit.paving.repeat];
        lay(
            &mut roads.paving,
            link,
            all,
            wider(KERB + beside),
            up,
            rgb(0xbdb8ae),
        );
        lay(
            &mut roads.plain,
            link,
            all,
            wider(KERB),
            [kerb_up, 1.0],
            rgb(0xb4b1a9),
        );
    } else {
        // A hard shoulder.
        lay(
            &mut roads.asphalt,
            link,
            all,
            wider(1.4),
            [kerb_up, tar],
            rgb(0x8f908e),
        );
    }
    lay(
        &mut roads.asphalt,
        link,
        all,
        paved,
        [road_up, tar],
        tarmac(link.class),
    );
    lanes(roads, network, link, id, tar);
}

/// What is painted on a link.
fn lanes(roads: &mut Roads, network: &Network, link: &Link, id: LinkId, tar: f64) {
    let long = length(&link.path);
    let paint = rgb(PAINT);
    let up = [f64::from(PAINT_UP), 1.0];
    let is_shared = is_two_way(network, link);
    for (index, lane) in link.lanes.iter().enumerate() {
        let from = link.begins(index).min(long);
        if lane.of == Use::Bicycles {
            let across = |at: f64| {
                let (middle, wide) = link.across(index, at);
                [middle - wide / 2.0 + 0.12, middle + wide / 2.0]
            };
            let red = rgb(0xb5705c);
            lay(
                &mut roads.asphalt,
                link,
                [from, long],
                across,
                [f64::from(CYCLE_UP), tar],
                red,
            );
        }
        // To the lane on its right.
        if index > 0 {
            let line = |half: f64| {
                move |at: f64| {
                    let (middle, wide) = link.across(index, at);
                    let line = middle + wide / 2.0;
                    [line - half, line + half]
                }
            };
            if lane.short.is_some() {
                lay(&mut roads.paint, link, [from, long], line(0.09), up, paint);
            } else if lane.of != link.lanes[index - 1].of {
                lay(&mut roads.paint, link, [0.0, long], line(0.09), up, paint);
            } else {
                // Whoever stands before the line stays in his lane.
                let free = (long - 28.0).max(long * 0.4);
                let mut at = 2.5;
                while at + 3.0 <= free {
                    lay(
                        &mut roads.paint,
                        link,
                        [at, at + 3.0],
                        line(0.07),
                        up,
                        paint,
                    );
                    at += 8.0;
                }
                lay(&mut roads.paint, link, [free, long], line(0.07), up, paint);
            }
        }
        if lane.of == Use::Buses {
            let mut at = 14.0;
            while at + 10.0 < long {
                let (at_, to) = link.place(index, at / long * link.length);
                bus(&mut roads.paint, at_, to, paint);
                at += 70.0;
            }
        }
        if let Some(arrows) = lane.arrows {
            for back in [9.0, 34.0] {
                if link.length > back + 12.0 && link.length - back > link.begins(index) + 4.0 {
                    let (at, to) = link.place(index, link.length - back);
                    let ways = [arrows.left, arrows.through, arrows.right];
                    arrow(&mut roads.paint, at, to, ways, paint);
                }
            }
        }
    }
    if is_shared && link.class <= Class::Tertiary {
        // Where the two directions meet, or a line of each where they do not.
        let is_first = link.opposite.is_some_and(|other| other > id);
        let gap = edges(link, long / 2.0)[0];
        let is_askew = link.pinched.iter().any(Option::is_some);
        if is_first || gap > 0.3 || is_askew {
            let middle = |at: f64| {
                let left = edges(link, at)[0];
                let left = if gap.abs() > 0.05 || is_askew {
                    left
                } else {
                    0.0
                };
                [left - 0.08, left + 0.08]
            };
            // Solid near a junction, and all along a large road.
            let near = if link.class <= Class::Secondary || is_askew {
                long / 2.0
            } else {
                22.0_f64.min(long / 3.0)
            };
            lay(&mut roads.paint, link, [0.0, near], middle, up, paint);
            lay(
                &mut roads.paint,
                link,
                [long - near, long],
                middle,
                up,
                paint,
            );
            let mut at = near + 3.0;
            while at + 3.0 < long - near {
                lay(&mut roads.paint, link, [at, at + 3.0], middle, up, paint);
                at += 9.0;
            }
        }
    }
    if link.class <= Class::Trunk {
        for hand in [0, 1] {
            if is_shared && hand == 0 {
                continue;
            }
            let line = |at: f64| {
                let edge = edges(link, at)[hand] + if hand == 0 { 0.15 } else { -0.15 };
                [edge - 0.08, edge + 0.08]
            };
            lay(&mut roads.paint, link, [0.0, long], line, up, paint);
        }
    }
}

/// What lies over a link, or over one of its lanes, to colour it; `more` metres of the pavement too.
pub fn over(network: &Network, link: &Link, lane: Option<usize>, more: f64) -> Mold {
    let mut mold = Mold::default();
    let long = length(&link.path);
    let from = lane.map_or(0.0, |lane| link.begins(lane).min(long));
    let is_shared = is_two_way(network, link);
    let across = |at: f64| {
        let all = edges(link, at);
        let [left, right] = lane.map_or(all, |lane| {
            let (middle, wide) = link.across(lane, at);
            [middle - wide / 2.0, middle + wide / 2.0]
        });
        // Only the outermost lanes have the pavement beside them.
        let is_left = !is_shared && left - all[0] < 0.1;
        let is_right = all[1] - right < 0.1;
        [
            left - if is_left { more } else { 0.0 },
            right + if is_right { more } else { 0.0 },
        ]
    };
    let up = [f64::from(QUEUE_UP), 1.0];
    lay(&mut mold, link, [from, long], across, up, Vec3::ONE);
    mold
}

/// The word BUS across a lane, as those read it who drive there.
fn bus(mold: &mut Mold, at: DVec2, to: DVec2, color: Vec3) {
    const HIGH: f64 = 2.4;
    const WIDE: f64 = 0.52;
    // The strokes of a letter from corner to corner, across and up.
    const B: &[[f64; 4]] = &[
        [0.0, 0.0, 0.0, 1.0],
        [0.0, 1.0, 0.8, 1.0],
        [0.8, 1.0, 0.8, 0.5],
        [0.0, 0.5, 1.0, 0.5],
        [1.0, 0.5, 1.0, 0.0],
        [1.0, 0.0, 0.0, 0.0],
    ];
    const U: &[[f64; 4]] = &[
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [1.0, 0.0, 1.0, 1.0],
    ];
    const S: &[[f64; 4]] = &[
        [0.0, 0.0, 1.0, 0.0],
        [1.0, 0.0, 1.0, 0.5],
        [1.0, 0.5, 0.0, 0.5],
        [0.0, 0.5, 0.0, 1.0],
        [0.0, 1.0, 1.0, 1.0],
    ];
    let out = side(to);
    for (letter, first) in [B, U, S].into_iter().zip([-1.16, -0.26, 0.64]) {
        for [x, y, x2, y2] in letter {
            let place = |x: f64, y: f64| at + out * (first + x * WIDE) + to * (y * HIGH);
            // What lies along the road is seen shortened, so strokes across it are thicker.
            let half = if y == y2 { 0.13 } else { 0.06 };
            let path = [place(*x, *y), place(*x2, *y2)];
            mold.band(&path, [-half, half], PAINT_UP, 1.0, color);
        }
    }
}

/// An arrow of five metres that leads to the ways it names: left, through and right.
fn arrow(mold: &mut Mold, at: DVec2, to: DVec2, ways: [bool; 3], color: Vec3) {
    let out = side(to);
    let place = |ahead: f64, aside: f64| at + to * ahead + out * aside;
    let mut strip = |a: (f64, f64), b: (f64, f64), half: f64| {
        mold.band(
            &[place(a.0, a.1), place(b.0, b.1)],
            [-half, half],
            PAINT_UP,
            1.0,
            color,
        );
    };
    strip((-2.6, 0.0), (if ways[1] { 1.4 } else { 0.55 }, 0.0), 0.08);
    let mut heads = Vec::new();
    if ways[1] {
        heads.push([(1.4, 0.32), (1.4, -0.32), (2.8, 0.0)]);
    }
    for (hand, wanted) in [(-1.0, ways[0]), (1.0, ways[2])] {
        if wanted {
            strip((0.0, 0.0), (0.6, 0.45 * hand), 0.08);
            heads.push([
                (0.05, 0.62 * hand),
                (1.15, 0.38 * hand),
                (0.95, 1.15 * hand),
            ]);
        }
    }
    for head in heads {
        let ring = head.map(|(ahead, aside)| place(ahead, aside));
        mold.sheet(
            &super::mold::counter_clockwise(&ring),
            &[],
            PAINT_UP,
            1.0,
            |_| color,
        );
    }
}

/// Fills a junction between the ends of its roads.
pub fn junction(kit: &Kit, roads: &mut Roads, network: &Network, one: &Junction) {
    let links = || {
        one.arriving
            .iter()
            .chain(&one.leaving)
            .map(|id| network.link(*id))
    };
    let Some(class) = links().map(|link| link.class).min() else {
        return;
    };
    let wide = |more: &dyn Fn(&Link) -> f64| filled(network, one, more);
    if class == Class::Cycleway {
        return;
    }
    if class == Class::Quiet {
        if let Some(ring) = wide(&|_| 1.2) {
            roads
                .setts
                .sheet(&ring, &[], ROAD_UP - 0.003, kit.setts.repeat, |_| {
                    rgb(0xb9ada0)
                });
        }
    } else {
        if let Some(ring) = wide(&|link| {
            if pavement(link) > 0.0 {
                KERB + pavement(link)
            } else {
                0.0
            }
        }) {
            roads
                .paving
                .sheet(&ring, &[], PAVEMENT_UP, kit.paving.repeat, |_| {
                    rgb(0xbdb8ae)
                });
        }
        if let Some(ring) = wide(&|link| if pavement(link) > 0.0 { KERB } else { 0.0 }) {
            roads
                .plain
                .sheet(&ring, &[], KERB_UP, 1.0, |_| rgb(0xb4b1a9));
        }
        if let Some(ring) = wide(&|_| 0.0) {
            roads
                .asphalt
                .sheet(&ring, &[], ROAD_UP, kit.asphalt.repeat, |_| tarmac(class));
        }
    }
    // Where bicycles have a way of their own over it.
    for turn in &one.turns {
        let turn = &network.turns[*turn];
        let half = if turn.cycles { 0.75 } else { 1.75 };
        if !turn.cycles {
            roads.asphalt.band(
                &turn.path,
                [-half, half],
                ROAD_UP,
                kit.asphalt.repeat,
                tarmac(class),
            );
        } else if class <= Class::Tertiary && turn.way == Way::Through {
            let color = rgb(0xa9705f);
            roads
                .asphalt
                .dashes(&turn.path, [-half, half], CYCLE_UP, [0.5, 0.9], color);
        } else {
            roads.asphalt.band(
                &turn.path,
                [-half - 0.2, half + 0.2],
                ROAD_UP,
                kit.asphalt.repeat,
                tarmac(class),
            );
        }
    }
}

/// The outline of a junction between the ends of its roads, each `more` metres wider to its outside.
pub fn filled(
    network: &Network,
    one: &Junction,
    more: &dyn Fn(&Link) -> f64,
) -> Option<Vec<DVec2>> {
    let mut corners = Vec::new();
    let mut end = |link: &Link, is_end: bool| {
        let path = &link.path;
        let (at, to) = if is_end {
            (
                path[path.len() - 1],
                greenwave_sim::geometry::heading(path, true),
            )
        } else {
            (path[0], greenwave_sim::geometry::heading(path, false))
        };
        let [left, right] = edges(link, if is_end { link.length } else { 0.0 });
        let more = more(link);
        let left = if is_two_way(network, link) {
            left
        } else {
            left - more
        };
        corners.extend([left, right + more].map(|aside| at + side(to) * aside));
    };
    for id in &one.arriving {
        end(network.link(*id), true);
    }
    for id in &one.leaving {
        end(network.link(*id), false);
    }
    let ring = hull(corners);
    // Roads that only meet in name lie end to end.
    (ring.len() > 2).then_some(ring)
}

/// The convex outline around some points, counter-clockwise.
fn hull(mut points: Vec<DVec2>) -> Vec<DVec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup_by(|a, b| a.distance(*b) < 0.05);
    let half = |points: &mut dyn Iterator<Item = &DVec2>| {
        let mut ring: Vec<DVec2> = Vec::new();
        for at in points {
            while let [.., a, b] = ring[..]
                && (b - a).perp_dot(*at - b) <= 1e-9
            {
                ring.pop();
            }
            ring.push(*at);
        }
        ring.pop();
        ring
    };
    let mut ring = half(&mut points.iter());
    ring.extend(half(&mut points.iter().rev()));
    ring
}

/// Stripes and lines where people walk over a road, and a sign beside the stripes: where the map has
/// them, and where the game knows of a crossing the map does not draw.
pub fn crossings(roads: &mut Roads, network: &Network) -> Vec<Planted> {
    let mut signs = Vec::new();
    let mut done: Vec<DVec2> = Vec::new();
    for thing in &network.plain.scenery.things {
        let has_stripes = match thing.item {
            Item::Stripes => true,
            Item::Crossing => false,
            _ => continue,
        };
        let Some((id, along, _)) = at_road(network, thing.at, 5.0) else {
            continue;
        };
        // Stripes the player had taken away are gone.
        let near = network.paths.on[id].iter().find(|crossing| {
            let halves = &network.paths.crossings[**crossing].halves;
            let half = halves.iter().find(|half| half.link == id);
            half.is_some_and(|half| (half.at - along).abs() < 7.0)
        });
        let has_stripes = has_stripes
            && near.is_none_or(|one| network.paths.crossings[*one].guard == Guard::Zebra);
        if network.link(id).length < 9.0 || done.iter().any(|at| at.distance(thing.at) < 7.0) {
            continue;
        }
        done.push(thing.at);
        signs.extend(crossing(roads, network, id, along, has_stripes));
    }
    for one in &network.paths.crossings {
        island(roads, network, one);
        let has_signals = one
            .junction
            .is_some_and(|at| network.plain.signals.contains(&at));
        let has_stripes = match one.guard {
            Guard::Zebra => !has_signals,
            Guard::Button => false,
            Guard::Gap if has_signals => false,
            Guard::Gap => continue,
        };
        let Some(half) = one.halves.first().filter(|_| !one.is_free) else {
            continue;
        };
        let link = network.link(half.link);
        let (at, _) = link.place(0, half.at);
        if link.length < 9.0 || done.iter().any(|other| other.distance(at) < 9.0) {
            continue;
        }
        done.push(at);
        let along = half.at * length(&link.path) / link.length.max(0.1);
        signs.extend(crossing(roads, network, half.link, along, has_stripes));
    }
    signs
}

/// Two low blocks in the middle of a road, between which people wait for the other half.
fn island(roads: &mut Roads, network: &Network, one: &Crossing) {
    let Some(half) = one.halves.first() else {
        return;
    };
    if !one.island || one.is_free || one.halves.len() < 2 || one.guard == Guard::Button {
        return;
    }
    let link = network.link(half.link);
    let part = length(&link.path) / link.length.max(0.1);
    let (at, to) = greenwave_sim::geometry::along(&link.path, half.at * part);
    let middle = at + side(to) * edges(link, half.at)[0];
    for ahead in [-2.1, 2.1] {
        let up = [ROAD_UP, ROAD_UP + 0.16];
        roads
            .plain
            .block(middle + to * ahead, to, 1.6, 1.1, up, rgb(0xc9c6bd));
    }
}

/// One crossing painted `along` a link, and the signs beside it.
fn crossing(
    roads: &mut Roads,
    network: &Network,
    id: LinkId,
    along: f64,
    has_stripes: bool,
) -> Vec<Planted> {
    let link = network.link(id);
    let along = along.clamp(2.5, length(&link.path) - 2.5);
    let (at, to) = greenwave_sim::geometry::along(&link.path, along);
    let out = side(to);
    let [left, right] = whole(network, link, along);
    let paint = rgb(PAINT);
    if !has_stripes {
        for ahead in [-1.7, 1.7] {
            let line = [at + to * ahead + out * left, at + to * ahead + out * right];
            roads
                .paint
                .dashes(&line, [-0.07, 0.07], PAINT_UP + 0.004, [0.5, 0.5], paint);
        }
        return Vec::new();
    }
    let count = ((right - left) / 1.0).floor().max(1.0);
    let first = (left + right) / 2.0 - (count - 1.0) / 2.0;
    for index in 0..count as usize {
        let at = at + out * (first + index as f64);
        roads.paint.band(
            &[at - to * 1.6, at + to * 1.6],
            [-0.26, 0.26],
            PAINT_UP + 0.004,
            1.0,
            paint,
        );
    }
    let signs = [(right + 0.9, -to), (left - 0.9, to)].map(|(aside, to)| Planted {
        name: "sign.crossing",
        at: at - to * -2.0 + out * aside,
        to,
        scale: 1.25,
        tint: Vec3::ONE,
    });
    signs.into()
}

/// Lamps along the streets, and what else the map has beside them.
pub fn furniture(network: &Network, taken: &mut Taken) -> Vec<Planted> {
    let mut found = Vec::new();
    for (id, link) in network.links().iter().enumerate() {
        if !(Class::Primary..=Class::Quiet).contains(&link.class)
            || link.length < 14.0
            || !link.is_open()
        {
            continue;
        }
        let long = length(&link.path);
        let is_second = link.opposite.is_some_and(|other| other < id);
        let step = if link.class <= Class::Secondary {
            36.0
        } else {
            44.0
        };
        // Those of the two sides stand by turns.
        let mut along = if is_second { step } else { step / 2.0 };
        while along < long - 6.0 {
            let (at, to) = greenwave_sim::geometry::along(&link.path, along);
            let aside = edges(link, along)[1] + if pavement(link) > 0.0 { 0.75 } else { 1.0 };
            let at = at + side(to) * aside;
            let is_small = link.class >= Class::Street;
            found.push(Planted {
                name: if link.class == Class::Quiet {
                    "lamp.path"
                } else {
                    "lamp.street"
                },
                at,
                to: -side(to),
                scale: if is_small { 0.85 } else { 1.0 },
                tint: Vec3::ONE,
            });
            along += step;
        }
    }
    for thing in &network.plain.scenery.things {
        let (name, scale) = match thing.item {
            Item::Bench => ("bench", 1.0),
            Item::Bin => ("bin", 1.0),
            Item::Bollard => ("bollard", 1.0),
            Item::CycleStand => ("cycle-stand", 1.0),
            Item::BusStop => ("sign.bus-stop", 1.35),
            _ => continue,
        };
        let road = at_road(network, thing.at, 40.0);
        let to = road.map_or(DVec2::X, |(id, along, _)| {
            let near = greenwave_sim::geometry::along(&network.link(id).path, along).0;
            (near - thing.at).normalize_or(DVec2::X)
        });
        let mut at = thing.at;
        if thing.item == Item::BusStop
            && let Some((id, along, apart)) = road
        {
            // Some are noted on the road itself: beside it, then, and seen by those who come.
            let link = network.link(id);
            let (middle, ahead) = greenwave_sim::geometry::along(&link.path, along);
            let out = side(ahead);
            let hand = if (thing.at - middle).dot(out) >= 0.0 {
                1.0
            } else {
                -1.0
            };
            let edge = if hand > 0.0 {
                edges(link, along)[1]
            } else {
                -whole(network, link, along)[0]
            };
            if apart < edge + 0.8 {
                at = middle + out * hand * (edge + 0.9);
            }
            let to = -ahead * hand;
            found.push(Planted {
                name,
                at,
                to,
                scale,
                tint: Vec3::ONE,
            });
            let roof = at + out * hand * 1.9 + ahead * 3.2;
            if taken.is_free(roof, 0.5) || link.class <= Class::Tertiary {
                found.push(Planted {
                    name: "shelter",
                    at: roof,
                    to: -out * hand,
                    scale: 1.0,
                    tint: Vec3::ONE,
                });
                taken.take(roof, 2.5);
            }
            continue;
        }
        found.push(Planted {
            name,
            at,
            to,
            scale,
            tint: Vec3::ONE,
        });
    }
    found
}

/// Where a link's signal stands: beside the line, looking at those who come.
pub fn post(link: &Link) -> (DVec2, DVec2) {
    let long = length(&link.path);
    let (at, to) = greenwave_sim::geometry::along(&link.path, long - 0.4);
    (at + side(to) * (edges(link, link.length)[1] + 0.85), -to)
}

/// Where something stands on the right of a link, `along` it, and faces those who come.
pub fn beside(link: &Link, along: f64) -> (DVec2, DVec2) {
    let along = along.clamp(0.0, link.length);
    let part = length(&link.path) / link.length.max(0.1);
    let (at, to) = greenwave_sim::geometry::along(&link.path, along * part);
    (at + side(to) * (edges(link, along)[1] + 0.85), -to)
}

/// The signs that go with a plan: who goes first, and how fast.
pub fn signs(network: &Network, district: &District, plan: &Plan) -> Vec<Planted> {
    let mut found = Vec::new();
    let mut put = |link: &Link, along: f64, name: &'static str| {
        let (at, to) = greenwave_sim::geometry::along(&link.path, along);
        let at = at + side(to) * (edges(link, along)[1] + 0.9);
        found.push(Planted {
            name,
            at,
            to: -to,
            scale: 1.35,
            tint: Vec3::ONE,
        });
    };
    let mut before: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); network.links().len()];
    for (id, onward) in network.plain.onward.iter().enumerate() {
        for next in onward {
            // Whoever turns round has seen it.
            if network.link(id).opposite != Some(*next) && network.link(id).for_cars() {
                before[*next].insert(plan.limit(district, id));
            }
        }
    }
    for (id, link) in network.links().iter().enumerate() {
        if !link.for_cars() || link.length < 10.0 {
            continue;
        }
        let long = length(&link.path);
        if !district.is_managed(link.to) {
            continue;
        }
        let name = match plan.control(district, link.to) {
            Control::Priority { major, halt } => {
                if major.contains(&id) {
                    Some("sign.priority")
                } else if *halt || link.sign == Some(Sign::Stop) {
                    Some("sign.stop")
                } else {
                    Some("sign.give-way")
                }
            }
            Control::RightFirst | Control::Signals(_) => None,
        };
        if let Some(name) = name {
            put(link, long - 3.0_f64.min(long / 3.0), name);
        }
    }
    for (id, link) in network.links().iter().enumerate() {
        let limit = plan.limit(district, id);
        let is_new = before[id].iter().any(|other| *other != limit) || before[id].is_empty();
        if link.for_cars()
            && link.length > 30.0
            && link.class < Class::Quiet
            && is_new
            && !link.ring
            && let Some(name) = limit_sign(limit)
        {
            put(link, 9.0, name);
        }
    }
    found
}

const LIMIT_SIGNS: [&str; 9] = [
    "sign.limit-20",
    "sign.limit-30",
    "sign.limit-40",
    "sign.limit-50",
    "sign.limit-60",
    "sign.limit-70",
    "sign.limit-80",
    "sign.limit-100",
    "sign.limit-120",
];

fn limit_sign(limit: u32) -> Option<&'static str> {
    let index = LIMITS.iter().position(|one| *one == limit)?;
    Some(LIMIT_SIGNS[index])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hull_goes_round_all_points_once() {
        let points = [
            (0.0, 0.0),
            (4.0, 0.0),
            (2.0, 1.0),
            (4.0, 4.0),
            (0.0, 4.0),
            (2.0, 0.0),
        ];
        let ring = hull(points.map(DVec2::from).to_vec());
        assert_eq!(ring.len(), 4);
        assert!((super::super::mold::doubled(&ring) - 32.0).abs() < 1e-9);
        assert!(hull(vec![DVec2::ZERO, DVec2::X]).len() < 3);
    }

    #[test]
    fn every_limit_a_player_can_set_has_its_sign() {
        for limit in LIMITS {
            assert_eq!(limit_sign(limit), Some(&*format!("sign.limit-{limit}")));
        }
        assert_eq!(limit_sign(37), None);
    }
}
