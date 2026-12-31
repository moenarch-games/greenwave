//! What a stop costs, how fast each kind gets going, how many a green lets through, and what
//! timing signals in a row to each other is worth: `motion [DISTRICT|FILE.osm…]`.
//!
//! Everything is looked at from outside, as somebody with a watch at the kerb would.
use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::Arc;

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::engineer::signals;
use greenwave_sim::import;
use greenwave_sim::network::{Control, Way};
use greenwave_sim::plan::{Command, District, Plan};
use greenwave_sim::scenario::Bundled;
use greenwave_sim::signal::Light;
use greenwave_sim::trial::run;
use greenwave_sim::vehicle::{Kind, Place, TICKS_PER_SECOND};
use greenwave_sim::world::World;

/// Metres in a thousandth of a degree of latitude.
const STEP: f64 = 111.195;

/// A straight road with `count` signals `apart` metres from each other, a side road at each.
fn corridor(count: u32, apart: f64) -> Arc<District> {
    let (mut nodes, mut ways, mut main) = (String::new(), String::new(), String::new());
    let mut node = |id: u32, x: f64, y: f64, tags: &str| {
        let (lon, lat) = (x / STEP / 1000.0, y / STEP / 1000.0);
        writeln!(
            nodes,
            r#"<node id="{id}" lon="{lon:.7}" lat="{lat:.7}">{tags}</node>"#
        )
        .unwrap();
    };
    let last = f64::from(count - 1) * apart + 500.0;
    node(1, -500.0, 0.0, "");
    node(2, last, 0.0, "");
    main.push_str(r#"<nd ref="1"/>"#);
    for index in 0..count {
        let (x, id) = (f64::from(index) * apart, 10 + 3 * index);
        node(id, x, 0.0, r#"<tag k="highway" v="traffic_signals"/>"#);
        node(id + 1, x, 400.0, "");
        node(id + 2, x, -400.0, "");
        write!(main, r#"<nd ref="{id}"/>"#).unwrap();
        write!(
            ways,
            r#"<way id="{id}"><nd ref="{}"/><nd ref="{id}"/><nd ref="{}"/><tag k="highway" v="secondary"/><tag k="name" v="Side {index}"/><tag k="maxspeed" v="50"/></way>"#,
            id + 1,
            id + 2
        )
        .unwrap();
    }
    main.push_str(r#"<nd ref="2"/>"#);
    let text = format!(
        r#"<?xml version="1.0"?><osm version="0.6">{nodes}<way id="1">{main}<tag k="highway" v="primary"/><tag k="name" v="Main"/><tag k="maxspeed" v="50"/></way>{ways}</osm>"#
    );
    let plain = import::read("corridor", text.as_bytes()).expect("a corridor");
    Arc::new(District::new(plain))
}

fn mean(all: &[f64]) -> String {
    if all.is_empty() {
        return "none seen".into();
    }
    let mean = all.iter().sum::<f64>() / all.len() as f64;
    format!("{mean:.1} ({})", all.len())
}

/// One who comes to a signal and goes straight on.
struct Passage {
    from: usize,
    to: usize,
    since: u64,
    stood: u32,
}

/// Seconds after the signal is behind him by which somebody is back at his speed, in metres.
const AFTER: f64 = 130.0;

fn alone(district: &Arc<District>) {
    let network = &district.network;
    let mut passed: [[Vec<f64>; 2]; Kind::COUNT] = Default::default();
    let mut waited: [Vec<f64>; Kind::COUNT] = Default::default();
    let mut gains: [[Vec<f64>; 2]; Kind::COUNT] = Default::default();
    // Buses keep to their lines and stops.
    for (kind, seed) in Kind::ALL
        .into_iter()
        .filter(|kind| *kind != Kind::Bus)
        .flat_map(|kind| (1..=3).map(move |seed| (kind, seed)))
    {
        let mut demand = Demand::new(district, Hour::Midday, seed, 1.0);
        // One every twenty seconds, all of a kind.
        let mut next = 0;
        demand.trips.retain_mut(|trip| {
            if trip.kind == Kind::Bus {
                return false;
            }
            let fits = trip.kind.is_bicycle() == kind.is_bicycle() && trip.due >= next;
            if fits {
                next = trip.due + 20 * TICKS_PER_SECOND;
                trip.kind = kind;
            }
            fits
        });
        let mut world = World::new(Arc::clone(district), Arc::new(demand), Plan::default());
        let mut open: BTreeMap<usize, Passage> = BTreeMap::new();
        let mut begun: BTreeMap<usize, (u64, usize)> = BTreeMap::new();
        while !world.is_over() {
            world.tick();
            for me in world.vehicles.iter().flatten() {
                let seconds = |ticks: u64| ticks as f64 / TICKS_PER_SECOND as f64;
                // Getting going.
                let marks = if kind.is_bicycle() {
                    [3.0, 4.2]
                } else {
                    [30.0 / 3.6, 47.0 / 3.6]
                };
                if me.speed < 0.01 {
                    begun.insert(me.trip, (world.tick, 0));
                } else if let Some((since, reached)) = begun.get_mut(&me.trip) {
                    while *reached < 2 && me.speed >= marks[*reached] {
                        gains[kind as usize][*reached].push(seconds(world.tick - *since));
                        *reached += 1;
                    }
                }
                // Past a signal.
                let Place::Link(link, _) = me.place else {
                    if let Some(open) = open.get_mut(&me.trip) {
                        open.stood += u32::from(me.speed < 0.5);
                    }
                    continue;
                };
                let road = network.link(link);
                match open.get_mut(&me.trip) {
                    Some(passage) if passage.from == link => {
                        passage.stood += u32::from(me.speed < 0.5);
                    }
                    Some(passage) if passage.to == link => {
                        passage.stood += u32::from(me.speed < 0.5);
                        if me.at < AFTER {
                            continue;
                        }
                        let turn = network.onward[passage.from]
                            .iter()
                            .flatten()
                            .map(|turn| &network.turns[*turn])
                            .find(|turn| turn.to == link && turn.takes(kind));
                        if let Some(turn) = turn
                            && turn.way == Way::Through
                        {
                            let first = network.link(passage.from);
                            let speed = |limit: f64| limit.min(kind.fastest()) * me.haste;
                            let free = first.length / speed(first.limit)
                                + turn.length / speed(road.limit)
                                + me.at / speed(road.limit);
                            let took = seconds(world.tick - passage.since);
                            let stood = f64::from(passage.stood) / 2.0;
                            let lost = took - free - stood;
                            let has_stood = passage.stood > 1;
                            passed[kind as usize][usize::from(has_stood)].push(lost);
                            if has_stood {
                                waited[kind as usize].push(stood);
                            }
                        }
                        open.remove(&me.trip);
                    }
                    _ => {
                        open.remove(&me.trip);
                        let next = me.route.get(me.leg + 1);
                        if let Some(&to) = next
                            && me.leg > 0
                            && me.at < 12.0
                            && network.plain.signals.contains(&road.to)
                            && road.length > 120.0
                            && network.link(to).length > AFTER + 60.0
                            && me.speed > 0.8 * road.limit.min(kind.fastest()) * me.haste
                        {
                            let passage = Passage {
                                from: link,
                                to,
                                since: world.tick - (2.0 * me.at / me.speed.max(1.0)) as u64,
                                stood: 0,
                            };
                            open.insert(me.trip, passage);
                        }
                    }
                }
            }
        }
    }
    for kind in Kind::ALL {
        let [free, stopped] = &passed[kind as usize];
        let [half, whole] = &gains[kind as usize];
        println!(
            "| {} | {} | {} | {} | {} | {} |",
            kind.name(),
            mean(free),
            mean(stopped),
            mean(&waited[kind as usize]),
            mean(half),
            mean(whole)
        );
    }
}

/// How many leave a lane in the first twenty seconds of a green, where so many stand that the
/// lane does not run empty; by how many of them are lorries.
fn greens(district: &Arc<District>, volume: f64, only_straight: bool) {
    let network = &district.network;
    let mut counts: BTreeMap<(&str, usize), Vec<f64>> = BTreeMap::new();
    let mut heads: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    let mut held: BTreeMap<(String, Option<bool>, usize), u32> = BTreeMap::new();
    for seed in 1..=2 {
        let mut demand = Demand::new(district, Hour::Morning, seed, volume);
        if only_straight {
            demand.trips.retain(|trip| {
                let same = network.link(trip.from).name == network.link(trip.to).name;
                same && !trip.kind.is_bicycle()
            });
        }
        let demand = Arc::new(demand);
        let mut world = World::new(Arc::clone(district), demand, Plan::default());
        struct Run {
            since: u64,
            queue: Vec<usize>,
            left: usize,
            lorries: usize,
            turned: usize,
            last: u64,
        }
        let mut runs: BTreeMap<(usize, usize), Run> = BTreeMap::new();
        let mut was: BTreeMap<(usize, usize), bool> = BTreeMap::new();
        while !world.is_over() {
            world.tick();
            for link in 0..network.links().len() {
                if !network.plain.signals.contains(&network.link(link).to) {
                    continue;
                }
                for lane in network.link(link).car_lanes() {
                    let turns = &network.onward[link][lane];
                    let green = turns.iter().any(|turn| {
                        network.turns[*turn].for_cars() && world.light(*turn) == Some(Light::Green)
                    });
                    let key = (link, lane);
                    let list = &world.on_lane[network.lane(link, lane)];
                    if green && !was.get(&key).copied().unwrap_or(true) {
                        let queue: Vec<usize> = list
                            .iter()
                            .copied()
                            .filter(|trip| {
                                let me = world.vehicles[*trip].as_ref().unwrap();
                                me.speed < 1.0 && !me.kind.is_bicycle()
                            })
                            .collect();
                        if queue.len() >= 11 {
                            let since = world.tick;
                            runs.insert(
                                key,
                                Run {
                                    since,
                                    queue,
                                    left: 0,
                                    lorries: 0,
                                    turned: 0,
                                    last: since,
                                },
                            );
                        }
                    }
                    was.insert(key, green);
                    let Some(run) = runs.get_mut(&key) else {
                        continue;
                    };
                    while let Some(trip) = run.queue.get(run.left).copied()
                        && !list.contains(&trip)
                    {
                        let me = world.vehicles[trip].as_ref();
                        let turned = me.is_none_or(|me| match me.place {
                            Place::Turn(turn) => network.turns[turn].way != Way::Through,
                            Place::Link(..) => false,
                        });
                        run.turned += usize::from(turned);
                        let is_lorry = world.demand.trips[trip].kind == Kind::Lorry;
                        run.lorries += usize::from(is_lorry);
                        run.left += 1;
                        if run.left > 4 && !turned {
                            let after = (world.tick - run.last) as f64 / 2.0;
                            heads
                                .entry(if is_lorry { "a lorry" } else { "a car" })
                                .or_default()
                                .push(after);
                        }
                        run.last = world.tick;
                    }
                    if world.tick - run.since >= 20 * TICKS_PER_SECOND || !green {
                        if green {
                            if run.left < 4
                                && let Some(trip) = run.queue.get(run.left)
                            {
                                let why = format!("{:?}", world.why(*trip));
                                let why = why.split('(').take(2).collect::<Vec<_>>().join("(");
                                let me = world.vehicles[*trip].as_ref().map(|me| me.speed > 0.0);
                                *held.entry((why, me, run.left)).or_default() += 1;
                            }
                            let way = if run.turned * 2 > run.left {
                                "mostly turning"
                            } else {
                                "mostly straight on"
                            };
                            let lorries = run.lorries.min(2);
                            counts
                                .entry((way, lorries))
                                .or_default()
                                .push(run.left as f64);
                        }
                        runs.remove(&key);
                    }
                }
            }
        }
    }
    for ((way, lorries), all) in counts {
        println!(
            "- in 20 s of green, {way}, {lorries} lorries among them: {}",
            mean(&all)
        );
    }
    println!("- held after 20 s: {held:?}");
    for (kind, all) in heads {
        println!(
            "- seconds from the one before to {kind}, from the fifth on: {}",
            mean(&all)
        );
    }
}

/// Signals in a row, each shifted against the one before by the way's time and more or less.
fn row(apart: f64, volume: f64, only_straight: bool) {
    let district = corridor(4, apart);
    let network = &district.network;
    let drawn = |seed| {
        let mut demand = Demand::new(&district, Hour::Midday, seed, volume);
        if only_straight {
            demand.trips.retain(|trip| {
                let same = network.link(trip.from).name == network.link(trip.to).name;
                same && !trip.kind.is_bicycle()
            });
        }
        Arc::new(demand)
    };
    let mut chain = signals(&district, &Plan::default());
    chain.sort_by(|a, b| {
        let x = |junction: usize| network.junctions[junction].at.x;
        x(a.0).total_cmp(&x(b.0))
    });
    println!(
        "\nFour signals {apart} m apart, {volume} times the traffic{}; seconds lost by each who drives, all and by direction:\n",
        if only_straight { ", nobody turns" } else { "" }
    );
    println!("| Shift from one to the next | all | eastward | westward | side roads |");
    println!("| --- | --- | --- | --- | --- |");
    let cycle = 70;
    for shift in (0..cycle).step_by(5) {
        let mut plan = Plan::default();
        for (index, (junction, programme)) in chain.iter().enumerate() {
            let mut programme = programme.stretched(network, *junction, cycle);
            let main = programme.phases.iter().position(|phase| {
                let movements = &network.junctions[*junction].movements;
                (0..movements.len()).any(|one| {
                    phase.green & (1 << one) != 0
                        && network.link(movements[one].from).name == "Main"
                })
            });
            // The main road goes first, two thirds of the green.
            programme.phases.rotate_left(main.unwrap_or(0));
            programme.share(&[0.62, 0.38], cycle - 10, &[5, 5]);
            programme.offset = index as u32 * shift % cycle;
            let command = Command::SetControl {
                junction: *junction,
                control: Some(Control::Signals(programme)),
            };
            plan = plan.with(&district, &command).expect("a shift");
        }
        let mut lost = [0.0; 4];
        let mut many = [0.0; 4];
        for seed in 1..=4 {
            let demand = drawn(seed);
            let mut world = World::new(Arc::clone(&district), Arc::clone(&demand), plan.clone());
            while !world.is_over() {
                world.tick();
            }
            for (trip, course) in demand.trips.iter().zip(&world.courses) {
                if trip.kind.is_bicycle() {
                    continue;
                }
                let ended = course.ended.unwrap_or(world.tick);
                let own = (ended - trip.due) as f64 / 2.0 - trip.empty;
                let end = |link: usize, last: bool| {
                    let link = network.link(link);
                    let path = &link.path;
                    (link.name == "Main").then(|| {
                        if last {
                            path[path.len() - 1].x
                        } else {
                            path[0].x
                        }
                    })
                };
                let class = match (end(trip.from, false), end(trip.to, true)) {
                    (Some(a), Some(b)) if a < b => 1,
                    (Some(_), Some(_)) => 2,
                    _ => 3,
                };
                for index in [0, class] {
                    lost[index] += own;
                    many[index] += 1.0;
                }
            }
        }
        let cell = |index: usize| lost[index] / f64::max(many[index], 1.0);
        println!(
            "| {shift} s | {:.1} | {:.1} | {:.1} | {:.1} |",
            cell(0),
            cell(1),
            cell(2),
            cell(3)
        );
    }
    let _ = run;
}

fn main() {
    let places: Vec<String> = std::env::args().skip(1).collect();
    for place in &places {
        let district = match Bundled::find(place) {
            Some(bundled) => bundled.open(),
            None => {
                let bytes = std::fs::read(place).expect("a district or a file");
                let plain = import::read(place, &bytes).expect("a district");
                Arc::new(District::new(plain))
            }
        };
        println!("\n## {place}\n\nSeconds, and in brackets how often seen.\n");
        println!(
            "| Alone at signals | lost, not stopped | lost by a stop, beyond standing | stood | to 30 km/h (bicycle 11) | to 47 km/h (bicycle 15) |"
        );
        println!("| --- | --- | --- | --- | --- | --- |");
        alone(&district);
        println!();
        greens(&district, 1.3, false);
    }
    println!("\n## A straight road\n");
    let straight = corridor(1, 300.0);
    println!(
        "| Alone at signals | lost, not stopped | lost by a stop, beyond standing | stood | to 30 km/h (bicycle 11) | to 47 km/h (bicycle 15) |"
    );
    println!("| --- | --- | --- | --- | --- | --- |");
    alone(&straight);
    println!();
    greens(&straight, 1.5, false);
    println!("\nThe same without bicycles and where nobody turns:\n");
    greens(&straight, 5.0, true);
    for (volume, only_straight) in [(0.7, false), (1.2, true), (2.0, true), (3.0, true)] {
        row(300.0, volume, only_straight);
    }
}
