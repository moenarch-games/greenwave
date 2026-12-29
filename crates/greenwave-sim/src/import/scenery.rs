//! What stands and lies around the roads: houses, green, water, paths, trees. Read on its own, so
//! that nothing here can move a road.

use std::collections::HashMap;

use geo_io_osm::{OsmElementKind, OsmElements, OsmTags};
use glam::DVec2;

use super::Ground;
use crate::geometry::{area, length, within};
use crate::network::Plain;
use crate::scenery::{
    Area, Building, Cover, Item, Roof, Scenery, Style, Thing, Trace, Way, rounded,
};

/// Houses smaller than this many square metres are left out.
const LEAST: f64 = 12.0;
/// The most points of one outline.
const POINTS: usize = 1_500;
/// How far apart trees stand in a row of them.
const ROW: f64 = 9.0;
/// How far around the roads the ground is drawn.
const AROUND: f64 = 350.0;

pub fn look(elements: &OsmElements, ground: &Ground, plain: &mut Plain) {
    let points = plain.links.iter().flat_map(|link| &link.path);
    let (low, high) = points.fold((DVec2::MAX, DVec2::MIN), |(low, high), at| {
        (low.min(*at), high.max(*at))
    });
    let (low, high) = (low - AROUND, high + AROUND);
    let is_near = |at: &DVec2| at.cmpge(low).all() && at.cmple(high).all();
    let path = |nodes: &[i64]| -> Vec<DVec2> {
        let points = nodes.iter().filter_map(|node| ground.at.get(node));
        let mut path: Vec<DVec2> = points.map(|at| rounded(*at)).collect();
        path.dedup();
        path
    };
    let mut scenery = Scenery::default();
    let mut buildings = Vec::new();
    let mut settle = |tags: &OsmTags, outline: Vec<DVec2>, holes: Vec<Vec<DVec2>>| {
        if outline.len() < 3 || outline.len() > POINTS || !outline.iter().any(is_near) {
            return;
        }
        if tags.contains_key("building") {
            buildings.extend(building(tags, outline, holes));
        } else if let Some(cover) = cover(tags) {
            scenery.areas.push(Area {
                cover,
                outline,
                holes,
            });
        }
    };
    let ways: HashMap<i64, &[i64]> = elements
        .ways
        .iter()
        .map(|way| (way.id, &way.nodes[..]))
        .collect();
    for way in &elements.ways {
        let is_ring = way.nodes.len() > 3 && way.nodes.first() == way.nodes.last();
        if is_ring
            && (trace(&way.tags).is_none() || way.tags.get("area").is_some_and(|v| v == "yes"))
        {
            settle(&way.tags, ring(path(&way.nodes)), Vec::new());
        }
    }
    for relation in &elements.relations {
        if relation
            .tags
            .get("type")
            .is_none_or(|kind| kind != "multipolygon")
        {
            continue;
        }
        let of_role = |role: &str| -> Vec<Vec<DVec2>> {
            let members = relation.members.iter();
            let parts: Vec<&[i64]> = members
                .filter(|one| one.kind == OsmElementKind::Way && one.role == role)
                .filter_map(|one| ways.get(&one.id).copied())
                .collect();
            joined(&parts)
                .iter()
                .map(|nodes| ring(path(nodes)))
                .filter(|ring| ring.len() > 2)
                .collect()
        };
        let inner = of_role("inner");
        for outer in of_role("outer") {
            let holes = inner.iter().filter(|hole| within(&outer, hole[0]));
            let holes = holes.cloned().collect();
            settle(&relation.tags, outer, holes);
        }
    }
    for way in &elements.ways {
        let is_row = way
            .tags
            .get("natural")
            .is_some_and(|kind| kind == "tree_row");
        let path = path(&way.nodes);
        if path.len() < 2 || !path.iter().any(is_near) {
            continue;
        }
        if is_row {
            let long = length(&path);
            let count = (long / ROW).round().max(1.0);
            for index in 0..=count as usize {
                scenery.things.push(Thing {
                    item: Item::Tree,
                    at: rounded(crate::geometry::along(&path, long * index as f64 / count).0),
                });
            }
        } else if let Some(trace) = trace(&way.tags)
            && way.tags.get("area").is_none_or(|area| area != "yes")
        {
            scenery.ways.push(Way { trace, path });
        }
    }
    for node in &elements.nodes {
        if let Some(item) = item(&node.tags)
            && let Some(at) = ground.at.get(&node.id)
            && is_near(at)
        {
            scenery.things.push(Thing {
                item,
                at: rounded(*at),
            });
        }
    }
    // What lies over the other comes later.
    scenery.areas.sort_by_key(|area| area.cover);
    scenery.ways.sort_by_key(|way| way.trace);
    plain.buildings = buildings;
    plain.scenery = scenery;
}

