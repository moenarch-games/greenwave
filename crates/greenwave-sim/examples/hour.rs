//! Tells how one hour goes as imported, minute by minute, and where people stand:
//! `hour DISTRICT|FILE.osm [morning|midday|evening] [SEED] [VOLUME]`.
use std::collections::BTreeMap;
use std::sync::Arc;

use greenwave_sim::count::Counts;
use greenwave_sim::demand::{Demand, END, Hour};
use greenwave_sim::import;
use greenwave_sim::network::Control;
use greenwave_sim::plan::{District, Plan};
use greenwave_sim::scenario::Bundled;
use greenwave_sim::signal::Programme;
use greenwave_sim::vehicle::{Kind, Place, TICKS_PER_SECOND};
use greenwave_sim::world::{Hold, World};

/// The hindmost of a link.
fn last_on(world: &World, link: usize) -> Option<usize> {
    let on_it = |one: &&greenwave_sim::vehicle::Vehicle| matches!(one.place, Place::Link(id, _) if id == link);
    let on_it = world.vehicles.iter().flatten().filter(on_it);
    on_it
        .min_by(|a, b| a.at.total_cmp(&b.at))
        .map(|one| one.trip)
}

/// Prints whom `root` waits for, whom that one waits for, and so on.
fn chain(
    world: &World,
    root: usize,
    reasons: &BTreeMap<usize, BTreeMap<String, u32>>,
    most: usize,
) {
    let network = &world.district.network;
    let mut at = root;
    for _ in 0..most {
        let Some(me) = world.vehicles[at].as_ref() else {
            break;
        };
        let why = world.why(at);
        let before = world.before(at);
        let place = match me.place {
            Place::Link(id, lane) => {
                let link = network.link(id);
                let on = network.junctions[link.to].at;
                format!(
                    "link {id} lane {lane}, {:.0} of {:.0} m, to {} ({:.0} {:.0})",
                    me.at, link.length, link.to, on.x, on.y
                )
            }
            Place::Turn(id) => {
                let turn = &network.turns[id];
                format!(
                    "turn {id} from {}/{} to {}/{} at {}, {:.0} of {:.0} m",
                    turn.from,
                    turn.from_lane,
                    turn.to,
                    turn.to_lane,
                    turn.junction,
                    me.at,
                    turn.length
                )
            }
        };
        println!(
            "  trip {at} {:?} on {place}, stood {} s, lanes {:b}, {} granted: {why:?}, behind {before:?}",
            me.kind,
            me.stood / 2,
            me.lanes,
            me.granted.len()
        );
        if let Some(of) = reasons.get(&at) {
            let mut of: Vec<_> = of.iter().collect();
            of.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
            of.truncate(6);
            println!("      lately {of:?}");
        }
        let next = match why {
            Some(Hold::Crossing(other)) => Some(other),
            Some(Hold::Room(link)) => last_on(world, link),
            _ => before,
        };
        match next {
            Some(next) if next != root && next != at => at = next,
            _ => break,
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let place = args.first().expect("a district");
    let hour = Hour::ALL
        .into_iter()
        .find(|hour| Some(hour.name().to_lowercase()) == args.get(1).cloned())
        .unwrap_or(Hour::Morning);
    let seed = args.get(2).map_or(1, |text| text.parse().expect("a seed"));
    let district = match Bundled::find(place) {
        Some(bundled) => bundled.open(),
        None => {
            let bytes = std::fs::read(place).expect("a district or a file");
            let plain = import::read(place, &bytes).expect("a district");
            Arc::new(District::new(plain))
        }
    };
    let volume = args
        .get(3)
        .map_or(1.0, |text| text.parse().expect("a volume"));
    println!("traffic {:.2}", district.traffic);
    let buses = district.counts.scaled(&district.network, 0.0);
    let load = |counts: &Counts, junction, programme: &Programme| {
        let phases: Vec<u64> = programme.phases.iter().map(|phase| phase.green).collect();
        counts.load(&district.network, junction, &phases, programme.cycle())
    };
    for (junction, control) in district.controls.iter().enumerate() {
        if let Control::Signals(programme) = control {
            let greens: Vec<u32> = programme.phases.iter().map(|phase| phase.seconds).collect();
            println!(
                "signals {junction} {}: load {:.2}, {:.2} by buses alone, greens {greens:?}",
                district.network.name(junction),
                load(&district.counts, junction, programme),
                load(&buses, junction, programme)
            );
        }
    }
    let begun = std::time::Instant::now();
    let demand = Arc::new(Demand::new(&district, hour, seed, volume));
    println!(
        "{} trips, drawn in {:?}",
        demand.trips.len(),
        begun.elapsed()
    );
    let begun = std::time::Instant::now();
    let mut world = World::new(Arc::clone(&district), demand, Plan::default());
    // Why those who stand for long stood in the last minutes.
    let mut reasons: BTreeMap<usize, BTreeMap<String, u32>> = BTreeMap::new();
    while !world.is_over() {
        world.tick();
        if world.tick + 300 > END * TICKS_PER_SECOND {
            for me in world.vehicles.iter().flatten().filter(|me| me.stood > 60) {
                let why = match (world.why(me.trip), world.before(me.trip)) {
                    (Some(Hold::Behind), Some(other)) => format!("behind {other}"),
                    (Some(why), _) => format!("{why:?}"),
                    (None, Some(other)) => format!("free, behind {other}"),
                    (None, None) => "free".into(),
                };
                let of = reasons.entry(me.trip).or_default();
                *of.entry(why).or_default() += 1;
            }
        }
        if world.tick.is_multiple_of(600) {
            let report = world.report();
            let on_road = world.vehicles.iter().flatten();
            let stand = on_road.clone().filter(|one| one.speed < 0.5).count();
            println!(
                "minute {:2}: {:4} on the road, {stand:4} stand, {:3} wait to set out; {}",
                world.tick / 120,
                on_road.count(),
                world.waiting(),
                Kind::ALL
                    .map(|kind| {
                        let fared = report.of(kind);
                        format!(
                            "{} {}/{} lost {:.0} s",
                            kind.name(),
                            fared.arrived,
                            fared.due,
                            fared.lost()
                        )
                    })
                    .join(", ")
            );
        }
    }
    println!(
        "played in {:?}, hash {:016x}",
        begun.elapsed(),
        world.hash()
    );
    let network = &district.network;
    let mut links: Vec<usize> = (0..network.links().len()).collect();
    links.sort_by(|a, b| world.strain.stood[*b][0].total_cmp(&world.strain.stood[*a][0]));
    for link in &links[..12.min(links.len())] {
        let road = network.link(*link);
        let [cars, bicycles, buses] = world.strain.stood[*link];
        println!(
            "link {link} {:?} {} to {} ({} lanes, {:.0} m): stood {:.0} min in cars, {:.0} on bicycles, {:.0} in buses, full {:.0} s, signals {}",
            road.class,
            road.name,
            road.to,
            road.lanes.len(),
            road.length,
            cars / 60.0,
            bicycles / 60.0,
            buses / 60.0,
            world.strain.full[*link],
            network.plain.signals.contains(&road.to)
        );
    }
    // Whom everybody who stands waits for in the end, and why that one does not go.
    let mut roots: BTreeMap<usize, (usize, u32)> = BTreeMap::new();
    for me in world
        .vehicles
        .iter()
        .flatten()
        .filter(|one| one.stood > 120)
    {
        let mut at = me.trip;
        let mut seen = vec![at];
        loop {
            let next = match world.why(at) {
                Some(Hold::Crossing(other)) => Some(other),
                Some(Hold::Room(link)) => last_on(&world, link),
                _ => world.before(at),
            };
            match next {
                Some(next) if !seen.contains(&next) => {
                    seen.push(next);
                    at = next;
                }
                // A ring is named by its least.
                Some(next) => {
                    let begins = seen.iter().position(|one| *one == next).unwrap_or(0);
                    at = seen[begins..].iter().copied().min().unwrap_or(at);
                    break;
                }
                None => break,
            }
        }
        let entry = roots.entry(at).or_default();
        entry.0 += 1;
        entry.1 = entry.1.max(me.stood);
    }
    let mut roots: Vec<_> = roots.into_iter().collect();
    roots.sort_by_key(|(_, (count, _))| std::cmp::Reverse(*count));
    for (root, (count, longest)) in roots.into_iter().take(6) {
        println!(
            "{count} stand because of trip {root}, the longest {} s:",
            longest / 2
        );
        chain(&world, root, &reasons, 6);
    }
    let mut longest: Vec<_> = world.vehicles.iter().flatten().collect();
    longest.sort_by_key(|me| std::cmp::Reverse(me.stood));
    let mut told = Vec::new();
    for me in longest.iter().filter(|me| me.stood > 480) {
        if told.len() < 4 && !told.contains(&me.place) {
            told.push(me.place);
            println!("trip {} has stood {} s:", me.trip, me.stood / 2);
            chain(&world, me.trip, &reasons, 40);
        }
    }
}
