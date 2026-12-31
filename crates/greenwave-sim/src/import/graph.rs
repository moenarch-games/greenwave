//! Junctions and the links between them.
//!
//! OpenStreetMap draws a large junction as many nodes: one for each pair of carriageways that
//! cross, others for the signals before it. Here they become one junction, and what may be driven
//! through it follows from the ways inside and the turn restrictions.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use geo_io_osm::{OsmElementKind, OsmElements};
use glam::DVec2;

use super::Ground;
use super::tags::{self, Course, Road};
use crate::geometry::{self, bend, cut, heading, length, nearest, side};
use crate::network::{Class, Gate, Lane, Link, Plain, Sign, Use};

/// Nodes of one junction lie nearer to each other than this along a road.
const NEAR: f64 = 17.0;
/// Metres of road there are at least between two junctions that stay two.
const ROOM: f64 = 13.0;
/// The same where there are signals, which only large junctions have.
const NEAR_SIGNALS: f64 = 32.0;
/// No junction is wider.
const WIDEST: f64 = 75.0;
/// A signal stands at most so far before its junction.
const SIGNAL_REACH: f64 = 45.0;
/// What is kept of a road that leads out of the district.
const TAIL: f64 = 260.0;
const FAST_TAIL: f64 = 600.0;
/// Two halves of one road that end so near each other are one way out.
const SAME_GATE: f64 = 70.0;

/// A stretch of road between two nodes where something happens.
#[derive(Clone, Debug)]
struct Edge {
    a: usize,
    b: usize,
    path: Vec<DVec2>,
    /// The nodes on the way, with how far along they are.
    nodes: Vec<(i64, f64)>,
    road: Road,
    /// The ways at both ends, for the turn restrictions.
    way_a: i64,
    way_b: i64,
    sign_there: Option<Sign>,
    sign_back: Option<Sign>,
}

impl Edge {
    fn turned(self) -> Self {
        let long = length(&self.path);
        Self {
            a: self.b,
            b: self.a,
            path: self.path.into_iter().rev().collect(),
            nodes: self
                .nodes
                .into_iter()
                .rev()
                .map(|(node, at)| (node, long - at))
                .collect(),
            road: self.road.turned(),
            way_a: self.way_b,
            way_b: self.way_a,
            sign_there: self.sign_back,
            sign_back: self.sign_there,
        }
    }

    fn other(&self, end: usize) -> usize {
        if self.a == end { self.b } else { self.a }
    }
}

struct Web {
    /// The OpenStreetMap node of each key node.
    ids: Vec<i64>,
    at: Vec<DVec2>,
    edges: Vec<Edge>,
    /// The edges at each key node.
    ends: Vec<Vec<usize>>,
}

impl Web {
    fn connect(&mut self) {
        self.ends = vec![Vec::new(); self.at.len()];
        for (id, edge) in self.edges.iter().enumerate() {
            self.ends[edge.a].push(id);
            if edge.b != edge.a {
                self.ends[edge.b].push(id);
            }
        }
    }

    /// Whether ways meet at the node, rather than one only going on.
    fn is_fork(&self, node: usize) -> bool {
        self.ends[node]
            .iter()
            .filter(|edge| self.edges[**edge].road.for_cars())
            .count()
            > 2
            || self.ends[node].len() > 2
    }
}

pub fn network(elements: &OsmElements, ground: &Ground) -> Result<Plain, String> {
    let mut web = web(elements, ground);
    if web.edges.is_empty() {
        return Err("There are no roads in this file.".into());
    }
    keep_largest(&mut web);
    prune(&mut web);
    join_pieces(&mut web, elements);
    let signals = signal_nodes(&web, elements);
    let cluster = clusters(&web, &signals);
    Ok(assemble(&web, elements, &cluster, &signals))
}