fn ring(mut path: Vec<DVec2>) -> Vec<DVec2> {
    if path.len() > 1 && path.first() == path.last() {
        path.pop();
    }
    path
}

/// Rings put together from ways that share their ends.
fn joined(parts: &[&[i64]]) -> Vec<Vec<i64>> {
    let mut left: Vec<Vec<i64>> = parts.iter().map(|part| part.to_vec()).collect();
    let mut rings = Vec::new();
    while let Some(mut ring) = left.pop() {
        while ring.first() != ring.last() {
            let end = ring.last().copied();
            let Some(next) = left
                .iter()
                .position(|part| part.first().copied() == end || part.last().copied() == end)
            else {
                break;
            };
            let mut part = left.swap_remove(next);
            if part.first().copied() != end {
                part.reverse();
            }
            ring.extend(part.into_iter().skip(1));
        }
        if ring.len() > 3 && ring.first() == ring.last() {
            rings.push(ring);
        }
    }
    rings
}

fn cover(tags: &OsmTags) -> Option<Cover> {
    let get = |key: &str| tags.get(key).map(String::as_str);
    let cover = match get("landuse") {
        Some("residential") => Some(Cover::Homes),
        Some("commercial" | "industrial" | "retail" | "construction" | "brownfield") => {
            Some(Cover::Works)
        }
        Some("farmland" | "farmyard" | "orchard" | "plant_nursery") => Some(Cover::Field),
        Some("allotments") => Some(Cover::Allotments),
        Some("grass" | "village_green" | "flowerbed" | "greenfield" | "traffic_island") => {
            Some(Cover::Grass)
        }
        Some("cemetery" | "recreation_ground") => Some(Cover::Park),
        Some("meadow") => Some(Cover::Meadow),
        Some("forest") => Some(Cover::Wood),
        Some("railway") => Some(Cover::Rails),
        Some("basin" | "reservoir") => Some(Cover::Water),
        _ => None,
    };
    let cover = cover.or(match get("natural") {
        Some("wood") => Some(Cover::Wood),
        Some("scrub" | "heath") => Some(Cover::Scrub),
        Some("grassland") => Some(Cover::Meadow),
        Some("water") => Some(Cover::Water),
        Some("sand" | "beach") => Some(Cover::Sand),
        _ => None,
    });
    let cover = cover.or(match get("leisure") {
        Some("park" | "garden" | "common" | "golf_course") => Some(Cover::Park),
        Some("pitch" | "track") => Some(Cover::Pitch),
        Some("playground") => Some(Cover::Sand),
        Some("swimming_pool") => Some(Cover::Water),
        _ => None,
    });
    let cover = cover.or(match get("amenity") {
        Some("parking") if get("parking").is_none_or(|kind| kind == "surface") => {
            Some(Cover::Parking)
        }
        Some("school" | "kindergarten" | "university" | "college" | "hospital") => {
            Some(Cover::Grass)
        }
        _ => None,
    });
    cover.or(match get("highway") {
        Some("pedestrian" | "footway" | "living_street") => Some(Cover::Square),
        Some("service") => Some(Cover::Parking),
        _ => None,
    })
}

