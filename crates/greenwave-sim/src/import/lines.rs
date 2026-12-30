//! Bus lines. OpenStreetMap has a relation for each way a line takes, with the pieces of road and
//! the stops in their order. Here they are laid onto the links: the network joins and cuts what a
//! relation names, so a line is found again by where it runs.

use std::collections::{BTreeMap, BinaryHeap, HashMap};

use geo_io_osm::{OsmElementKind, OsmElements, OsmRelation, OsmTags, OsmWay};
use glam::DVec2;

use super::Ground;
use crate::bus::{Line, Service, Stop};
use crate::geometry::{along, length, nearest};
use crate::network::{LinkId, Plain};
use crate::vehicle::Kind;

/// How far from a line's drawn way a link lies at most that it takes.
const BESIDE: f64 = 9.0;
/// Metres of road between two looks at whether it does.
const STEP: f64 = 9.0;
/// The least part of a way that has to lie on the line as drawn.
const KNOWN: f64 = 0.75;
/// A way shorter than this is no line, only its end.
const SHORTEST: f64 = 250.0;
/// How far from the road a stop lies at most, and how near two are one.
const REACH: f64 = 40.0;
const SAME: f64 = 45.0;

/// A way as found, before those of one line are put together.
struct Found {
    line: Line,
    /// The hours are those of all its buses.
    is_always: bool,
}

pub fn find(elements: &OsmElements, ground: &Ground, plain: &mut Plain) {
    let ways: HashMap<i64, &OsmWay> = elements.ways.iter().map(|way| (way.id, way)).collect();
    let tags: HashMap<i64, &OsmTags> = elements
        .nodes
        .iter()
        .map(|node| (node.id, &node.tags))
        .collect();
    let mut known: HashMap<Vec<i64>, Option<Vec<LinkId>>> = HashMap::new();
    let mut lines: BTreeMap<String, Vec<Found>> = BTreeMap::new();
    for relation in &elements.relations {
        let Some((name, service)) = served(&relation.tags) else {
            continue;
        };
        let hours = relation
            .tags
            .get("opening_hours")
            .and_then(|text| hours(text));
        let is_always = hours.is_none();
        for chain in chains(relation, &ways) {
            let way = known.entry(chain).or_insert_with_key(|chain| {
                let drawn: Vec<DVec2> = chain
                    .iter()
                    .filter_map(|node| ground.at.get(node).copied())
                    .collect();
                laid(plain, &drawn)
            });
            let Some(way) = way.clone() else { continue };
            let stops = stops(plain, &way, relation, &ways, &tags, ground);
            let line = Line {
                name: name.clone(),
                service,
                way,
                stops,
                every: every(&relation.tags),
                hours,
                share: 1,
                riders: None,
            };
            merge(
                lines.entry(name.clone()).or_default(),
                Found { line, is_always },
            );
        }
    }
    for found in lines.into_values() {
        let mut found: Vec<Line> = found.into_iter().map(|one| one.line).collect();
        // The buses of a line take turns on the ways it has in one direction.
        let shares: Vec<u32> = found
            .iter()
            .map(|line| {
                let meets = |other: &&Line| other.way.iter().any(|link| line.way.contains(link));
                found.iter().filter(meets).count() as u32
            })
            .collect();
        for (line, share) in found.iter_mut().zip(shares) {
            line.share = share;
        }
        plain.lines.extend(found);
    }
}

/// Adds a way to those of its line, or to the one it is a piece of.
fn merge(all: &mut Vec<Found>, new: Found) {
    let holds = |long: &[LinkId], short: &[LinkId]| long.windows(short.len()).any(|w| w == short);
    for old in all.iter_mut() {
        let (longer, shorter) = if holds(&old.line.way, &new.line.way) {
            (&old.line, &new.line)
        } else if holds(&new.line.way, &old.line.way) {
            (&new.line, &old.line)
        } else {
            continue;
        };
        let line = Line {
            stops: if longer.stops.is_empty() && longer.way == shorter.way {
                shorter.stops.clone()
            } else {
                longer.stops.clone()
            },
            service: old.line.service.min(new.line.service),
            every: old.line.every.or(new.line.every),
            hours: if old.is_always || new.is_always {
                None
            } else {
                let both = old.line.hours.zip(new.line.hours);
                both.map(|([a, b], [c, d])| [a.min(c), b.max(d)])
            },
            ..longer.clone()
        };
        old.is_always |= new.is_always;
        old.line = line;
        return;
    }
    all.push(new);
}