fn web(elements: &OsmElements, ground: &Ground) -> Web {
    let mut roads: Vec<(i64, Vec<i64>, Road)> = Vec::new();
    for way in &elements.ways {
        if let Some(road) = tags::road(&way.tags) {
            // Where the extract lacks a node, the way ends.
            for part in way.nodes.split(|node| !ground.at.contains_key(node)) {
                if part.len() > 1 {
                    roads.push((way.id, part.to_vec(), road.clone()));
                }
            }
        }
    }
    beside_roads(&mut roads, ground);

    let mut uses: HashMap<i64, usize> = HashMap::new();
    for (_, nodes, _) in &roads {
        for (index, node) in nodes.iter().enumerate() {
            let is_end = index == 0 || index == nodes.len() - 1;
            *uses.entry(*node).or_default() += if is_end { 2 } else { 1 };
        }
    }
    let signs: HashMap<i64, (Sign, Option<bool>)> = elements
        .nodes
        .iter()
        .filter_map(|node| Some((node.id, tags::sign(&node.tags)?)))
        .collect();
    let mut web = Web {
        ids: Vec::new(),
        at: Vec::new(),
        edges: Vec::new(),
        ends: Vec::new(),
    };
    let mut keys: HashMap<i64, usize> = HashMap::new();
    for (way, nodes, road) in roads {
        let mut begun = 0;
        for index in 1..nodes.len() {
            if uses[&nodes[index]] < 2 {
                continue;
            }
            let part = &nodes[begun..=index];
            begun = index;
            let path: Vec<DVec2> = part.iter().map(|node| ground.at[node]).collect();
            if length(&path) < 0.1 {
                continue;
            }
            let mut key = |node: i64| {
                *keys.entry(node).or_insert_with(|| {
                    web.ids.push(node);
                    web.at.push(ground.at[&node]);
                    web.at.len() - 1
                })
            };
            let (a, b) = (key(part[0]), key(part[part.len() - 1]));
            let mut run = 0.0;
            let mut along = Vec::new();
            let (mut sign_there, mut sign_back) = (None, None);
            for (step, node) in part.iter().enumerate() {
                if step > 0 {
                    run += path[step - 1].distance(path[step]);
                }
                along.push((*node, run));
                if let Some((sign, with)) = signs.get(node) {
                    // Without a direction it speaks to those who reach the nearer end.
                    if with.unwrap_or(2 * step >= part.len()) {
                        sign_there = Some(*sign);
                    } else {
                        sign_back = Some(*sign);
                    }
                }
            }
            web.edges.push(Edge {
                a,
                b,
                path,
                nodes: along,
                road: road.clone(),
                way_a: way,
                way_b: way,
                sign_there,
                sign_back,
            });
        }
    }
    web.connect();
    web
}

