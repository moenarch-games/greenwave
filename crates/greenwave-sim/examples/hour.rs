//! Tells how one hour goes as imported, minute by minute, and where people stand:
//! `hour DISTRICT|FILE.osm [morning|midday|evening] [SEED] [VOLUME]`.
use std::sync::Arc;

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::import;
use greenwave_sim::plan::{District, Plan};
use greenwave_sim::scenario::Bundled;
use greenwave_sim::vehicle::Kind;
use greenwave_sim::world::World;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let place = args.first().expect("a district");
    let hour = Hour::ALL
        .into_iter()
        .find(|hour| Some(hour.name().to_lowercase()) == args.get(1).cloned())
        .unwrap_or(Hour::Morning);
    let seed = args.get(2).map_or(1, |text| text.parse().expect("a seed"));
    let (district, usual) = match Bundled::find(place) {
        Some(bundled) => (bundled.open(), bundled.volume),
        None => {
            let bytes = std::fs::read(place).expect("a district or a file");
            (
                Arc::new(District::new(
                    import::read(place, &bytes).expect("a district"),
                )),
                1.0,
            )
        }
    };
    let volume = args
        .get(3)
        .map_or(usual, |text| text.parse().expect("a volume"));
    let begun = std::time::Instant::now();
    let demand = Arc::new(Demand::new(&district, hour, seed, volume));
    println!(
        "{} trips, drawn in {:?}",
        demand.trips.len(),
        begun.elapsed()
    );
    let begun = std::time::Instant::now();
    let mut world = World::new(Arc::clone(&district), demand, Plan::default());
    while !world.is_over() {
        world.tick();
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
        let [cars, bicycles] = world.strain.stood[*link];
        println!(
            "link {link} {:?} {} to {} ({} lanes, {:.0} m): stood {:.0} min in cars, {:.0} on bicycles, full {:.0} s, signals {}",
            road.class,
            road.name,
            road.to,
            road.lanes.len(),
            road.length,
            cars / 60.0,
            bicycles / 60.0,
            world.strain.full[*link],
            network.plain.signals.contains(&road.to)
        );
    }
    // Who has stood for minutes at the end, and why he might.
    for me in world
        .vehicles
        .iter()
        .flatten()
        .filter(|one| one.stood > 240)
        .take(12)
    {
        println!(
            "trip {} {:?} at {:?} {:.0} m, stood {} s, leg {} of {}, lanes {:b}",
            me.trip,
            me.kind,
            me.place,
            me.at,
            me.stood / 2,
            me.leg,
            me.route.len(),
            me.lanes
        );
    }
}
