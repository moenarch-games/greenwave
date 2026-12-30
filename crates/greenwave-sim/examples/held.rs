//! Tells what holds people up in an hour as found, and where: how much of the time lost is lost
//! behind somebody who waits to turn or behind a bicycle, which a lane of their own would save:
//! `held FIRST_SEED LAST_SEED [DISTRICT|FILE.osm…]`.
use std::collections::BTreeMap;
use std::sync::Arc;

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::import;
use greenwave_sim::network::{LinkId, TurnId, Way};
use greenwave_sim::plan::{District, Plan};
use greenwave_sim::scenario::{Bundled, DISTRICTS};
use greenwave_sim::vehicle::{Bound, Kind, Place, Vehicle};
use greenwave_sim::world::{Hold, World};

/// Ticks between two looks at everybody.
const LOOK: u64 = 6;

/// What somebody loses time by in the end, whoever stands between.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Cause {
    /// Somebody before him waits to turn left, and he himself wants to go elsewhere.
    LeftElsewhere,
    /// The same, and he wants to turn left too.
    LeftToo,
    RightElsewhere,
    RightToo,
    /// Somebody waits to go straight on where others go first.
    Through,
    /// A bicycle rides before him.
    BicycleRides,
    BicycleWaits,
    /// He himself waits for a gap.
    Gap,
    Light,
    Room,
    Lane,
    /// A bus stands at its stop, and he is in it or behind it.
    Stop,
    /// Bends, getting going, the queue as it moves.
    Else,
    /// Waits for the road to have room before he sets out.
    Outside,
}

const CAUSES: [(Cause, &str); 14] = [
    (
        Cause::LeftElsewhere,
        "behind one who waits to turn left, going elsewhere",
    ),
    (
        Cause::LeftToo,
        "behind one who waits to turn left, turning left too",
    ),
    (
        Cause::RightElsewhere,
        "behind one who waits to turn right, going elsewhere",
    ),
    (
        Cause::RightToo,
        "behind one who waits to turn right, turning right too",
    ),
    (Cause::Through, "behind one who waits to go straight on"),
    (Cause::BicycleRides, "behind a bicycle that rides"),
    (Cause::BicycleWaits, "behind a bicycle that waits"),
    (Cause::Gap, "waits for a gap himself"),
    (Cause::Light, "red"),
    (Cause::Room, "no room behind the junction"),
    (Cause::Lane, "in the wrong lane"),
    (Cause::Stop, "a bus at its stop"),
    (Cause::Else, "bends, getting going, the queue as it moves"),
    (Cause::Outside, "no room to set out"),
];

/// The turn somebody wants to take next, or is on.
fn wants(world: &World, me: &Vehicle) -> Option<TurnId> {
    let network = &world.district.network;
    if let Place::Turn(turn) = me.place {
        return Some(turn);
    }
    let next = me.route.get(me.leg + 1)?;
    let turns = network.onward[me.route[me.leg]].iter().flatten().copied();
    turns
        .filter(|turn| network.turns[*turn].takes(me.kind))
        .find(|turn| network.turns[*turn].to == *next)
}