/// A cycle path drawn beside a road is that road's own track: it gets a lane, and the path goes.
fn beside_roads(roads: &mut Vec<(i64, Vec<i64>, Road)>, ground: &Ground) {
    const BESIDE: f64 = 16.0;
    let lines: Vec<Vec<DVec2>> = roads
        .iter()
        .map(|(_, nodes, _)| nodes.iter().map(|node| ground.at[node]).collect())
        .collect();
    let boxes: Vec<(DVec2, DVec2)> = lines
        .iter()
        .map(|line| {
            let low = line.iter().copied().fold(DVec2::MAX, DVec2::min);
            let high = line.iter().copied().fold(DVec2::MIN, DVec2::max);
            (low - DVec2::splat(BESIDE), high + DVec2::splat(BESIDE))
        })
        .collect();
    let mut gone = vec![false; roads.len()];
    let mut tracks: Vec<(usize, bool)> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if roads[index].2.for_cars() {
            continue;
        }
        let long = length(line);
        let samples = (long / 8.0).ceil().max(2.0) as usize;
        // How many samples lie beside each road, on which side of it.
        let mut beside: BTreeMap<(usize, bool), usize> = BTreeMap::new();
        let mut covered = 0;
        for sample in 0..=samples {
            let (at, to) = geometry::along(line, long * sample as f64 / samples as f64);
            let mut best: Option<(f64, usize, bool)> = None;
            for (other, path) in lines.iter().enumerate() {
                let (low, high) = boxes[other];
                if !roads[other].2.for_cars() || at.cmplt(low).any() || at.cmpgt(high).any() {
                    continue;
                }
                let (apart, run) = nearest(path, at);
                let (foot, along) = geometry::along(path, run);
                if apart < best.map_or(BESIDE, |(near, ..)| near) && along.dot(to).abs() > 0.88 {
                    best = Some((apart, other, side(along).dot(at - foot) > 0.0));
                }
            }
            if let Some((_, other, right)) = best {
                *beside.entry((other, right)).or_default() += 1;
                covered += 1;
            }
        }
        if covered * 10 >= (samples + 1) * 6 {
            gone[index] = true;
            tracks.extend(
                beside
                    .iter()
                    .filter(|(_, count)| **count > 1)
                    .map(|(at, _)| *at),
            );
        }
    }
    for (road, right) in tracks {
        let road = &mut roads[road].2;
        let course = match (right, road.back.is_some()) {
            (true, _) => &mut road.there,
            (false, true) => &mut road.back,
            // Left of a one-way carriageway: the track of the other one, if of any.
            (false, false) => continue,
        };
        if let Some(course) = course
            && course.lanes.iter().all(|lane| lane.of != Use::Bicycles)
        {
            course.lanes.insert(0, Lane::track());
            course.cycling = true;
        }
    }
    let mut index = 0;
    roads.retain(|_| {
        index += 1;
        !gone[index - 1]
    });
}

fn keep_largest(web: &mut Web) {
    let mut part = vec![usize::MAX; web.at.len()];
    let mut sizes: Vec<f64> = Vec::new();
    for start in 0..web.at.len() {
        if part[start] != usize::MAX {
            continue;
        }
        let mut size = 0.0;
        let mut open = vec![start];
        part[start] = sizes.len();
        while let Some(node) = open.pop() {
            for edge in &web.ends[node] {
                let edge = &web.edges[*edge];
                size += if edge.road.for_cars() {
                    length(&edge.path)
                } else {
                    0.0
                };
                let next = edge.other(node);
                if part[next] == usize::MAX {
                    part[next] = sizes.len();
                    open.push(next);
                }
            }
        }
        sizes.push(size);
    }
    let largest = (0..sizes.len()).fold(0, |best, index| {
        if sizes[index] > sizes[best] {
            index
        } else {
            best
        }
    });
    web.edges.retain(|edge| part[edge.a] == largest);
    web.connect();
}

/// Cycle paths that end in the grass lead nobody anywhere.
fn prune(web: &mut Web) {
    loop {
        let ends = &web.ends;
        let before = web.edges.len();
        web.edges.retain(|edge| {
            edge.road.for_cars() || (ends[edge.a].len() > 1 && ends[edge.b].len() > 1)
        });
        web.connect();
        if web.edges.len() == before {
            return;
        }
    }
}

