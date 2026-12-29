//! Every marking on every road where it would fit, each alone, against the hour as found:
//! `tools FIRST_SEED LAST_SEED THREADS [DISTRICT|FILE.osm…] [--hours morning]`. For each tool the
//! places where it helps most and where it does most harm.
use std::sync::{Arc, Mutex};

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::import;
use greenwave_sim::measure::Report;
use greenwave_sim::network::{LinkId, Network, Use};
use greenwave_sim::plan::{Command, District, Plan};
use greenwave_sim::scenario::{Bundled, DISTRICTS};
use greenwave_sim::section::{self, Marks};
use greenwave_sim::trial::run;

struct Try {
    tool: &'static str,
    link: LinkId,
    plan: Plan,
    cost: u32,
    /// Seconds lost by each of all, of those who drive and of those who ride, more than before.
    more: [f64; 3],
}

type Marking = Box<dyn Fn(&Network, LinkId) -> Option<Marks>>;

fn lost(report: &Report) -> [f64; 3] {
    [
        report.all().lost(),
        report.motors().lost(),
        report.kinds[2].lost(),
    ]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |at: usize| args[at].parse::<u64>().expect("FIRST LAST THREADS");
    let (first, last, threads) = (number(0), number(1), number(2));
    let mut hours = Hour::ALL.to_vec();
    let mut places: Vec<String> = Vec::new();
    let mut rest = args[3..].iter();
    while let Some(word) = rest.next() {
        if word == "--hours" {
            let wanted = rest.next().expect("hours");
            hours.retain(|hour| wanted.contains(&hour.name().to_lowercase()));
        } else {
            places.push(word.clone());
        }
    }
    if places.is_empty() {
        places = DISTRICTS.iter().map(|one| one.id.to_owned()).collect();
    }
    let tools: [(&'static str, Marking); 6] = [
        (
            "the left lane for turning left alone",
            Box::new(section::left_lane),
        ),
        (
            "a short lane for turning left",
            Box::new(section::short_left),
        ),
        (
            "cycle lanes both ways",
            Box::new(|network, link| section::both_ways(network, link, section::cycle_lane)),
        ),
        (
            "cycle lanes both ways for a lane of the cars",
            Box::new(|network, link| {
                section::both_ways(network, link, section::cycle_lane_for_cars)
            }),
        ),
        (
            "cycle lanes along the street",
            Box::new(|network, link| {
                let along = network.course(link);
                let first = along[0] == link && along.len() > 1;
                let marks: Marks = along
                    .iter()
                    .filter(|_| first)
                    .filter_map(|link| section::cycle_lane(network, *link))
                    .flatten()
                    .collect();
                (!marks.is_empty()).then_some(marks)
            }),
        ),
        (
            "cycle lanes along the street for a lane of the cars",
            Box::new(|network, link| {
                let along = network.course(link);
                let first = along[0] == link && along.len() > 1;
                let marks: Marks = along
                    .iter()
                    .filter(|_| first)
                    .filter_map(|link| section::cycle_lane_for_cars(network, *link))
                    .flatten()
                    .collect();
                (!marks.is_empty()).then_some(marks)
            }),
        ),
    ];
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
        for hour in &hours {
            let demands: Vec<Arc<Demand>> = (first..=last)
                .map(|seed| Arc::new(Demand::new(&district, *hour, seed, 1.0)))
                .collect();
            let mean = |plan: &Plan| {
                let mut sum = [0.0; 3];
                for demand in &demands {
                    let one = lost(&run(&district, demand, plan.clone()).report);
                    sum = std::array::from_fn(|index| sum[index] + one[index]);
                }
                sum.map(|sum| sum / demands.len() as f64)
            };
            let before = mean(&Plan::default());
            let mut refused = vec![0; tools.len()];
            let mut work: Vec<Try> = Vec::new();
            for (index, (tool, marking)) in tools.iter().enumerate() {
                for link in 0..network.links().len() {
                    let road = network.link(link);
                    let is_second = road.opposite.is_some_and(|back| back < link);
                    if (2..4).contains(&index) && is_second {
                        continue;
                    }
                    let Some(marks) = marking(network, link) else {
                        continue;
                    };
                    let lanes = marks.into_iter().map(|(link, lanes)| (link, Some(lanes)));
                    let command = Command::SetLanes {
                        lanes: lanes.collect(),
                    };
                    match Plan::default().with(&district, &command) {
                        Ok(plan) => work.push(Try {
                            tool,
                            link,
                            cost: plan.cost(&district),
                            plan,
                            more: [0.0; 3],
                        }),
                        Err(_) => refused[index] += 1,
                    }
                }
            }
            let (work, done) = (Mutex::new(work), Mutex::new(Vec::new()));
            std::thread::scope(|scope| {
                for _ in 0..threads {
                    scope.spawn(|| {
                        loop {
                            let Some(mut one) = work.lock().unwrap().pop() else {
                                return;
                            };
                            let after = mean(&one.plan);
                            one.more = std::array::from_fn(|index| after[index] - before[index]);
                            done.lock().unwrap().push(one);
                        }
                    });
                }
            });
            let mut done = done.into_inner().unwrap();
            done.sort_by(|a, b| a.more[0].total_cmp(&b.more[0]).then(a.link.cmp(&b.link)));
            println!(
                "\n## {place}, {}, seeds {first} to {last}: lost {:.0} s each, cars {:.0} s, bicycles {:.0} s\n",
                hour.name(),
                before[0],
                before[1],
                before[2]
            );
            println!("| Tool | place | cost | all | cars | bicycles |");
            println!("| --- | --- | --- | --- | --- | --- |");
            for (index, (tool, _)) in tools.iter().enumerate() {
                let of: Vec<&Try> = done.iter().filter(|one| one.tool == *tool).collect();
                println!(
                    "| **{tool}** | fits {} times, not {} times; better {} times | | | | |",
                    of.len(),
                    refused[index],
                    of.iter().filter(|one| one.more[0] < -0.2).count()
                );
                let worst = of.len().saturating_sub(2).max(4);
                for one in of.iter().take(4).chain(of.get(worst..).unwrap_or(&[])) {
                    let road = network.link(one.link);
                    let own = road
                        .lanes
                        .iter()
                        .filter(|lane| lane.of == Use::Traffic)
                        .count();
                    println!(
                        "| | link {}: {} of {:.0} m to {}, {own} lanes, {:.1} m wide | € {} | {:+.1} s | {:+.1} s | {:+.1} s |",
                        one.link,
                        road.name,
                        road.length,
                        network.name(road.to),
                        road.room.wide,
                        one.cost,
                        one.more[0],
                        one.more[1],
                        one.more[2]
                    );
                }
            }
        }
    }
}
