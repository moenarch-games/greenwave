//! What the tags of a way say about the road.

use geo_io_osm::OsmTags;

use crate::foot::Guard;
use crate::network::{Arrows, Class, Lane, Room, Sign, Use};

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
    /// From kerb to kerb.
    pub room: Room,
    pub there: Option<Course>,
    pub back: Option<Course>,
    /// Whether there is a pavement, or people walk on the road itself.
    pub walking: bool,
}

impl Road {
    /// Whether two pieces of a road are alike to those on it. How wide they are does not count:
    /// the road is as wide as its narrowest piece.
    #[must_use]
    pub fn goes_on(&self, other: &Self) -> bool {
        let use_of = |lane: &Lane| (lane.of, lane.arrows);
        let alike = |one: &Option<Course>, other: &Option<Course>| match (one, other) {
            (Some(one), Some(other)) => {
                (one.limit, one.cycling) == (other.limit, other.cycling)
                    && one
                        .lanes
                        .iter()
                        .map(use_of)
                        .eq(other.lanes.iter().map(use_of))
            }
            (None, None) => true,
            _ => false,
        };
        (self.name == other.name || self.name.is_empty())
            && (self.class, self.ring) == (other.class, other.ring)
            && alike(&self.there, &other.there)
            && alike(&self.back, &other.back)
    }