/// Makes one piece of two that meet where nothing changes.
fn join_pieces(web: &mut Web, elements: &OsmElements) {
    let vias: HashSet<i64> = elements
        .relations
        .iter()
        .flat_map(|relation| &relation.members)
        .filter(|member| member.role == "via" && member.kind == OsmElementKind::Node)
        .map(|member| member.id)
        .collect();
    let mut gone = vec![false; web.edges.len()];
    for node in 0..web.at.len() {
        let [first, second] = web.ends[node][..] else {
            continue;
        };
        if first == second || vias.contains(&web.ids[node]) {
            continue;
        }
        let turn = |edge: &Edge, wanted_end: bool| {
            if (edge.b == node) == wanted_end {
                edge.clone()
            } else {
                edge.clone().turned()
            }
        };
        if web.edges[first].a == web.edges[first].b || web.edges[second].a == web.edges[second].b {
            continue;
        }
        let one = turn(&web.edges[first], true);
        let two = turn(&web.edges[second], false);
        if !one.road.goes_on(&two.road)
            || one.a == two.b
            || one.sign_there.is_some()
            || two.sign_back.is_some()
        {
            continue;
        }
        let long = length(&one.path);
        let mut path = one.path;
        path.extend(&two.path[1..]);
        let mut nodes = one.nodes;
        nodes.extend(two.nodes[1..].iter().map(|(id, at)| (*id, at + long)));
        let joined = Edge {
            a: one.a,
            b: two.b,
            path,
            nodes,
            road: Road {
                room: one.road.narrower(&two.road),
                walking: one.road.walking && two.road.walking,
                ..two.road
            },
            way_a: one.way_a,
            way_b: two.way_b,
            sign_there: two.sign_there,
            sign_back: one.sign_back,
        };
        for end in &mut web.ends[joined.b] {
            if *end == second {
                *end = first;
            }
        }
        web.ends[node].clear();
        web.edges[first] = joined;
        gone[second] = true;
    }
    let mut index = 0;
    web.edges.retain(|_| {
        index += 1;
        !gone[index - 1]
    });
    web.connect();
}

/// The key nodes where signals work: those with one, and those one stands before.
fn signal_nodes(web: &Web, elements: &OsmElements) -> BTreeSet<usize> {
    let posts: HashMap<i64, bool> = elements
        .nodes
        .iter()
        .filter(|node| tags::is_signal(&node.tags))
        .map(|node| (node.id, tags::is_for_walkers(&node.tags)))
        .collect();
    let mut found = BTreeSet::new();
    for edge in &web.edges {
        if !edge.road.for_cars() {
            continue;
        }
        let long = length(&edge.path);
        for (node, at) in &edge.nodes {
            let Some(for_walkers) = posts.get(node) else {
                continue;
            };
            let reach = if *for_walkers {
                SIGNAL_REACH / 2.0
            } else {
                SIGNAL_REACH
            };
            let from_a = nearest_fork(web, edge.a, *at, reach);
            let from_b = nearest_fork(web, edge.b, long - at, reach);
            let best = [from_a, from_b]
                .into_iter()
                .flatten()
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            found.extend(best.map(|(_, node)| node));
        }
    }
    found
}

/// The nearest junction of roads from `node` on, `run` metres being gone already.
fn nearest_fork(web: &Web, node: usize, run: f64, reach: f64) -> Option<(f64, usize)> {
    let mut open = VecDeque::from([(run, node)]);
    let mut seen = HashSet::from([node]);
    let mut best: Option<(f64, usize)> = None;
    while let Some((run, node)) = open.pop_front() {
        if run > best.map_or(reach, |(run, _)| run) {
            continue;
        }
        let cars = web.ends[node]
            .iter()
            .filter(|edge| web.edges[**edge].road.for_cars());
        if cars.clone().count() > 2 {
            best = Some((run, node));
            continue;
        }
        for edge in cars {
            let edge = &web.edges[*edge];
            let next = edge.other(node);
            if seen.insert(next) {
                open.push_back((run + length(&edge.path), next));
            }
        }
    }
    best
}