/// The name of a line that people ride through town by day, and what it is for. Coaches from city
/// to city, night buses and those that come only when called are left out.
fn served(tags: &OsmTags) -> Option<(String, Service)> {
    let get = |key: &str| tags.get(key).map(String::as_str);
    if get("type") != Some("route") || !matches!(get("route"), Some("bus" | "trolleybus")) {
        return None;
    }
    let name = get("ref").or_else(|| get("name"))?.trim().to_owned();
    let about = [get("name"), get("network"), get("operator"), get("note")];
    let says = |word: &str| {
        let texts = about.iter().flatten();
        texts
            .map(|text| text.to_lowercase())
            .any(|text| text.contains(word))
    };
    let starts = |letters: &str| {
        let rest = name.trim_start_matches(|letter: char| letters.contains(letter));
        rest.len() < name.len() && rest.starts_with(|digit: char| digit.is_ascii_digit())
    };
    let is_far = matches!(get("service"), Some("long_distance" | "tourism" | "night"))
        || says("flixbus")
        || says("blablacar");
    let is_nightly =
        get("by_night") == Some("only") || says("nacht") || says("night") || starts("N");
    let is_called = get("on_demand") == Some("yes")
        || get("bus") == Some("on_demand")
        || ["taxi", "anruf", "rufbus"].into_iter().any(says);
    if is_far || is_nightly || is_called {
        return None;
    }
    let number: Option<u32> = name.parse().ok();
    let service = if says("schul") || starts("E") {
        Service::School
    } else if matches!(get("service"), Some("regional" | "express"))
        || starts("SXRDB")
        || number.is_some_and(|number| number >= 100)
    {
        Service::Regional
    } else {
        Service::City
    };
    Some((name, service))
}

/// Seconds between two buses, where the map says it: in minutes, or as hours, minutes and seconds.
fn every(tags: &OsmTags) -> Option<f64> {
    let text = tags.get("interval").or_else(|| tags.get("headway"))?;
    let parts: Vec<f64> = text
        .split(':')
        .map(|part| part.trim().parse().ok())
        .collect::<Option<_>>()?;
    let seconds = match parts[..] {
        [minutes] => 60.0 * minutes,
        [hours, minutes] => 3600.0 * hours + 60.0 * minutes,
        [hours, minutes, seconds] => 3600.0 * hours + 60.0 * minutes + seconds,
        _ => return None,
    };
    (60.0..=14_400.0).contains(&seconds).then_some(seconds)
}

/// The seconds of the day from the first to the last time that opening hours name.
fn hours(text: &str) -> Option<[u64; 2]> {
    let times: Vec<u64> = text
        .split(|sign: char| !(sign.is_ascii_digit() || sign == ':'))
        .filter_map(|time| {
            let (hours, minutes) = time.split_once(':')?;
            Some(3600 * hours.parse::<u64>().ok()? + 60 * minutes.parse::<u64>().ok()?)
        })
        .collect();
    let (first, last) = (*times.iter().min()?, *times.iter().max()?);
    // Past midnight, or a single time: nothing to be sure of.
    let mut spans = times.chunks(2);
    spans
        .all(|span| span.len() == 2 && span[0] < span[1])
        .then_some([first, last])
}

/// The pieces of road of a relation, joined end to end in the direction they are driven. Where one
/// is not in the file, another chain begins.
fn chains(relation: &OsmRelation, ways: &HashMap<i64, &OsmWay>) -> Vec<Vec<i64>> {
    let mut chains: Vec<Vec<i64>> = Vec::new();
    // How many pieces the last chain has, and the nodes of a roundabout at its end.
    let (mut pieces, mut ring) = (0, None::<Vec<i64>>);
    let is_road = |way: &&&OsmWay| {
        way.tags.contains_key("highway")
            && way
                .tags
                .get("highway")
                .is_none_or(|kind| kind != "platform")
            && way.nodes.len() > 1
    };
    for member in &relation.members {
        if member.kind != OsmElementKind::Way || member.role.starts_with("platform") {
            continue;
        }
        let Some(way) = ways.get(&member.id).filter(is_road) else {
            pieces = 0;
            continue;
        };
        let (first, last) = (way.nodes[0], way.nodes[way.nodes.len() - 1]);
        if pieces > 0 {
            let chain = chains.last_mut().expect("it has pieces");
            // Out of the roundabout where this one meets it.
            if let Some(ring) = ring.take()
                && let Some(out) = ring.iter().position(|node| [first, last].contains(node))
            {
                chain.extend(&ring[1..=out.max(1)]);
            }
            let end = chain[chain.len() - 1];
            if pieces == 1 && ![first, last].contains(&end) && [first, last].contains(&chain[0]) {
                chain.reverse();
            }
            let end = chain[chain.len() - 1];
            let next: Option<Vec<i64>> = if first == last {
                way.nodes.iter().position(|node| *node == end).map(|at| {
                    let count = way.nodes.len() - 1;
                    ring = Some(
                        (0..=count)
                            .map(|step| way.nodes[(at + step) % count])
                            .collect(),
                    );
                    Vec::new()
                })
            } else if first == end {
                Some(way.nodes[1..].to_vec())
            } else if last == end {
                Some(way.nodes.iter().rev().skip(1).copied().collect())
            } else {
                None
            };
            if let Some(next) = next {
                chain.extend(next);
                pieces += 1;
                continue;
            }
        }
        let mut nodes = way.nodes.clone();
        if way.tags.get("oneway").is_some_and(|word| word == "-1") || member.role == "backward" {
            nodes.reverse();
        }
        chains.push(nodes);
        (pieces, ring) = (1, None);
    }
    chains.retain(|chain| chain.len() > 1);
    chains
}

