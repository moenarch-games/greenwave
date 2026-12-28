//! What the tags of a way say about the road.

use geo_io_osm::OsmTags;

use crate::network::{Arrows, Class, Lane, Sign, Use};

/// One direction of a way: nothing if nobody may drive or ride there.
#[derive(Clone, Debug, PartialEq)]
pub struct Course {
    /// From the kerb.
    pub lanes: Vec<Lane>,
    pub limit: f64,
    pub cycling: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Road {
    pub class: Class,
    pub name: String,
    pub ring: bool,
    pub there: Option<Course>,
    pub back: Option<Course>,
}

impl Road {
    #[must_use]
    pub fn turned(mut self) -> Self {
        std::mem::swap(&mut self.there, &mut self.back);
        self
    }

    #[must_use]
    pub fn for_cars(&self) -> bool {
        self.class != Class::Cycleway
    }
}

const KMH: f64 = 1.0 / 3.6;

/// The road a way is, if the game has a use for it. Service roads, tracks and footpaths are left
/// out, and so is what is private.
pub fn road(tags: &OsmTags) -> Option<Road> {
    let get = |key: &str| tags.get(key).map(String::as_str);
    let highway = get("highway")?;
    let kind = highway.trim_end_matches("_link");
    let is_slip = kind != highway;
    let class = match kind {
        "motorway" => Class::Motorway,
        "trunk" => Class::Trunk,
        "primary" => Class::Primary,
        "secondary" => Class::Secondary,
        "tertiary" => Class::Tertiary,
        "unclassified" | "residential" | "road" => Class::Street,
        "living_street" => Class::Quiet,
        "cycleway" => Class::Cycleway,
        "path" | "footway" if get("bicycle") == Some("designated") => Class::Cycleway,
        _ => return None,
    };
    // A slip road ranks below the road it leads to.
    let class = match class {
        Class::Motorway if is_slip => Class::Trunk,
        Class::Trunk if is_slip => Class::Primary,
        Class::Primary if is_slip => Class::Secondary,
        Class::Secondary if is_slip => Class::Tertiary,
        class => class,
    };
    let refused = |key| {
        matches!(
            get(key),
            Some("no" | "private" | "forestry" | "agricultural")
        )
    };
    if get("area") == Some("yes") || (refused("access") && get("bicycle").is_none()) {
        return None;
    }
    let ring = matches!(get("junction"), Some("roundabout" | "circular"));
    let name = get("name").or_else(|| get("ref")).unwrap_or("").to_owned();
    let oneway = match get("oneway") {
        Some("yes" | "true" | "1") => 1,
        Some("-1" | "reverse") => -1,
        Some("no") => 0,
        _ if ring || class == Class::Motorway || highway == "motorway_link" => 1,
        _ => 0,
    };
    let no_cars = class == Class::Cycleway
        || refused("access")
        || refused("vehicle")
        || refused("motor_vehicle");
    if no_cars {
        if kind == "motorway"
            || kind == "trunk"
            || refused("bicycle")
            || get("bicycle") == Some("dismount")
        {
            return None;
        }
        let course = Course {
            lanes: vec![Lane::plain(Use::Bicycles)],
            limit: 30.0 * KMH,
            cycling: true,
        };
        return Some(Road {
            class: Class::Cycleway,
            name,
            ring: false,
            there: (oneway >= 0).then(|| course.clone()),
            back: (oneway <= 0).then_some(course),
        });
    }

    let number = |key: &str| get(key).and_then(|text| text.parse::<usize>().ok());
    let one_way = oneway != 0;
    let count = |forward: bool| -> usize {
        let (own, other) = if forward {
            ("lanes:forward", "lanes:backward")
        } else {
            ("lanes:backward", "lanes:forward")
        };
        let arrows = if forward {
            "turn:lanes:forward"
        } else {
            "turn:lanes:backward"
        };
        let counted = if one_way {
            number("lanes").or_else(|| get("turn:lanes").map(|text| text.split('|').count()))
        } else {
            number(own)
                .or_else(|| get(arrows).map(|text| text.split('|').count()))
                .or_else(|| {
                    let all = number("lanes")?;
                    Some(all.saturating_sub(number(other).unwrap_or(all / 2 + all % 2)))
                })
        };
        let usual = if class <= Class::Trunk && one_way && !is_slip {
            2
        } else {
            1
        };
        counted.unwrap_or(usual).clamp(1, 8)
    };
    let no_bicycles =
        kind == "motorway" || get("motorroad") == Some("yes") || get("bicycle") == Some("no");
    // Beside the road for its own direction; `left` is the other side.
    let has_own = |forward: bool| {
        let side = if forward {
            "cycleway:right"
        } else {
            "cycleway:left"
        };
        let has = |key| {
            matches!(
                get(key),
                Some("lane" | "track" | "separate" | "opposite_lane" | "opposite_track")
            )
        };
        has(side)
            || has("cycleway:both")
            || (has("cycleway") && (!one_way || forward))
            || get("bicycle") == Some("use_sidepath")
    };
    let limit = |forward: bool| {
        let own = if forward {
            "maxspeed:forward"
        } else {
            "maxspeed:backward"
        };
        speed(get(own).or_else(|| get("maxspeed"))).unwrap_or(match kind {
            "motorway" | "trunk" if is_slip => 70.0,
            "motorway" => 120.0,
            "trunk" => 80.0,
            "living_street" => 15.0,
            _ => 50.0,
        }) * KMH
    };
    let course = |forward: bool| {
        let key = |base: &str| {
            if one_way {
                base.to_owned()
            } else {
                format!("{base}:{}", if forward { "forward" } else { "backward" })
            }
        };
        let count = count(forward);
        let mut lanes = vec![Lane::plain(Use::Traffic); count];
        // Tags name the lanes from the left, the game from the kerb.
        if let Some(text) = get(&key("turn:lanes")).filter(|text| text.split('|').count() == count)
        {
            for (lane, arrows) in lanes.iter_mut().rev().zip(text.split('|')) {
                lane.arrows = self::arrows(arrows);
            }
        }
        for tag in ["bus:lanes", "psv:lanes"] {
            if let Some(text) = get(&key(tag)).filter(|text| text.split('|').count() == count) {
                for (lane, word) in lanes.iter_mut().rev().zip(text.split('|')) {
                    if word == "designated" {
                        lane.of = Use::Buses;
                    }
                }
            }
        }
        if lanes.iter().all(|lane| lane.of == Use::Buses) {
            lanes[0].of = Use::Traffic;
        }
        let cycling = !no_bicycles || has_own(forward);
        if cycling && has_own(forward) {
            lanes.insert(0, Lane::plain(Use::Bicycles));
        }
        Course {
            lanes,
            limit: limit(forward),
            cycling,
        }
    };
    // Bicycles may ride against many one-way streets.
    let against = (one_way
        && !ring
        && !no_bicycles
        && (get("oneway:bicycle") == Some("no")
            || get("cycleway").is_some_and(|value| value.starts_with("opposite"))))
    .then(|| Course {
        lanes: vec![Lane::plain(Use::Bicycles)],
        limit: limit(false),
        cycling: true,
    });
    let (there, back) = match oneway {
        1 => (Some(course(true)), against),
        -1 => (against, Some(course(true))),
        _ => (Some(course(true)), Some(course(false))),
    };
    Some(Road {
        class,
        name,
        ring,
        there,
        back,
    })
}

fn arrows(text: &str) -> Option<Arrows> {
    let mut arrows = Arrows::default();
    for word in text.split(';') {
        match word {
            "left" | "slight_left" | "sharp_left" | "reverse" => arrows.left = true,
            "right" | "slight_right" | "sharp_right" => arrows.right = true,
            "through" | "merge_to_left" | "merge_to_right" => arrows.through = true,
            _ => {}
        }
    }
    (arrows != Arrows::default()).then_some(arrows)
}

/// A speed limit in kilometres an hour.
fn speed(text: Option<&str>) -> Option<f64> {
    let text = text?;
    if let Some(miles) = text.strip_suffix("mph") {
        return miles.trim().parse::<f64>().ok().map(|miles| miles * 1.609);
    }
    let known: f64 = match text {
        "none" => 130.0,
        "walk" => 10.0,
        _ if text.ends_with(":urban") => 50.0,
        _ if text.ends_with(":rural") => 100.0,
        _ if text.ends_with(":motorway") => 130.0,
        _ => text.parse().ok()?,
    };
    (5.0..=200.0).contains(&known).then_some(known.min(130.0))
}

/// The sign at a node, and which way along the way it looks: with it, against it or unknown.
pub fn sign(tags: &OsmTags) -> Option<(Sign, Option<bool>)> {
    let sign = match tags.get("highway")?.as_str() {
        "stop" => Sign::Stop,
        "give_way" => Sign::GiveWay,
        _ => return None,
    };
    let along = match tags.get("direction").map(String::as_str) {
        Some("forward") => Some(true),
        Some("backward") => Some(false),
        _ => None,
    };
    Some((sign, along))
}

/// Whether a node is a signal for those who drive.
pub fn is_signal(tags: &OsmTags) -> bool {
    tags.get("highway")
        .is_some_and(|value| value == "traffic_signals")
}

/// Whether the signal is only there to let people walk across.
pub fn is_for_walkers(tags: &OsmTags) -> bool {
    tags.get("traffic_signals")
        .is_some_and(|value| value.contains("pedestrian") || value.contains("crossing"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(pairs: &[(&str, &str)]) -> Option<Road> {
        road(
            &pairs
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
        )
    }

    #[test]
    fn lanes_and_arrows_are_counted_from_the_kerb() {
        let road = read(&[
            ("highway", "secondary"),
            ("lanes", "3"),
            ("lanes:forward", "2"),
            ("turn:lanes:forward", "left|through;right"),
            ("cycleway:right", "lane"),
        ])
        .unwrap();
        let there = road.there.unwrap();
        assert_eq!(there.lanes.len(), 3);
        assert_eq!(there.lanes[0].of, Use::Bicycles);
        assert!(there.lanes[1].arrows.unwrap().right);
        assert!(there.lanes[2].arrows.unwrap().left);
        assert_eq!(road.back.unwrap().lanes, [Lane::plain(Use::Traffic)]);
    }

    #[test]
    fn bicycles_ride_against_a_one_way_street_where_they_may() {
        let road = read(&[
            ("highway", "residential"),
            ("oneway", "yes"),
            ("oneway:bicycle", "no"),
            ("maxspeed", "30"),
        ])
        .unwrap();
        assert_eq!(road.there.unwrap().lanes[0].of, Use::Traffic);
        assert_eq!(road.back.unwrap().lanes[0].of, Use::Bicycles);
    }

    #[test]
    fn what_is_private_or_for_walking_is_no_road() {
        assert!(read(&[("highway", "footway")]).is_none());
        assert!(read(&[("highway", "service")]).is_none());
        assert!(read(&[("highway", "residential"), ("access", "private")]).is_none());
        let motorway = read(&[("highway", "motorway"), ("maxspeed", "none")]).unwrap();
        assert!(motorway.back.is_none() && !motorway.there.unwrap().cycling);
    }
}