/// Which junction each key node belongs to.
fn clusters(web: &Web, signals: &BTreeSet<usize>) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..web.at.len()).collect();
    fn root(parent: &mut [usize], mut node: usize) -> usize {
        while parent[node] != node {
            parent[node] = parent[parent[node]];
            node = parent[node];
        }
        node
    }
    let mut bounds: Vec<(DVec2, DVec2)> = web.at.iter().map(|at| (*at, *at)).collect();
    let on_ring: HashSet<usize> = web
        .edges
        .iter()
        .filter(|edge| edge.road.ring)
        .flat_map(|edge| [edge.a, edge.b])
        .collect();
    let mut order: Vec<(f64, usize)> = web
        .edges
        .iter()
        .enumerate()
        .map(|(id, edge)| (length(&edge.path), id))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut unite = |parent: &mut Vec<usize>, edge: &Edge| {
        let (a, b) = (root(parent, edge.a), root(parent, edge.b));
        let (low, high) = (bounds[a].0.min(bounds[b].0), bounds[a].1.max(bounds[b].1));
        if a == b || low.distance(high) > WIDEST {
            return false;
        }
        let (a, b) = (a.min(b), a.max(b));
        parent[b] = a;
        bounds[a] = (low, high);
        true
    };
    let near: Vec<(f64, usize)> = order
        .into_iter()
        .filter(|(_, id)| {
            let edge = &web.edges[*id];
            !on_ring.contains(&edge.a) && !on_ring.contains(&edge.b)
        })
        .collect();
    for (long, id) in &near {
        let edge = &web.edges[*id];
        let forks = web.is_fork(edge.a) && web.is_fork(edge.b);
        let reach = if edge.road.class <= Class::Trunk {
            6.0
        } else if !forks {
            // Where a road only changes its lanes, that is the junction's own if it is this near.
            9.0
        } else if signals.contains(&edge.a) || signals.contains(&edge.b) {
            NEAR_SIGNALS
        } else {
            NEAR
        };
        if *long <= reach {
            unite(&mut parent, edge);
        }
    }
    // Between two junctions a car has to fit, or it stands in both. The larger a junction gets,
    // the further off its roads begin.
    loop {
        let cluster: Vec<usize> = (0..web.at.len())
            .map(|node| root(&mut parent, node))
            .collect();
        let large = large(&cluster);
        let mut has_grown = false;
        for (long, id) in &near {
            let edge = &web.edges[*id];
            if cluster[edge.a] == cluster[edge.b] || edge.road.class <= Class::Trunk {
                continue;
            }
            let is_junction = |node: usize| web.is_fork(node) || large[node];
            let room = if is_junction(edge.a) && is_junction(edge.b) {
                ROOM
            } else {
                6.0
            };
            let own = |node| trim(web, &large, *id, node);
            if long - own(edge.a) - own(edge.b) < room {
                has_grown |= unite(&mut parent, edge);
            }
        }
        if !has_grown {
            return cluster;
        }
    }
}

/// Whether each node's junction has other nodes too.
fn large(cluster: &[usize]) -> Vec<bool> {
    let mut nodes = vec![0_usize; cluster.len()];
    for one in cluster {
        nodes[*one] += 1;
    }
    cluster.iter().map(|one| nodes[*one] > 1).collect()
}

/// Turn restrictions: at a node, coming by a way, which ways are forbidden or the only ones.
#[derive(Default)]
struct Rules {
    forbidden: HashSet<(i64, i64, i64)>,
    only: HashMap<(i64, i64), i64>,
}

impl Rules {
    fn new(elements: &OsmElements) -> Self {
        let mut rules = Self::default();
        for relation in &elements.relations {
            let Some(kind) = relation.tags.get("restriction") else {
                continue;
            };
            let member = |role: &str, kind| {
                relation
                    .members
                    .iter()
                    .find(|member| member.role == role && member.kind == kind)
                    .map(|member| member.id)
            };
            let (Some(from), Some(via), Some(to)) = (
                member("from", OsmElementKind::Way),
                member("via", OsmElementKind::Node),
                member("to", OsmElementKind::Way),
            ) else {
                continue;
            };
            if kind.starts_with("only_") {
                rules.only.insert((from, via), to);
            } else if kind.starts_with("no_") {
                rules.forbidden.insert((from, via, to));
            }
        }
        rules
    }

    fn allow(&self, from: i64, via: i64, to: i64) -> bool {
        !self.forbidden.contains(&(from, via, to))
            && self.only.get(&(from, via)).is_none_or(|only| *only == to)
    }
}