/// The links a line takes that is drawn so, if it is long enough and the network has its roads.
fn laid(plain: &Plain, drawn: &[DVec2]) -> Option<Vec<LinkId>> {
    if drawn.len() < 2 || length(drawn) < SHORTEST {
        return None;
    }
    let low = drawn.iter().copied().fold(DVec2::MAX, DVec2::min) - DVec2::splat(BESIDE);
    let high = drawn.iter().copied().fold(DVec2::MIN, DVec2::max) + DVec2::splat(BESIDE);
    // Whether a place lies on the line, and how far along.
    let on_it = |at: DVec2, to: DVec2| -> Option<f64> {
        let mut run = 0.0;
        let mut best: Option<(f64, f64)> = None;
        for pair in drawn.windows(2) {
            let (step, long) = (pair[1] - pair[0], pair[0].distance(pair[1]));
            if long > 0.0 && step.dot(to) > 0.7 * long {
                let share = ((at - pair[0]).dot(step) / (long * long)).clamp(0.0, 1.0);
                let apart = at.distance(pair[0] + step * share);
                if apart < best.map_or(BESIDE, |(near, _)| near) {
                    best = Some((apart, run + share * long));
                }
            }
            run += long;
        }
        best.map(|(_, run)| run)
    };
    let is_open = |link: LinkId| plain.links[link].takes(Kind::Bus);
    // The part of each link that lies on the line, and where along it.
    let mut parts = vec![0.0; plain.links.len()];
    let mut runs = vec![f64::MAX; plain.links.len()];
    for (id, link) in plain.links.iter().enumerate() {
        let is_near = link
            .path
            .iter()
            .any(|at| at.cmpge(low).all() && at.cmple(high).all());
        if !is_open(id) || !is_near {
            continue;
        }
        let long = length(&link.path);
        let count = (long / STEP).ceil().max(2.0) as usize;
        let mut found: Vec<f64> = (0..count)
            .filter_map(|step| {
                let (at, to) = along(&link.path, long * (step as f64 + 0.5) / count as f64);
                on_it(at, to)
            })
            .collect();
        parts[id] = found.len() as f64 / count as f64;
        found.sort_by(f64::total_cmp);
        if let Some(middle) = found.get(found.len() / 2).filter(|_| parts[id] >= KNOWN) {
            runs[id] = *middle;
        }
    }
    let there = |id: &usize| runs[*id] < f64::MAX;
    let order = |a: &usize, b: &usize| runs[*a].total_cmp(&runs[*b]);
    let from = (0..runs.len()).filter(there).min_by(order)?;
    let to = (0..runs.len()).filter(there).max_by(order)?;
    // The way from the first to the last on which least is off the line.
    let price = |id: LinkId| {
        let long = plain.links[id].length;
        ((long * (0.02 + 4.0 * (1.0 - parts[id])) + 1.0) * 1000.0) as u64
    };
    let mut best = vec![u64::MAX; runs.len()];
    let mut before = vec![usize::MAX; runs.len()];
    let mut open = BinaryHeap::from([std::cmp::Reverse((0, from))]);
    best[from] = 0;
    while let Some(std::cmp::Reverse((spent, link))) = open.pop() {
        if spent > best[link] {
            continue;
        }
        for next in plain.onward[link]
            .iter()
            .copied()
            .filter(|next| is_open(*next))
        {
            let sum = spent + price(next);
            if sum < best[next] {
                best[next] = sum;
                before[next] = link;
                open.push(std::cmp::Reverse((sum, next)));
            }
        }
    }
    if best[to] == u64::MAX {
        return None;
    }
    let mut way = vec![to];
    while way[way.len() - 1] != from {
        way.push(before[way[way.len() - 1]]);
    }
    way.reverse();
    let long: f64 = way.iter().map(|link| plain.links[*link].length).sum();
    let known: f64 = way
        .iter()
        .map(|link| plain.links[*link].length * parts[*link])
        .sum();
    (long >= SHORTEST && known >= KNOWN * long).then_some(way)
}