fn cause(world: &World, trip: usize) -> Cause {
    let vehicle = |trip: usize| world.vehicles[trip].as_ref().expect("on the road");
    let network = &world.district.network;
    let me = vehicle(trip);
    let mut root = trip;
    let mut seen = 0;
    if me.bound == Bound::Behind {
        while let Some(next) = world.before(root).filter(|_| seen < 60) {
            root = next;
            seen += 1;
            let one = vehicle(root);
            if one.kind.is_bicycle() && !me.kind.is_bicycle() {
                let waits = one.speed < 0.5;
                if waits && matches!(world.why(root), Some(Hold::Light)) {
                    return Cause::Light;
                }
                return if waits {
                    Cause::BicycleWaits
                } else {
                    Cause::BicycleRides
                };
            }
        }
    }
    let one = vehicle(root);
    if one.bound == Bound::Stop {
        return Cause::Stop;
    }
    if one.waits_at.is_none() && one.bound != Bound::Line {
        return Cause::Else;
    }
    let gap = |world: &World| {
        if root == trip {
            return Cause::Gap;
        }
        let way = |of: &Vehicle| wants(world, of).map(|turn| network.turns[turn].way);
        let same = way(me) == way(one);
        match way(one) {
            Some(Way::Left | Way::Back) if same => Cause::LeftToo,
            Some(Way::Left | Way::Back) => Cause::LeftElsewhere,
            Some(Way::Right) if same => Cause::RightToo,
            Some(Way::Right) => Cause::RightElsewhere,
            _ => Cause::Through,
        }
    };
    if one.waits_at.is_some() {
        return gap(world);
    }
    match world.why(root) {
        Some(Hold::Light) => Cause::Light,
        Some(Hold::Room(_)) => Cause::Room,
        Some(Hold::Lane) => Cause::Lane,
        Some(Hold::Crossing(_) | Hold::Halt) => gap(world),
        _ => Cause::Else,
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut number = || args.next().and_then(|text| text.parse::<u64>().ok());
    let (first, last) = (number().expect("FIRST"), number().expect("LAST"));
    let mut places: Vec<String> = args.collect();
    if places.is_empty() {
        places = DISTRICTS.iter().map(|one| one.id.to_owned()).collect();
    }
    for place in places {
        let district = match Bundled::find(&place) {
            Some(bundled) => bundled.open(),
            None => {
                let bytes = std::fs::read(&place).expect("a district or a file");
                Arc::new(District::new(
                    import::read(&place, &bytes).expect("a district"),
                ))
            }
        };
        let network = &district.network;
        // Seconds lost by cause, those in cars and lorries and those on bicycles.
        let mut lost = [[[0.0_f64; 2]; CAUSES.len()]; 3];
        let mut there: BTreeMap<(LinkId, Cause), [f64; 3]> = BTreeMap::new();
        let mut all_on: BTreeMap<LinkId, f64> = BTreeMap::new();
        for hour in Hour::ALL {
            for seed in first..=last {
                let demand = Arc::new(Demand::new(&district, hour, seed, 1.0));
                let mut world = World::new(Arc::clone(&district), demand, Plan::default());
                while !world.is_over() {
                    world.tick();
                    if !world.tick.is_multiple_of(LOOK) {
                        continue;
                    }
                    let seconds = LOOK as f64 / 2.0;
                    lost[hour as usize][Cause::Outside as usize][0] +=
                        world.waiting() as f64 * seconds;
                    for me in world.vehicles.iter().flatten() {
                        let link = match me.place {
                            Place::Link(link, _) => link,
                            Place::Turn(turn) => network.turns[turn].from,
                        };
                        let limit = network.link(link).limit.min(me.kind.fastest()) * me.haste;
                        let by = (1.0 - me.speed / limit).max(0.0) * seconds;
                        if by < 0.05 * seconds {
                            continue;
                        }
                        let cause = cause(&world, me.trip);
                        let rides = usize::from(me.kind == Kind::Bicycle);
                        lost[hour as usize][cause as usize][rides] += by;
                        there.entry((link, cause)).or_default()[hour as usize] += by;
                        *all_on.entry(link).or_default() += by;
                    }
                }
            }
        }
        println!("\n## {place}, seeds {first} to {last}\n");
        println!(
            "| What the time is lost by | cars, morning | midday | evening | bicycles, morning | midday | evening |"
        );
        println!("| --- | --- | --- | --- | --- | --- | --- |");
        let sum = |hour: usize, rides: usize| -> f64 {
            lost[hour].iter().map(|by| by[rides]).sum::<f64>().max(1.0)
        };
        for (cause, name) in CAUSES {
            let cell = |hour: usize, rides: usize| {
                let share = lost[hour][cause as usize][rides] / sum(hour, rides);
                format!("{:.1} %", 100.0 * share)
            };
            println!(
                "| {name} | {} | {} | {} | {} | {} | {} |",
                cell(0, 0),
                cell(1, 0),
                cell(2, 0),
                cell(0, 1),
                cell(1, 1),
                cell(2, 1)
            );
        }
        let hours = |rides: usize| {
            [0, 1, 2].map(|hour| {
                format!(
                    "{:.1} h",
                    sum(hour, rides) / 3600.0 / (last - first + 1) as f64
                )
            })
        };
        println!(
            "| all, vehicle hours in an hour | {} | {} |",
            hours(0).join(" | "),
            hours(1).join(" | ")
        );
        let saves = |cause: Cause| {
            matches!(
                cause,
                Cause::LeftElsewhere
                    | Cause::RightElsewhere
                    | Cause::BicycleRides
                    | Cause::BicycleWaits
            )
        };
        let mut where_: Vec<_> = there
            .into_iter()
            .filter(|((_, cause), _)| saves(*cause))
            .collect();
        where_.sort_by(|a, b| b.1.iter().sum::<f64>().total_cmp(&a.1.iter().sum()));
        println!("\nWhere, minutes in an hour, morning / midday / evening:");
        for ((link, cause), by) in where_.into_iter().take(14) {
            let road = network.link(link);
            let minutes = by.map(|by| format!("{:.0}", by / 60.0 / (last - first + 1) as f64));
            let part = by.iter().sum::<f64>() / all_on[&link];
            let name = CAUSES[cause as usize].1;
            println!(
                "- {} of {:.0} m to {} (link {link}, {} lanes for cars, own lane for bicycles {}, signals {}): {} {name}, {:.0} % of what is lost there",
                road.name,
                road.length,
                network.name(road.to),
                road.car_lanes().count(),
                road.cycle_lane().is_some_and(|lane| road.lanes[lane].of != greenwave_sim::network::Use::Traffic),
                network.plain.signals.contains(&road.to),
                minutes.join(" / "),
                100.0 * part
            );
        }
    }
}