/// A direction of an edge.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Half {
    edge: usize,
    back: bool,
}

fn assemble(
    web: &Web,
    elements: &OsmElements,
    cluster: &[usize],
    signals: &BTreeSet<usize>,
) -> Plain {
    let rules = Rules::new(elements);
    let large = large(cluster);
    let is_inside =
        |edge: &Edge| cluster[edge.a] == cluster[edge.b] && length(&edge.path) < 2.0 * NEAR_SIGNALS;
    let course = |half: Half| -> Option<&Course> {
        let road = &web.edges[half.edge].road;
        if half.back {
            road.back.as_ref()
        } else {
            road.there.as_ref()
        }
    };
    let start = |half: Half| {
        if half.back {
            web.edges[half.edge].b
        } else {
            web.edges[half.edge].a
        }
    };
    let end = |half: Half| {
        if half.back {
            web.edges[half.edge].a
        } else {
            web.edges[half.edge].b
        }
    };
    // How wide the roads at each node are, to know where the junction begins.
    let mut plain = Plain::default();
    let mut numbers: BTreeMap<usize, usize> = BTreeMap::new();
    let mut members: Vec<Vec<usize>> = Vec::new();
    let mut number = |node: usize, plain: &mut Plain, members: &mut Vec<Vec<usize>>| {
        *numbers.entry(cluster[node]).or_insert_with(|| {
            plain.junctions.push(DVec2::ZERO);
            members.push(Vec::new());
            plain.junctions.len() - 1
        })
    };
    let mut link_of: HashMap<Half, usize> = HashMap::new();
    for (id, edge) in web.edges.iter().enumerate() {
        if is_inside(edge) {
            continue;
        }
        let from = number(edge.a, &mut plain, &mut members);
        let to = number(edge.b, &mut plain, &mut members);
        members[from].push(edge.a);
        members[to].push(edge.b);
        let ends = [edge.a, edge.b].map(|node| trim(web, &large, id, node));
        let long = length(&edge.path);
        let most = (long * 0.35).max(0.0);
        let mut path = cut(&edge.path, ends[0].min(most), long - ends[1].min(most));
        // Of a road that leads out only the near part is kept.
        let is_end = |node: usize| web.ends[node].len() == 1;
        let tail = if edge.road.class == Class::Motorway {
            FAST_TAIL
        } else {
            TAIL
        };
        if edge.road.class <= Class::Tertiary && length(&path) > tail {
            let long = length(&path);
            if is_end(edge.a) {
                path = cut(&path, long - tail, long);
            } else if is_end(edge.b) {
                path = cut(&path, 0.0, tail);
            }
        }
        let first = plain.links.len();
        for back in [false, true] {
            let half = Half { edge: id, back };
            let Some(course) = course(half) else { continue };
            let (from, to) = if back { (to, from) } else { (from, to) };
            let mut path = path.clone();
            if back {
                path.reverse();
            }
            link_of.insert(half, plain.links.len());
            plain.links.push(built(edge, back, from, to, path, course));
        }
        if plain.links.len() == first + 2 {
            plain.links[first].opposite = Some(first + 1);
            plain.links[first + 1].opposite = Some(first);
        }
    }
    // A one-way street has another direction too, which nobody may take as yet.
    for (id, edge) in web.edges.iter().enumerate() {
        let halves = [false, true].map(|back| Half { edge: id, back });
        let there = halves.map(|half| link_of.get(&half).copied());
        let (link, half) = match there {
            [Some(link), None] => (link, halves[1]),
            [None, Some(link)] => (link, halves[0]),
            _ => continue,
        };
        if !can_be_turned(web, &plain, id, link) {
            continue;
        }
        let one = &plain.links[link];
        let mut path = one.path.clone();
        path.reverse();
        let none = Course {
            lanes: Vec::new(),
            limit: one.limit,
            cycling: one.cycling,
        };
        let mut other = built(edge, half.back, one.to, one.from, path, &none);
        other.opposite = Some(link);
        plain.links[link].opposite = Some(plain.links.len());
        link_of.insert(half, plain.links.len());
        plain.links.push(other);
    }
    let halves = |node: usize| {
        let both = |edge: &usize| [false, true].map(|back| Half { edge: *edge, back });
        web.ends[node]
            .iter()
            .flat_map(both)
            .filter(|half| start(*half) == node)
            .filter(|half| course(*half).is_some() || link_of.contains_key(half))
            .collect::<Vec<_>>()
    };
    for (junction, nodes) in members.iter_mut().enumerate() {
        nodes.sort_unstable();
        nodes.dedup();
        plain.junctions[junction] =
            nodes.iter().map(|node| web.at[*node]).sum::<DVec2>() / nodes.len() as f64;
    }

    // From the end of each link through the junction to the links that can be reached.
    plain.onward = vec![Vec::new(); plain.links.len()];
    let mut arrivals: Vec<(Half, usize)> =
        link_of.iter().map(|(half, link)| (*half, *link)).collect();
    arrivals.sort_by_key(|(_, link)| *link);
    for (half, link) in arrivals {
        let edge = &web.edges[half.edge];
        let way = if half.back { edge.way_a } else { edge.way_b };
        let mut open = VecDeque::from([(end(half), way, half.edge)]);
        let mut seen = HashSet::new();
        let mut reached = BTreeSet::new();
        while let Some((node, way, by)) = open.pop_front() {
            for next in halves(node) {
                let edge = &web.edges[next.edge];
                let (first, last) = if next.back {
                    (edge.way_b, edge.way_a)
                } else {
                    (edge.way_a, edge.way_b)
                };
                if next.edge == by || !rules.allow(way, web.ids[node], first) {
                    continue;
                }
                if let Some(link) = link_of.get(&next) {
                    reached.insert(*link);
                } else if seen.insert(next) {
                    open.push_back((end(next), last, next.edge));
                }
            }
        }
        let out = heading(&plain.links[link].path, true);
        let back = plain.links[link].opposite;
        let turns_round = |to: &usize| {
            Some(*to) == back || bend(out, heading(&plain.links[*to].path, false)).abs() > 2.75
        };
        let onward: Vec<usize> = reached
            .iter()
            .copied()
            .filter(|to| !turns_round(to))
            .collect();
        plain.onward[link] = if onward
            .iter()
            .any(|to| plain.links[*to].for_cars() || !plain.links[link].for_cars())
        {
            onward
        } else if back.is_some()
            && web.ends[end(half)].len() == 1
            && plain.links[link].class > Class::Tertiary
        {
            // The end of a street: turn round.
            back.into_iter().collect()
        } else {
            reached.into_iter().collect()
        };
    }

    plain.signals = signals
        .iter()
        .filter_map(|node| numbers.get(&cluster[*node]).copied())
        .collect();
    plain.gates = gates(web, &plain, &link_of);
    plain.settle();
    plain
}

