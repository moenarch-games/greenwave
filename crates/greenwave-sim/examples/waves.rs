//! What a green wave is worth, to whom: `waves FIRST_SEED LAST_SEED [DISTRICT|FILE.osm…]
//! [--hours morning,evening]`.
//!
//! Every road with three signals or more in a row is made a wave in each direction. The table has
//! the seconds lost by those who drive along it past three signals or more, by those who come the
//! other way, and by everybody else, before and after, on the same mornings.
use std::collections::BTreeSet;
use std::sync::Arc;

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::engineer::signals;
use greenwave_sim::import;
use greenwave_sim::plan::{District, Plan};
use greenwave_sim::route::empty;
use greenwave_sim::scenario::{Bundled, DISTRICTS};
use greenwave_sim::vehicle::{Kind, TICKS_PER_SECOND};
use greenwave_sim::wave::{Approach, along, approaches, road};
use greenwave_sim::world::World;

/// The roads of a district, each direction for itself.
fn roads(district: &District) -> Vec<Vec<Approach>> {
    let plan = Plan::default();
    let mut found: Vec<Vec<Approach>> = Vec::new();
    for (junction, _) in signals(district, &plan) {
        for approach in approaches(district, &plan, junction) {
            let road = road(district, &plan, &approach);
            if road.len() > 1 && !found.contains(&road) {
                found.push(road);
            }
        }
    }
    found
}

/// For each trip, whether it goes along the road (0), against it (1) or neither (2).
fn classes(district: &District, demand: &Demand, road: &[Approach]) -> Vec<usize> {
    let network = &district.network;
    let cost: Vec<f64> = (0..network.links().len())
        .map(|link| empty(network, Kind::Car, link, network.link(link).limit))
        .collect();
    let there: Vec<BTreeSet<usize>> = road
        .iter()
        .map(|one| one.links.iter().copied().collect())
        .collect();
    let back: Vec<BTreeSet<usize>> = there
        .iter()
        .map(|links| {
            let opposite = |link: &usize| network.link(*link).opposite;
            links.iter().filter_map(opposite).collect()
        })
        .collect();
    let mut known = std::collections::BTreeMap::new();
    demand
        .trips
        .iter()
        .map(|trip| {
            if trip.kind.is_bicycle() {
                return 2;
            }
            *known.entry((trip.from, trip.to)).or_insert_with(|| {
                let way = district.chart.way(Kind::Car, trip.from, trip.to, &cost);
                let way: BTreeSet<usize> = way
                    .map(|way| way.0)
                    .unwrap_or_default()
                    .into_iter()
                    .collect();
                let over = |parts: &[BTreeSet<usize>]| {
                    let whole = |part: &&BTreeSet<usize>| !part.is_empty() && part.is_subset(&way);
                    parts.iter().filter(whole).count() > 1
                };
                if over(&there) {
                    0
                } else if over(&back) {
                    1
                } else {
                    2
                }
            })
        })
        .collect()
}

/// Seconds lost by class and how many there are.
fn lost(
    district: &Arc<District>,
    demand: &Arc<Demand>,
    plan: &Plan,
    of: &[usize],
) -> [[f64; 2]; 4] {
    let mut world = World::new(Arc::clone(district), Arc::clone(demand), plan.clone());
    while !world.is_over() {
        world.tick();
    }
    let mut sums = [[0.0; 2]; 4];
    for ((trip, course), class) in demand.trips.iter().zip(&world.courses).zip(of) {
        let ended = course.ended.unwrap_or(world.tick);
        let own = (ended - trip.due) as f64 / TICKS_PER_SECOND as f64 - trip.empty;
        for index in [*class, 3] {
            sums[index][0] += own;
            sums[index][1] += 1.0;
        }
    }
    sums
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut number = || args.next().and_then(|text| text.parse::<u64>().ok());
    let (first, last) = (number().expect("FIRST"), number().expect("LAST"));
    let (mut hours, mut places) = (Hour::ALL.to_vec(), Vec::new());
    while let Some(word) = args.next() {
        if word == "--hours" {
            let wanted = args.next().expect("hours");
            hours.retain(|hour| wanted.contains(&hour.name().to_lowercase()));
        } else {
            places.push(word);
        }
    }
    if places.is_empty() {
        places = DISTRICTS.iter().map(|one| one.id.to_owned()).collect();
    }
    for place in &places {
        let district = match Bundled::find(place) {
            Some(bundled) => bundled.open(),
            None => {
                let bytes = std::fs::read(place).expect("a district or a file");
                let plain = import::read(place, &bytes).expect("a district");
                Arc::new(District::new(plain))
            }
        };
        let network = &district.network;
        println!("\n## {place}, seeds {first} to {last}\n");
        println!("Seconds lost by each before and after, and how many they are in an hour.\n");
        println!(
            "| Road, from … to | signals | hour | along it | against it | the others | all | cost |"
        );
        println!("| --- | --- | --- | --- | --- | --- | --- | --- |");
        for road in roads(&district) {
            let start = Plan::default();
            let plan = along(&district, &start, &road)
                .iter()
                .fold(start.clone(), |plan, command| {
                    plan.with(&district, command).unwrap_or(plan)
                });
            for hour in &hours {
                let mut sums = [[[0.0; 2]; 4]; 2];
                let mut better = 0;
                for seed in first..=last {
                    let demand = Arc::new(Demand::new(&district, *hour, seed, 1.0));
                    let of = classes(&district, &demand, &road);
                    let both = [&start, &plan].map(|plan| lost(&district, &demand, plan, &of));
                    better += u32::from(both[1][0][0] < both[0][0][0]);
                    for (sums, own) in sums.iter_mut().zip(both) {
                        for (sum, own) in sums.iter_mut().zip(own) {
                            sum[0] += own[0];
                            sum[1] += own[1];
                        }
                    }
                }
                let games = (last - first + 1) as f64;
                if sums[0][0][1] < 20.0 * games {
                    continue;
                }
                let cell = |index: usize| {
                    let mean = |sums: [[f64; 2]; 4]| sums[index][0] / f64::max(sums[index][1], 1.0);
                    format!(
                        "{:.0} → {:.0} s ({:.0})",
                        mean(sums[0]),
                        mean(sums[1]),
                        sums[0][index][1] / games
                    )
                };
                println!(
                    "| {} … {} | {} | {} | {}, better {better}/{games} | {} | {} | {} | € {} |",
                    network.name(road[0].from),
                    network.name(road[road.len() - 1].to),
                    road.len() + 1,
                    hour.name(),
                    cell(0),
                    cell(1),
                    cell(2),
                    cell(3),
                    plan.cost(&district)
                );
            }
        }
    }
}
