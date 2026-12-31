//! Where people cross a road by the map: nodes on the roads, laid onto the links.

use std::collections::HashSet;

use geo_io_osm::OsmElements;

use super::{Ground, tags};
use crate::foot::{Guard, Place};
use crate::geometry::{length, nearest};
use crate::network::{Class, Plain};

/// How far a crossing may lie from the road it is on, which was straightened a little.
const BESIDE: f64 = 6.0;
/// Two of them nearer to each other are one.
const SAME: f64 = 12.0;
/// So near to a junction with signals, people cross at these.
const AT_SIGNALS: f64 = 40.0;

pub fn find(elements: &OsmElements, ground: &Ground, plain: &mut Plain) {
    let on_roads: HashSet<i64> = elements
        .ways
        .iter()
        .filter(|way| tags::road(&way.tags).is_some_and(|road| road.for_cars()))
        .flat_map(|way| way.nodes.iter().copied())
        .collect();
    let mut found: Vec<Place> = Vec::new();
    for node in &elements.nodes {
        let Some((guard, island)) = tags::crossing(&node.tags) else {
            continue;
        };
        let Some(at) = ground
            .at
            .get(&node.id)
            .filter(|_| on_roads.contains(&node.id))
        else {
            continue;
        };
        let links = plain.links.iter().enumerate();
        let roads = links.filter(|(id, link)| {
            // Each road once, by its first link.
            link.class != Class::Cycleway && link.opposite.is_none_or(|back| *id < back)
        });
        let near = roads.map(|(id, link)| (nearest(&link.path, *at), id));
        let best = near.min_by(|a, b| a.0.0.total_cmp(&b.0.0).then(a.1.cmp(&b.1)));
        let Some(((_, along), link)) = best.filter(|((apart, _), _)| *apart < BESIDE) else {
            continue;
        };
        let road = &plain.links[link];
        let along = along * road.length / length(&road.path).max(0.1);
        let ends = [(road.from, along), (road.to, road.length - along)];
        let is_theirs = |(junction, metres): (usize, f64)| {
            metres < AT_SIGNALS && plain.signals.contains(&junction)
        };
        if guard == Guard::Button && ends.into_iter().any(is_theirs) {
            continue;
        }
        let place = Place {
            link,
            at: along,
            guard,
            island,
        };
        let same = |one: &&mut Place| one.link == link && (one.at - along).abs() < SAME;
        match found.iter_mut().find(same) {
            Some(one) => {
                one.guard = one.guard.max(guard);
                one.island |= island;
            }
            None => found.push(place),
        }
    }
    found.sort_by(|a, b| a.link.cmp(&b.link).then(a.at.total_cmp(&b.at)));
    plain.crossings = found;
}