/// A direction of an edge as a link.
fn built(
    edge: &Edge,
    back: bool,
    from: usize,
    to: usize,
    path: Vec<DVec2>,
    course: &Course,
) -> Link {
    Link {
        from,
        to,
        length: length(&path).max(4.0),
        path,
        lanes: course.lanes.clone(),
        room: edge.road.room,
        kerb: 0.0,
        pinched: [None; 2],
        narrowed: false,
        limit: course.limit,
        class: edge.road.class,
        name: edge.road.name.clone(),
        opposite: None,
        ring: edge.road.ring,
        cycling: course.cycling,
        walking: edge.road.walking,
        sign: if back {
            edge.sign_back
        } else {
            edge.sign_there
        },
        homes: 0.0,
        jobs: 0.0,
    }
}

/// Whether a one-way road could be driven the other way: it is a street of its own, and neither a
/// slip road, a piece of a roundabout, nor one half of a road whose other half lies beside it.
fn can_be_turned(web: &Web, plain: &Plain, id: usize, link: usize) -> bool {
    const HALVES: f64 = 30.0;
    let edge = &web.edges[id];
    let one = &plain.links[link];
    let leads_out = [edge.a, edge.b]
        .iter()
        .any(|node| web.ends[*node].len() == 1);
    if edge.road.class < Class::Tertiary || edge.road.ring || !one.for_cars() || leads_out {
        return false;
    }
    let (at, to) = geometry::along(&one.path, one.length / 2.0);
    !plain.links.iter().any(|other| {
        let is_half = other.name == one.name && other.opposite.is_none() && other.for_cars();
        is_half && {
            let (apart, run) = nearest(&other.path, at);
            apart < HALVES && geometry::along(&other.path, run).1.dot(to) < -0.8
        }
    })
}