/// Where a line stops on its way: where the map says the bus stands, or else beside the platforms.
fn stops(
    plain: &Plain,
    way: &[LinkId],
    relation: &OsmRelation,
    ways: &HashMap<i64, &OsmWay>,
    tags: &HashMap<i64, &OsmTags>,
    ground: &Ground,
) -> Vec<Stop> {
    let begins: Vec<f64> = way
        .iter()
        .scan(0.0, |run, link| {
            *run += plain.links[*link].length;
            Some(*run - plain.links[*link].length)
        })
        .collect();
    // Metres along the way, the leg and metres along that.
    let mut found: Vec<(f64, Stop)> = Vec::new();
    for wanted in ["stop", "platform"] {
        for member in &relation.members {
            let is_stop = member.role.starts_with(wanted)
                || (wanted == "stop"
                    && member.role.is_empty()
                    && member.kind == OsmElementKind::Node);
            if !is_stop {
                continue;
            }
            let (at, tags) = match member.kind {
                OsmElementKind::Node => (
                    ground.at.get(&member.id).copied(),
                    tags.get(&member.id).copied(),
                ),
                OsmElementKind::Way => {
                    let Some(way) = ways.get(&member.id) else {
                        continue;
                    };
                    let nodes = way.nodes.iter().filter_map(|node| ground.at.get(node));
                    let count = nodes.clone().count().max(1) as f64;
                    (Some(nodes.sum::<DVec2>() / count), Some(&way.tags))
                }
                OsmElementKind::Relation => continue,
            };
            let Some(place) = at else { continue };
            let near = (0..way.len())
                .map(|leg| {
                    let link = &plain.links[way[leg]];
                    let (apart, run) = nearest(&link.path, place);
                    (apart, leg, run / length(&link.path).max(0.1) * link.length)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let Some((_, leg, at)) = near.filter(|(apart, ..)| *apart < REACH) else {
                continue;
            };
            let run = begins[leg] + at;
            if found.iter().any(|(other, _)| (other - run).abs() < SAME) {
                continue;
            }
            // All of the bus on the road, and before the junction.
            let long = plain.links[way[leg]].length;
            let at = at.max(Kind::Bus.length() + 1.0).min(long - 1.0).max(1.0);
            let name = tags
                .and_then(|tags| tags.get("name"))
                .cloned()
                .unwrap_or_default();
            found.push((run, Stop { name, leg, at }));
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Two that were moved onto the same place.
    let mut stops: Vec<Stop> = found.into_iter().map(|(_, stop)| stop).collect();
    stops.dedup_by(|b, a| a.leg == b.leg && b.at - a.at < SAME / 2.0);
    stops
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::DISTRICTS;

    fn read(pairs: &[(&str, &str)]) -> OsmTags {
        let pairs = pairs.iter();
        pairs
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn a_line_is_known_by_its_tags_and_coaches_and_night_buses_are_not_taken() {
        let of = |pairs: &[(&str, &str)]| {
            let mut all = vec![("type", "route"), ("route", "bus")];
            all.extend(pairs);
            served(&read(&all))
        };
        assert_eq!(of(&[("ref", "9")]), Some(("9".into(), Service::City)));
        assert_eq!(
            of(&[("ref", "S90")]),
            Some(("S90".into(), Service::Regional))
        );
        assert_eq!(
            of(&[("ref", "552")]),
            Some(("552".into(), Service::Regional))
        );
        assert_eq!(of(&[("ref", "E10")]), Some(("E10".into(), Service::School)));
        assert_eq!(of(&[("ref", "N81")]), None);
        assert_eq!(of(&[("ref", "031"), ("network", "Flixbus")]), None);
        assert_eq!(of(&[("ref", "T80"), ("name", "TaxiBus T80")]), None);
    }

    #[test]
    fn what_the_map_says_about_when_a_line_runs_is_read() {
        assert_eq!(every(&read(&[("interval", "00:10:00")])), Some(600.0));
        assert_eq!(every(&read(&[("interval", "20")])), Some(1200.0));
        assert_eq!(every(&read(&[("interval", "often")])), None);
        let school = hours("Mo-Fr 07:02-07:54; PH,SH off");
        assert_eq!(school, Some([7 * 3600 + 120, 7 * 3600 + 54 * 60]));
        assert_eq!(hours("Mo-Su 05:00-01:00"), None);
    }

    #[test]
    fn the_lines_of_the_districts_are_found_with_their_stops() {
        for bundled in DISTRICTS {
            let network = &bundled.open().network;
            let lines = &network.plain.lines;
            assert!(lines.len() > 1, "{}: {} lines", bundled.id, lines.len());
            for line in lines {
                assert!(line.is_open(network), "{}: line {}", bundled.id, line.name);
                assert!(
                    line.stops
                        .is_sorted_by_key(|stop| (stop.leg, stop.at as u64))
                );
            }
            assert!(lines.iter().map(|line| line.stops.len()).sum::<usize>() > 5);
        }
    }
}
