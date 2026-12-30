//! What the buses do to everybody: `buses FIRST_SEED LAST_SEED THREADS [DISTRICT|FILE.osm…]
//! [--hours morning] [--often 0,0.5,1,2] [--through]`. For each place and hour the lines, then how people fare
//! where buses come as often as the game says, never, or so many times as often. `--through` lets
//! them pass their stops: no bay could free the others of more than that.
use std::sync::{Arc, Mutex};

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::import;
use greenwave_sim::plan::{District, Plan};
use greenwave_sim::scenario::{Bundled, DISTRICTS};
use greenwave_sim::vehicle::{Bound, Kind, Place};
use greenwave_sim::world::{Hold, World};

/// Ticks between two looks.
const LOOK: u64 = 4;

/// What somebody's time goes on: a stop, a red light, the rest of a queue behind a bus, all else.
const WHAT: usize = 4;

#[derive(Clone, Copy, Default)]
struct Sums {
    runs: f64,
    /// People by kind, and what each kind lost.
    people: [f64; Kind::COUNT],
    lost: [f64; Kind::COUNT],
    all: f64,
    arrived: f64,
    /// Seconds lost on the road by those who drive, cycle and ride, by what.
    by: [[f64; WHAT]; Kind::COUNT],
}

fn what(world: &World, trip: usize) -> usize {
    let vehicle = |trip: usize| world.vehicles[trip].as_ref().expect("on the road");
    let mut root = trip;
    let mut seen = 0;
    let mut behind_a_bus = false;
    while vehicle(root).bound == Bound::Behind && seen < 60 {
        let Some(next) = world.before(root) else {
            break;
        };
        root = next;
        seen += 1;
        behind_a_bus |= vehicle(root).kind == Kind::Bus;
    }
    let one = vehicle(root);
    if one.bound == Bound::Stop {
        0
    } else if matches!(world.why(root), Some(Hold::Light)) {
        1
    } else if behind_a_bus {
        2
    } else {
        3
    }
}

fn play(district: &Arc<District>, hour: Hour, seed: u64, often: f64) -> Sums {
    let network = &district.network;
    let demand = Arc::new(Demand::with_buses(district, hour, seed, 1.0, often));
    let mut world = World::new(Arc::clone(district), demand, Plan::default());
    let mut sums = Sums::default();
    while !world.is_over() {
        world.tick();
        if !world.tick.is_multiple_of(LOOK) {
            continue;
        }
        for me in world.vehicles.iter().flatten() {
            let link = match me.place {
                Place::Link(link, _) => link,
                Place::Turn(turn) => network.turns[turn].from,
            };
            let limit = network.link(link).limit.min(me.kind.fastest()) * me.haste;
            let lost = (1.0 - me.speed / limit).max(0.0);
            if lost > 0.05 {
                let seconds = lost * LOOK as f64 / 2.0 * world.people(me) as f64;
                sums.by[me.kind as usize][what(&world, me.trip)] += seconds;
            }
        }
    }
    let report = world.report();
    sums.runs = world.demand.runs.len() as f64;
    for (kind, fared) in report.kinds.iter().enumerate() {
        sums.people[kind] = fared.due as f64;
        sums.lost[kind] = fared.lost();
    }
    sums.all = report.all().lost();
    sums.arrived = report.all().arrived_share();
    sums
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |at: usize| args[at].parse::<u64>().expect("FIRST LAST THREADS");
    let (first, last, threads) = (number(0), number(1), number(2));
    let mut hours = Hour::ALL.to_vec();
    let mut often = vec![0.0, 0.5, 1.0, 2.0];
    let mut places: Vec<String> = Vec::new();
    let mut through = false;
    let mut rest = args[3..].iter();
    while let Some(word) = rest.next() {
        if word == "--through" {
            through = true;
        } else if word == "--hours" {
            let wanted = rest.next().expect("hours");
            hours.retain(|hour| wanted.contains(&hour.name().to_lowercase()));
        } else if word == "--often" {
            let wanted = rest.next().expect("numbers");
            often = wanted
                .split(',')
                .map(|text| text.parse().expect("a number"))
                .collect();
        } else {
            places.push(word.clone());
        }
    }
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
        let district = if through {
            let mut plain = district.network.plain.clone();
            for line in &mut plain.lines {
                line.stops.clear();
            }
            Arc::new(District::new(plain))
        } else {
            district
        };
        let network = &district.network;
        println!("\n## {place}\n");
        println!("| Line | service | minutes, morning / midday / evening | metres | stops |");
        println!("| --- | --- | --- | --- | --- |");
        for line in &network.plain.lines {
            let every = Hour::ALL.map(|hour| {
                line.every(hour)
                    .map_or("–".to_owned(), |every| format!("{:.0}", every / 60.0))
            });
            let road = |link: usize| &network.link(link).name;
            println!(
                "| {}: {} to {} | {:?} | {}{} | {:.0} | {} |",
                line.name,
                road(line.way[0]),
                road(line.way[line.way.len() - 1]),
                line.service,
                every.join(" / "),
                if line.every.is_some() { ", known" } else { "" },
                line.before(network, line.way.len()),
                line.stops
                    .iter()
                    .map(|stop| stop.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        let mut work = Vec::new();
        for hour in 0..hours.len() {
            for of in 0..often.len() {
                work.extend((first..=last).map(|seed| (hour, of, seed)));
            }
        }
        let sums = Mutex::new(vec![Sums::default(); hours.len() * often.len()]);
        let work = Mutex::new(work);
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    loop {
                        let Some((hour, of, seed)) = work.lock().unwrap().pop() else {
                            return;
                        };
                        let one = play(&district, hours[hour], seed, often[of]);
                        let part = 1.0 / (last - first + 1) as f64;
                        let sum = &mut sums.lock().unwrap()[hour * often.len() + of];
                        sum.runs += one.runs * part;
                        sum.all += one.all * part;
                        sum.arrived += one.arrived * part;
                        for kind in 0..Kind::COUNT {
                            sum.people[kind] += one.people[kind] * part;
                            sum.lost[kind] += one.lost[kind] * part;
                            for what in 0..WHAT {
                                sum.by[kind][what] += one.by[kind][what] * part;
                            }
                        }
                    }
                });
            }
        });
        println!(
            "\nSeeds {first} to {last}. Seconds lost by each; then the hours all of them lost at a stop / at red / behind a bus / by all else.\n"
        );
        println!(
            "| Hour | often | buses | riders, of all | all | cars | lorries | bicycles | riders | arrive | time of drivers | of cyclists | of riders |"
        );
        println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
        for (index, sum) in sums.into_inner().unwrap().iter().enumerate() {
            let all: f64 = sum.people.iter().sum();
            let riders = sum.people[Kind::Bus as usize];
            let time = |kinds: &[Kind]| {
                let by: [f64; WHAT] = std::array::from_fn(|what| {
                    let of = kinds.iter().map(|kind| sum.by[*kind as usize][what]);
                    of.sum::<f64>() / 3600.0
                });
                by.map(|hours| format!("{hours:.1}")).join(" / ")
            };
            println!(
                "| {} | {} | {:.0} | {riders:.0}, {:.0} % | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} % | {} | {} | {} |",
                hours[index / often.len()].name(),
                often[index % often.len()],
                sum.runs,
                100.0 * riders / all,
                sum.all,
                sum.lost[0],
                sum.lost[1],
                sum.lost[2],
                sum.lost[3],
                100.0 * sum.arrived,
                time(&[Kind::Car, Kind::Lorry]),
                time(&[Kind::Bicycle]),
                time(&[Kind::Bus])
            );
        }
    }
}