fn trace(tags: &OsmTags) -> Option<Trace> {
    let get = |key: &str| tags.get(key).map(String::as_str);
    if matches!(get("tunnel"), Some(kind) if kind != "building_passage" && kind != "no") {
        return None;
    }
    let trace = match get("highway") {
        Some("service") => Some(Trace::Drive),
        Some("footway" | "path" | "steps" | "pedestrian" | "bridleway") => {
            let is_earth = matches!(
                get("surface"),
                Some(
                    "ground"
                        | "dirt"
                        | "gravel"
                        | "fine_gravel"
                        | "compacted"
                        | "grass"
                        | "sand"
                        | "earth"
                        | "unpaved"
                )
            );
            // What only says that a road has a pavement is drawn with the road.
            match get("footway") {
                Some("sidewalk" | "crossing") => None,
                _ if is_earth => Some(Trace::Track),
                _ => Some(Trace::Footway),
            }
        }
        Some("track") => Some(Trace::Track),
        _ => None,
    };
    let trace = trace.or(match get("railway") {
        Some("rail" | "light_rail" | "tram" | "narrow_gauge") => Some(Trace::Rail),
        _ => None,
    });
    let trace = trace.or(match get("waterway") {
        Some("river" | "stream" | "canal" | "ditch") => Some(Trace::Stream),
        _ => None,
    });
    trace.or(match get("barrier") {
        Some("hedge") => Some(Trace::Hedge),
        Some("wall" | "retaining_wall" | "city_wall") => Some(Trace::Wall),
        _ => None,
    })
}

fn item(tags: &OsmTags) -> Option<Item> {
    let get = |key: &str| tags.get(key).map(String::as_str);
    if get("natural") == Some("tree") {
        return Some(Item::Tree);
    }
    match (get("highway"), get("amenity"), get("barrier")) {
        (Some("street_lamp"), ..) => Some(Item::Lamp),
        (Some("bus_stop"), ..) => Some(Item::BusStop),
        (Some("crossing"), ..) => match (get("crossing"), get("crossing:markings")) {
            (Some("traffic_signals"), _) => Some(Item::Crossing),
            (Some("uncontrolled" | "marked" | "zebra"), _) | (_, Some("zebra")) => {
                Some(Item::Stripes)
            }
            _ => None,
        },
        (_, Some("bench"), _) => Some(Item::Bench),
        (_, Some("waste_basket"), _) => Some(Item::Bin),
        (_, Some("bicycle_parking"), _) => Some(Item::CycleStand),
        (.., Some("bollard")) => Some(Item::Bollard),
        _ => None,
    }
}

fn building(tags: &OsmTags, outline: Vec<DVec2>, yards: Vec<Vec<DVec2>>) -> Option<Building> {
    let get = |key: &str| tags.get(key).map(String::as_str);
    let number = |key: &str| {
        let text = get(key)?.trim_end_matches('m').trim();
        text.parse::<f64>().ok().filter(|number| number.is_finite())
    };
    let floor = area(&outline).0 - yards.iter().map(|yard| area(yard).0).sum::<f64>();
    if floor < LEAST || matches!(get("location"), Some("underground")) {
        return None;
    }
    let kind = get("building")?;
    if matches!(kind, "no" | "bridge" | "construction") {
        return None;
    }
    let is_shop = tags.contains_key("shop");
    let levels = number("building:levels").map(|levels| levels.clamp(1.0, 40.0));
    let (style, usual) = match kind {
        "garage" | "garages" | "carport" | "shed" | "roof" | "hut" | "greenhouse" | "barn"
        | "service" | "guardhouse" | "allotment_house" | "grandstand" => (Style::Garage, 1.0),
        "house" | "detached" | "semidetached_house" | "terrace" | "bungalow" => (Style::House, 2.0),
        "apartments" | "residential" | "dormitory" | "hostel" => (Style::Flats, 4.0),
        "industrial" | "warehouse" | "sports_hall" | "manufacture" => (Style::Hall, 2.0),
        "retail" | "supermarket" => (Style::Shop, 1.5),
        "commercial" | "office" | "public" | "hospital" | "government" | "civic" | "hotel" => {
            (Style::Office, 3.0)
        }
        "school" | "university" | "college" | "kindergarten" => (Style::School, 2.0),
        "church" | "chapel" | "cathedral" => (Style::Church, 4.0),
        _ if is_shop => (Style::Shop, 2.0),
        _ if floor < 45.0 => (Style::Garage, 1.0),
        _ if floor < 220.0 => (Style::House, 2.0),
        _ if floor < 900.0 => (Style::Flats, 3.0),
        _ => (Style::Office, 2.0),
    };
    let levels = levels.unwrap_or(usual);
    let style = match style {
        Style::House if levels > 3.0 => Style::Flats,
        style => style,
    };
    let roof = match get("roof:shape") {
        Some("flat") => Roof::Flat,
        Some(
            "gabled" | "saltbox" | "half-hipped" | "gambrel" | "double_saltbox"
            | "quadruple_saltbox" | "butterfly" | "round",
        ) => Roof::Gabled,
        Some("hipped" | "side_hipped" | "side_half-hipped" | "mansard") => Roof::Hipped,
        Some("pyramidal" | "cone" | "dome" | "onion") => Roof::Pointed,
        Some("skillion") => Roof::Leaning,
        // Small houses have a ridge here, and what is large or a garage has none.
        _ => match style {
            Style::House if floor < 400.0 => Roof::Gabled,
            Style::Flats if floor < 450.0 && levels < 6.0 => Roof::Gabled,
            Style::School if floor < 250.0 => Roof::Hipped,
            Style::Church => Roof::Gabled,
            _ => Roof::Flat,
        },
    };
    // A height that was measured goes up to the ridge.
    let ridge = if roof == Roof::Flat { 0.0 } else { 2.5 };
    let height = number("height")
        .filter(|height| (2.0..200.0).contains(height))
        .map_or(3.0 * levels, |height| (height - ridge).max(2.4));
    Some(Building {
        outline,
        yards,
        height: (height * 100.0).round() / 100.0,
        is_home: matches!(style, Style::House | Style::Flats),
        style,
        roof,
        wall: get("building:colour").and_then(colour),
        cover: get("roof:colour").and_then(colour),
        is_brick: get("building:material").map(|material| material == "brick"),
    })
}

