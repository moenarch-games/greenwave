//! What stands and lies around the roads, for the picture alone: no rule reads it, and it is no part
//! of a district's hash.

use glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::geometry::{along, length, nearest, side};
use crate::hash::Scatter;
use crate::network::{Class, Link, Plain};

/// A building's outline and what is known of its looks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Building {
    pub outline: Vec<DVec2>,
    /// Yards within it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub yards: Vec<Vec<DVec2>>,
    /// Up to the eaves.
    pub height: f64,
    pub is_home: bool,
    #[serde(default)]
    pub style: Style,
    #[serde(default)]
    pub roof: Roof,
    /// The colours of its walls and its roof, as `0xRRGGBB`, where somebody noted them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<u32>,
    #[serde(default)]
    pub is_brick: Option<bool>,
}

/// What a building looks to be for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    #[default]
    House,
    /// Four floors and more.
    Flats,
    Office,
    Shop,
    School,
    Hall,
    Church,
    Garage,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Roof {
    #[default]
    Flat,
    Gabled,
    Hipped,
    /// To one point.
    Pointed,
    /// Leaning one way.
    Leaning,
}

/// What covers a piece of ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Cover {
    /// Where people live, and where they work.
    Homes,
    Works,
    Field,
    Allotments,
    Grass,
    Park,
    Meadow,
    Scrub,
    Wood,
    Sand,
    Water,
    Rails,
    Pitch,
    Square,
    Parking,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub cover: Cover,
    pub outline: Vec<DVec2>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<DVec2>>,
}