/// How far before `node` a link ends, so that it leaves the junction free.
fn trim(web: &Web, large: &[bool], edge: usize, node: usize) -> f64 {
    let own = heading(&web.edges[edge].path, web.edges[edge].b == node);
    let mut widest: f64 = 0.0;
    let mut others = 0;
    for other in &web.ends[node] {
        if *other == edge {
            continue;
        }
        let other = &web.edges[*other];
        others += 1;
        let across = own.perp_dot(heading(&other.path, other.b == node)).abs();
        let lanes = |course: &Option<Course>| {
            course.as_ref().map_or(0.0, |course| {
                course.lanes.iter().map(Lane::width).sum::<f64>()
            })
        };
        let wide = lanes(&other.road.there) + lanes(&other.road.back);
        widest = widest.max(across * wide / 2.0);
    }
    if others == 0 {
        0.0
    } else if others == 1 && !large[node] {
        1.0
    } else {
        widest + 3.0
    }
}

/// Where the larger roads leave the district.
fn gates(web: &Web, plain: &Plain, link_of: &HashMap<Half, usize>) -> Vec<Gate> {
    let mut gates: Vec<Gate> = Vec::new();
    for (id, edge) in web.edges.iter().enumerate() {
        if edge.road.class > Class::Tertiary {
            continue;
        }
        for (node, into_back) in [(edge.a, false), (edge.b, true)] {
            if web.ends[node].len() != 1 {
                continue;
            }
            let into = link_of
                .get(&Half {
                    edge: id,
                    back: into_back,
                })
                .copied();
            let out = link_of
                .get(&Half {
                    edge: id,
                    back: !into_back,
                })
                .copied();
            let into = into.filter(|link| plain.links[*link].for_cars());
            let out = out.filter(|link| plain.links[*link].for_cars());
            let Some(any) = into.or(out) else { continue };
            let junction = if into.is_some() {
                plain.links[any].from
            } else {
                plain.links[any].to
            };
            gates.push(Gate {
                junction,
                into,
                out,
            });
        }
    }
    // The two carriageways of one road are one way in and out.
    let place = |gate: &Gate| match (gate.into, gate.out) {
        (Some(link), _) => plain.links[link].path[0],
        (_, Some(link)) => plain.links[link].path[plain.links[link].path.len() - 1],
        _ => DVec2::MAX,
    };
    let mut index = 0;
    while index < gates.len() {
        if gates[index].into.is_some() != gates[index].out.is_some() {
            let half = gates[index].clone();
            let other = (index + 1..gates.len()).find(|other| {
                let other = &gates[*other];
                other.into.is_some() != other.out.is_some()
                    && other.into.is_some() != half.into.is_some()
                    && place(other).distance(place(&half)) < SAME_GATE
            });
            if let Some(other) = other {
                let other = gates.remove(other);
                gates[index].into = half.into.or(other.into);
                gates[index].out = half.out.or(other.out);
            }
        }
        index += 1;
    }
    gates
}