fn colour(text: &str) -> Option<u32> {
    if let Some(digits) = text.strip_prefix('#') {
        let value = u32::from_str_radix(digits, 16).ok()?;
        return match digits.len() {
            6 => Some(value),
            3 => Some(
                (value >> 8 & 15) * 0x11_0000 + (value >> 4 & 15) * 0x1100 + (value & 15) * 0x11,
            ),
            _ => None,
        };
    }
    Some(match text {
        "white" => 0xefede6,
        "grey" | "gray" => 0x9a9a98,
        "lightgrey" | "lightgray" => 0xc4c4c2,
        "black" => 0x3a3c3f,
        "red" => 0xa9584a,
        "maroon" => 0x7d3f38,
        "brown" => 0x7c5a45,
        "yellow" => 0xdcc078,
        "beige" => 0xdccfb2,
        "blue" => 0x6d8aa6,
        "green" => 0x7f9a78,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(pairs: &[(&str, &str)]) -> OsmTags {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn a_house_looks_as_its_tags_say_or_as_its_size_suggests() {
        let square = |edge: f64| {
            [(0.0, 0.0), (edge, 0.0), (edge, edge), (0.0, edge)]
                .map(DVec2::from)
                .to_vec()
        };
        let look = |pairs: &[(&str, &str)], edge| building(&tags(pairs), square(edge), Vec::new());
        let house = look(&[("building", "yes")], 11.0).unwrap();
        assert_eq!(
            (house.style, house.roof, house.height),
            (Style::House, Roof::Gabled, 6.0)
        );
        let tower = look(
            &[
                ("building", "apartments"),
                ("building:levels", "12"),
                ("roof:colour", "#abc"),
            ],
            20.0,
        )
        .unwrap();
        assert_eq!(
            (tower.roof, tower.height, tower.cover),
            (Roof::Flat, 36.0, Some(0xaabbcc))
        );
        assert!(look(&[("building", "yes")], 3.0).is_none());
    }

    #[test]
    fn a_ring_is_put_together_whichever_way_its_parts_run() {
        let rings = joined(&[&[1, 2, 3], &[5, 4, 3], &[5, 1], &[7, 8]]);
        assert_eq!(rings.len(), 1);
        assert_eq!(rings[0].len(), 6);
    }

    #[test]
    fn a_pavement_is_the_roads_and_a_path_is_its_own() {
        assert_eq!(
            trace(&tags(&[("highway", "footway"), ("footway", "sidewalk")])),
            None
        );
        assert_eq!(
            trace(&tags(&[("highway", "footway")])),
            Some(Trace::Footway)
        );
        assert_eq!(cover(&tags(&[("natural", "water")])), Some(Cover::Water));
    }
}