/// Ways nobody drives on in the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Trace {
    /// To yards and car parks.
    Drive,
    Footway,
    /// Of earth or gravel.
    Track,
    Rail,
    Stream,
    Hedge,
    Wall,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Way {
    pub trace: Trace,
    pub path: Vec<DVec2>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Item {
    Tree,
    Lamp,
    BusStop,
    Bench,
    Bin,
    Bollard,
    CycleStand,
    /// Where people walk over a road: with stripes, and with a line on either side at signals.
    Stripes,
    Crossing,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thing {
    pub item: Item,
    pub at: DVec2,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Scenery {
    pub areas: Vec<Area>,
    pub ways: Vec<Way>,
    pub things: Vec<Thing>,
}

/// How far from a crossing its village reaches.
const VILLAGE: f64 = 300.0;
/// Half the edge of a field.
const FIELD: f64 = 56.0;

/// Gives a place that was drawn by hand its surroundings: houses along the roads, closer together
/// and higher around the crossings, trees beside them, and fields behind.
pub fn invent(plain: &mut Plain) {
    let mut scatter = Scatter::new(plain.junctions.len() as u64, plain.links.len() as u64);
    let links = &plain.links;
    let crossings: Vec<DVec2> = (0..plain.junctions.len())
        .filter(|one| links.iter().filter(|link| link.to == *one).count() > 2)
        .map(|one| plain.junctions[one])
        .collect();
    let to_crossing = |at: DVec2| {
        let apart = crossings.iter().map(|one| one.distance(at));
        apart.fold(f64::MAX, f64::min)
    };
    // How much room there is up to the edge of any road.
    let room = |at: DVec2| {
        let half = |link: &Link| link.width() / if link.opposite.is_some() { 1.0 } else { 2.0 };
        let apart = links
            .iter()
            .map(|link| nearest(&link.path, at).0 - half(link));
        apart.fold(f64::MAX, f64::min)
    };
    let mut houses: Vec<DVec2> = Vec::new();
    let mut fields: Vec<DVec2> = Vec::new();
    let mut scenery = Scenery::default();
    let once = links
        .iter()
        .enumerate()
        .filter(|(id, link)| link.opposite.is_none_or(|other| other > *id));
    let once: Vec<&Link> = once.map(|(_, link)| link).collect();
    for link in &once {
        let long = length(&link.path);
        for hand in [-1.0, 1.0] {
            let mut metres = scatter.between(14.0, 26.0);
            while metres < long - 8.0 {
                let (middle, to) = along(&link.path, metres);
                let out = side(to) * hand;
                let edge = link.kerb + 3.2;
                let near = to_crossing(middle);
                let is_middle = near < 95.0;
                let [wide, deep] = [scatter.between(10.0, 16.0), scatter.between(9.0, 12.0)];
                let at = middle + out * (edge + scatter.between(3.0, 7.0) + deep / 2.0);
                let is_built = scatter.unit() < 1.15 - near / VILLAGE;
                let (ahead, back) = (to * wide / 2.0, out * deep / 2.0);
                let ring = [
                    at - ahead - back,
                    at + ahead - back,
                    at + ahead + back,
                    at - ahead + back,
                ];
                // Another road may run askew past a corner of it.
                let is_beside = |corner: &DVec2| {
                    let mut roads = links.iter();
                    roads.all(|link| nearest(&link.path, *corner).0 > link.kerb + 2.5)
                };
                let is_free = room(at) > deep / 2.0 + 3.5
                    && ring.iter().all(is_beside)
                    && houses.iter().all(|other| other.distance(at) > 19.0);
                if is_built && is_free {
                    let is_shop = is_middle && scatter.unit() < 0.3;
                    let floors = if is_middle {
                        scatter.between(2.6, 4.4).round()
                    } else {
                        2.0
                    };
                    plain.buildings.push(Building {
                        outline: ring.map(rounded).to_vec(),
                        yards: Vec::new(),
                        height: 3.0 * floors,
                        is_home: !is_shop,
                        style: match (is_shop, floors > 3.0) {
                            (true, _) => Style::Shop,
                            (_, true) => Style::Flats,
                            _ => Style::House,
                        },
                        roof: if is_shop { Roof::Flat } else { Roof::Gabled },
                        wall: None,
                        cover: None,
                        is_brick: None,
                    });
                    houses.push(at);
                } else if scatter.unit() < 0.5 && link.class <= Class::Tertiary {
                    let at = middle + out * (edge + 2.0);
                    if room(at) > 3.0 {
                        scenery.things.push(Thing {
                            item: Item::Tree,
                            at: rounded(at),
                        });
                    }
                }
                metres += wide + scatter.between(5.0, 12.0);
            }
        }
    }
    // Then what lies behind, as large as the land allows.
    for link in &once {
        let long = length(&link.path);
        for hand in [-1.0, 1.0] {
            for row in [0.0, 1.0, 2.0] {
                let mut metres = 40.0;
                while metres < long + 90.0 {
                    let (middle, to) = along(&link.path, metres.min(long));
                    let middle = middle + to * (metres - long).max(0.0);
                    let out = side(to) * hand;
                    let at = middle + out * (100.0 + 2.0 * FIELD * row);
                    let half = [FIELD - 0.8; 2];
                    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                        .map(|(x, y)| at + to * half[0] * x + out * half[1] * y);
                    let is_clear = corners.iter().chain([&at]).all(|at| {
                        room(*at) > 12.0 && houses.iter().all(|house| house.distance(*at) > 14.0)
                    }) && fields
                        .iter()
                        .all(|other| other.distance(at) > 2.0 * FIELD - 6.0)
                        && houses.iter().all(|house| {
                            let from = *house - at;
                            from.dot(to).abs() > half[0] + 9.0
                                || from.dot(out).abs() > half[1] + 9.0
                        });
                    if is_clear {
                        let kind = scatter.unit();
                        scenery.areas.push(Area {
                            cover: match kind {
                                kind if kind < 0.66 => Cover::Field,
                                kind if kind < 0.84 => Cover::Meadow,
                                kind if kind < 0.94 => Cover::Wood,
                                _ => Cover::Allotments,
                            },
                            outline: corners.map(rounded).to_vec(),
                            holes: Vec::new(),
                        });
                        fields.push(at);
                        metres += 2.0 * FIELD - 5.0;
                    }
                    metres += 5.0;
                }
            }
        }
    }
    scenery.areas.sort_by_key(|area| area.cover);
    plain.scenery = scenery;
}

/// To the centimetre, which is as exact as a map and short in a save.
pub(crate) fn rounded(at: DVec2) -> DVec2 {
    (at * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use crate::geometry::nearest;
    use crate::lesson::LESSONS;

    #[test]
    fn a_drawn_place_has_houses_beside_its_roads_and_none_on_them() {
        for lesson in &LESSONS {
            let district = lesson.open();
            let network = &district.network;
            let houses = &network.plain.buildings;
            assert!(houses.len() > 15, "{} houses", houses.len());
            assert!(network.plain.scenery.areas.len() > 5);
            for corner in houses.iter().flat_map(|house| &house.outline) {
                for link in network.links() {
                    let apart = nearest(&link.path, *corner).0;
                    assert!(apart > link.kerb + 2.0, "a house {apart} m from a road");
                }
            }
        }
    }
}
