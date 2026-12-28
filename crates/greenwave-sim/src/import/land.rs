//! Houses: outlines for the map, and where trips begin and end.

use geo_io_osm::{OsmElements, OsmTags};
use glam::DVec2;

use super::Ground;
use crate::geometry::{area, nearest, within};
use crate::network::{Building, Class, Plain};

/// How far from a road a house may stand and still be reached from it.
const REACH: f64 = 90.0;
/// How far from any road a house is still worth drawing.
const SEEN: f64 = 160.0;
/// Square metres of floor for one who lives there, and for one who works there.
const HOME: f64 = 45.0;
const JOB: f64 = 45.0;

pub fn settle(elements: &OsmElements, ground: &Ground, plain: &mut Plain) {
    let ring = |nodes: &[i64]| -> Vec<DVec2> {
        let mut ring: Vec<DVec2> = nodes
            .iter()
            .filter_map(|node| ground.at.get(node).copied())
            .collect();
        if ring.len() > 1 && ring.first() == ring.last() {
            ring.pop();
        }
        ring
    };
    // Land where people work rather than live.
    let working: Vec<Vec<DVec2>> = elements
        .ways
        .iter()
        .filter(|way| {
            way.tags
                .get("landuse")
                .is_some_and(|use_| matches!(use_.as_str(), "commercial" | "industrial" | "retail"))
        })
        .map(|way| ring(&way.nodes))
        .filter(|ring| ring.len() > 2)
        .collect();
    let mut weights = vec![(0.0, 0.0); plain.links.len()];
    for way in elements
        .ways
        .iter()
        .filter(|way| way.tags.contains_key("building"))
    {
        let outline = ring(&way.nodes);
        if outline.len() < 3 {
            continue;
        }
        let (ground_floor, middle) = area(&outline);
        if ground_floor < 25.0 {
            continue;
        }
        let Some((link, apart)) = at_road(plain, middle) else {
            continue;
        };
        if apart > SEEN {
            continue;
        }
        let is_working = || working.iter().any(|ring| within(ring, middle));
        let (homes, jobs, levels) = share(&way.tags, ground_floor, is_working);
        if apart < REACH {
            let floors = ground_floor * levels;
            weights[link].0 += homes * floors / HOME;
            weights[link].1 += jobs * floors / JOB;
        }
        if outline.len() <= 60 {
            plain.buildings.push(Building {
                outline,
                height: 3.0 * levels,
                is_home: homes > jobs,
            });
        }
    }
    // A shop draws people whatever its house is said to be.
    for node in &elements.nodes {
        if (node.tags.contains_key("shop") || node.tags.contains_key("office"))
            && let Some(at) = ground.at.get(&node.id)
            && let Some((link, apart)) = at_road(plain, *at)
            && apart < REACH
        {
            weights[link].1 += 4.0;
        }
    }
    for (link, (homes, jobs)) in weights.into_iter().enumerate() {
        // Both directions of a road have the same houses.
        let both = [Some(link), plain.links[link].opposite];
        let open: Vec<usize> = both
            .into_iter()
            .flatten()
            .filter(|link| plain.links[*link].for_cars())
            .collect();
        for one in &open {
            plain.links[*one].homes += homes / open.len() as f64;
            plain.links[*one].jobs += jobs / open.len() as f64;
        }
    }
}

/// How much of a building is for living and for working, and how many floors it has.
fn share(tags: &OsmTags, ground_floor: f64, is_working: impl Fn() -> bool) -> (f64, f64, f64) {
    let levels = tags
        .get("building:levels")
        .and_then(|text| text.parse::<f64>().ok())
        .map(|levels| levels.clamp(1.0, 30.0));
    let (homes, jobs, usual) = match tags["building"].as_str() {
        "garage" | "garages" | "shed" | "roof" | "carport" | "hut" | "greenhouse" | "barn"
        | "parking" | "service" | "ruins" | "construction" => (0.0, 0.0, 1.0),
        "house" | "detached" | "semidetached_house" | "terrace" | "bungalow" => (1.0, 0.0, 2.0),
        "apartments" | "residential" | "dormitory" => (0.95, 0.05, 4.0),
        "industrial" | "warehouse" => (0.0, 0.3, 1.0),
        "retail" | "supermarket" => (0.0, 1.5, 1.0),
        "commercial" | "office" | "public" | "hospital" | "government" => (0.0, 1.0, 3.0),
        "school" | "university" | "college" | "kindergarten" => (0.0, 1.2, 2.0),
        "church" | "chapel" | "cathedral" => (0.0, 0.1, 1.0),
        _ if is_working() => (0.0, 0.6, 1.5),
        _ if ground_floor < 60.0 => (0.0, 0.0, 1.0),
        _ if ground_floor > 900.0 => (0.2, 0.6, 2.0),
        _ => (0.8, 0.2, 2.5),
    };
    (homes, jobs, levels.unwrap_or(usual))
}

/// The nearest link people get out at, and how far off it is.
fn at_road(plain: &Plain, at: DVec2) -> Option<(usize, f64)> {
    let mut best: Option<(usize, f64)> = None;
    for (id, link) in plain.links.iter().enumerate() {
        // Each road once, by whichever of its directions comes first; none stops on a fast road.
        let is_second = link
            .opposite
            .is_some_and(|other| other < id && plain.links[other].for_cars());
        if is_second || !link.for_cars() || link.class <= Class::Trunk || link.ring {
            continue;
        }
        if link.limit > 17.0 || link.length < 25.0 {
            continue;
        }
        let reach = best.map_or(SEEN, |(_, apart)| apart);
        let near = link
            .path
            .iter()
            .fold(f64::MAX, |near, point| near.min(point.distance(at)));
        if near > reach + link.length {
            continue;
        }
        let apart = nearest(&link.path, at).0;
        if apart < reach {
            best = Some((id, apart));
        }
    }
    best
}