    #[must_use]
    pub fn narrower(&self, other: &Self) -> Room {
        let free = |road: &Self| road.room.wide - road.room.parked;
        if free(self) < free(other) {
            self.room
        } else {
            other.room
        }
    }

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
            room: Room {
                wide: 2.5,
                parked: 0.0,
                is_guess: true,
            },
            there: (oneway >= 0).then(|| course.clone()),
            back: (oneway <= 0).then_some(course),
            walking: get("foot") != Some("no"),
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
        let has = |key| match get(key) {
            Some("lane" | "opposite_lane") => Some(Lane::plain(Use::Bicycles)),
            Some("track" | "separate" | "opposite_track") => Some(Lane::track()),
            _ => None,
        };
        has(side)
            .or_else(|| has("cycleway:both"))
            .or_else(|| has("cycleway").filter(|_| !one_way || forward))
            .or_else(|| (get("bicycle") == Some("use_sidepath")).then(Lane::track))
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
        let own = has_own(forward);
        let cycling = !no_bicycles || own.is_some();
        if let Some(own) = own {
            lanes.insert(0, own);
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
    let lanes: Vec<Lane> = [&there, &back]
        .into_iter()
        .flatten()
        .flat_map(|course| course.lanes.iter().copied())
        .collect();
    Some(Road {
        class,
        name,
        ring,
        room: room(tags, class, one_way, &lanes),
        there,
        back,
        walking: is_walked(tags, class),
    })
}

/// Whether people walk along a road for cars: on its pavement, or on it where it is slow. Maps often
/// say that nobody walks on a road because its pavement is drawn beside it.
fn is_walked(tags: &OsmTags, class: Class) -> bool {
    let get = |key: &str| tags.get(key).map(String::as_str);
    let sides = [
        "sidewalk",
        "sidewalk:both",
        "sidewalk:left",
        "sidewalk:right",
    ];
    let has = |words: &[&str]| {
        sides
            .iter()
            .any(|key| get(key).is_some_and(|one| words.contains(&one)))
    };
    if has(&["both", "left", "right", "yes", "separate"]) {
        return true;
    }
    let is_fast = speed(get("maxspeed")).is_some_and(|limit| limit > 50.0);
    match get("foot") {
        Some("yes" | "designated" | "permissive" | "use_sidepath") => true,
        Some("no" | "private") => false,
        _ => {
            class > Class::Trunk
                && get("motorroad") != Some("yes")
                && !(is_fast && has(&["no", "none"]))
        }
    }
}

/// What helps people to cross at a node, and whether there is an island in the middle; none where
/// the map only says that a path meets the road.
pub fn crossing(tags: &OsmTags) -> Option<(Guard, bool)> {
    let get = |key: &str| tags.get(key).map(String::as_str);
    let is_place = get("highway") == Some("crossing")
        || (is_signal(tags) && (get("crossing").is_some() || is_for_walkers(tags)));
    if !is_place || get("crossing") == Some("no") {
        return None;
    }
    let is_zebra = matches!(get("crossing"), Some("zebra"))
        || matches!(get("crossing:markings"), Some("zebra"))
        || matches!(get("crossing_ref"), Some("zebra"));
    let guard = if is_signal(tags)
        || get("crossing") == Some("traffic_signals")
        || get("crossing:signals") == Some("yes")
    {
        Guard::Button
    } else if is_zebra {
        Guard::Zebra
    } else {
        Guard::Gap
    };
    let island = get("crossing:island") == Some("yes") || get("traffic_calming") == Some("island");
    Some((guard, island))
}

/// How wide a road with these lanes is. Few maps say it: else it is guessed from what the road is
/// for. Interim: Q25 in the decision atlas.
fn room(tags: &OsmTags, class: Class, one_way: bool, lanes: &[Lane]) -> Room {
    let get = |key: &str| tags.get(key).map(String::as_str);
    let is_yes = |key: &str, words: &[&str]| get(key).is_some_and(|value| words.contains(&value));
    // Cars parked on the carriageway, on each side of it.
    let strip = |side: &str| -> f64 {
        let on_it = |key: &str| is_yes(key, &["lane", "yes"]);
        let new = on_it(&format!("parking:{side}")) || on_it("parking:both");
        let word = |key: String| {
            let old = format!("parking:lane:{key}");
            get(&old).filter(|word| ["parallel", "diagonal", "perpendicular"].contains(word))
        };
        let old = word(side.into()).or_else(|| word("both".into()));
        let way = get(&format!("parking:{side}:orientation"))
            .or_else(|| get("parking:both:orientation"))
            .or(old);
        match (new || old.is_some(), way) {
            (false, _) => 0.0,
            (true, Some("perpendicular")) => 5.0,
            (true, Some("diagonal")) => 4.5,
            (true, _) => 2.0,
        }
    };
    let parked = strip("left") + strip("right");
    let on_it = lanes.iter().filter(|lane| !lane.apart);
    let bicycles = on_it
        .clone()
        .filter(|lane| lane.of == Use::Bicycles)
        .count() as f64;
    let count = on_it.filter(|lane| lane.of != Use::Bicycles).count() as f64;
    let painted = bicycles * crate::network::CYCLE_LANE;
    let said = get("width").and_then(|text| {
        let text = text.trim_end_matches('m').trim();
        text.parse::<f64>()
            .ok()
            .filter(|wide| (2.0..=60.0).contains(wide))
    });
    if let Some(wide) = said {
        // What is parked has to leave room to drive.
        let parked = parked.min((wide - painted - 3.0 * count.min(1.0)).max(0.0));
        return Room {
            wide,
            parked,
            is_guess: false,
        };
    }
    let each = match class {
        Class::Motorway | Class::Trunk => 3.75,
        Class::Primary | Class::Secondary => 3.5,
        Class::Tertiary => 3.25,
        _ if one_way => 3.5,
        _ => 3.0,
    };
    Room {
        wide: each * count + painted + parked,
        parked,
        is_guess: true,
    }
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
        // Three lanes and one for bicycles.
        assert!(road.room.is_guess && road.room.wide == 12.25);
    }

    #[test]
    fn parked_cars_take_what_the_road_has_and_a_track_does_not() {
        let road = read(&[
            ("highway", "residential"),
            ("width", "8.5"),
            ("cycleway:both", "track"),
            ("parking:right", "lane"),
            ("parking:left", "street_side"),
        ])
        .unwrap();
        let known = Room {
            wide: 8.5,
            parked: 2.0,
            is_guess: false,
        };
        assert_eq!(road.room, known);
        assert!(road.there.unwrap().lanes[0].apart);
        let old = read(&[
            ("highway", "residential"),
            ("oneway", "yes"),
            ("parking:lane:both", "parallel"),
        ]);
        assert_eq!(old.unwrap().room.wide, 7.5);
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
