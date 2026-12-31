//! What people on foot lose and what they do to everybody else, under each way of running the
//! signals and with all of them off, which the game does not allow: `feet FIRST_SEED LAST_SEED THREADS [DISTRICT|FILE.osm…]
//! [--hours morning,evening] [--volume 1.0]`. The first line of each hour has nobody on foot.
use std::sync::{Arc, Mutex};

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::engineer::Engineer;
use greenwave_sim::foot::Guard;
use greenwave_sim::import;
use greenwave_sim::measure::{Fared, Report, Strain};
use greenwave_sim::network::Control;
use greenwave_sim::plan::{District, Plan, main_road};
use greenwave_sim::scenario::{Bundled, DISTRICTS, GOAL};
use greenwave_sim::signal::Runs;
use greenwave_sim::trial::run;
use greenwave_sim::vehicle::Kind;

const ENGINEERS: [Engineer; 8] = [
    Engineer::Idle,
    Engineer::WorkedOut,
    Engineer::RunsAll(Runs::Answers),
    Engineer::RunsAll(Runs::Pressure),
    Engineer::WorkedWave,
    Engineer::BusesFirst(Runs::Fixed),
    Engineer::Cycle(50),
    Engineer::Dark,
];

#[derive(Clone, Copy, Default)]
struct Sums {
    people: [f64; 6],
    lost: [f64; 6],
    arrived: f64,
    cost: f64,
}

fn note(sums: &mut Sums, report: &Report, cost: u32, part: f64) {
    let of = |kind| *report.of(kind);
    let all: [Fared; 6] = [
        report.all(),
        report.motors(),
        of(Kind::Bicycle),
        of(Kind::Bus),
        report.on_foot,
        Fared::default(),
    ];
    for (index, one) in all.iter().enumerate() {
        sums.people[index] += f64::from(one.due) * part;
        sums.lost[index] += one.lost() * part;
    }
    sums.arrived += report.all().arrived_share() * part;
    sums.cost += f64::from(cost) * part;
}

/// Where people on foot wait longest, and at what.
fn worst(district: &District, strain: &Strain) {
    let network = &district.network;
    let mut all: Vec<(usize, [f64; 2])> = strain.crossings.iter().copied().enumerate().collect();
    all.sort_by(|a, b| b.1[0].total_cmp(&a.1[0]));
    println!("\n| Crossing | over | by | metres | hours waited | people | seconds each |");
    println!("| --- | --- | --- | --- | --- | --- | --- |");
    for (id, [seconds, people]) in all.into_iter().take(8) {
        let crossing = &network.paths.crossings[id];
        let Some(half) = crossing.halves.first() else {
            continue;
        };
        let signals = crossing
            .junction
            .is_some_and(|at| matches!(district.controls[at], Control::Signals(_)));
        println!(
            "| {id} | {} at {} | {} | {:.1} | {:.1} | {people:.0} | {:.0} |",
            network.link(half.link).name,
            crossing
                .junction
                .map_or("between".into(), |at| network.name(at)),
            if signals {
                "the signals"
            } else {
                match crossing.guard {
                    Guard::Gap => "a gap",
                    Guard::Zebra => "a zebra crossing",
                    Guard::Button => "a signal of its own",
                }
            },
            crossing.wide(),
            seconds / 3600.0,
            seconds / people.max(1.0),
        );
    }
}

/// Every signal off, also where the game does not let one.
fn dark(district: &District) -> Plan {
    let mut plan = Plan::default();
    for junction in &district.network.plain.signals {
        let major = main_road(&district.network, *junction);
        let control = Control::Priority { major, halt: false };
        plan.controls.insert(*junction, control);
    }
    plan
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |index: usize| args[index].parse::<u64>().expect("a number");
    let (first, last, threads) = (number(0), number(1), number(2));
    let mut hours: Vec<Hour> = Hour::ALL.to_vec();
    let mut volume = 1.0;
    let mut places = Vec::new();
    let mut rest = args[3..].iter();
    while let Some(word) = rest.next() {
        if word == "--hours" {
            let wanted = rest.next().expect("hours");
            hours.retain(|hour| wanted.contains(&hour.name().to_lowercase()));
        } else if word == "--volume" {
            volume = rest.next().expect("a number").parse().expect("a number");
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
        let crossings = &district.network.paths.crossings;
        let count = |guard| crossings.iter().filter(|one| one.guard == guard).count();
        println!(
            "\n## {place}\n\n{} crossings, {} of them zebra and {} with a button; {} junctions with signals; traffic {:.2}",
            crossings.len(),
            count(Guard::Zebra),
            count(Guard::Button),
            district.network.plain.signals.len(),
            district.traffic
        );
        for hour in &hours {
            let demand = |seed| Arc::new(Demand::new(&district, *hour, seed, volume));
            let rows = ENGINEERS.len() + 1;
            let work: Vec<usize> = (0..rows).rev().collect();
            let work = Mutex::new(work);
            let sums = Mutex::new(vec![Sums::default(); rows]);
            let found = Mutex::new(None);
            std::thread::scope(|scope| {
                for _ in 0..threads {
                    scope.spawn(|| {
                        loop {
                            let Some(row) = work.lock().unwrap().pop() else {
                                return;
                            };
                            let plan = match row {
                                0 => Plan::default(),
                                _ if ENGINEERS[row - 1] == Engineer::Dark => dark(&district),
                                _ => ENGINEERS[row - 1].plan(&district, &demand(first), &GOAL),
                            };
                            let part = 1.0 / (last - first + 1) as f64;
                            for seed in first..=last {
                                let mut people = demand(seed);
                                if row == 0 {
                                    people = Arc::new((*people).clone().without_walkers());
                                }
                                let verdict = run(&district, &people, plan.clone());
                                let cost = plan.cost(&district);
                                note(&mut sums.lock().unwrap()[row], &verdict.report, cost, part);
                                if row == 1 && seed == first {
                                    *found.lock().unwrap() = Some(verdict.strain);
                                }
                            }
                        }
                    });
                }
            });
            println!("\n### {}\n", hour.name());
            println!(
                "| Signals | euros | all | drivers | cyclists | riders | on foot | arrive | people, on foot | their part of what is lost |"
            );
            println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
            for (row, sum) in sums.into_inner().unwrap().iter().enumerate() {
                let name = match row {
                    0 => "as found, nobody on foot".to_owned(),
                    1 => "as found".to_owned(),
                    _ => ENGINEERS[row - 1].name(),
                };
                let [all, motors, bicycles, riders, foot, _] = sum.lost;
                println!(
                    "| {name} | {:.0} | {all:.1} | {motors:.1} | {bicycles:.1} | {riders:.1} | {foot:.1} | {:.1} % | {:.0}, {:.0} | {:.0} % |",
                    sum.cost,
                    100.0 * sum.arrived,
                    sum.people[0],
                    sum.people[4],
                    100.0 * foot * sum.people[4] / (all * sum.people[0]).max(1.0),
                );
            }
            if let Some(strain) = found.into_inner().unwrap() {
                worst(&district, &strain);
            }
        }
    }
}
