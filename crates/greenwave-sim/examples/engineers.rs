//! Scripted engineers on the same districts, hours and mornings, one table for each district and
//! hour: `engineers FIRST_SEED LAST_SEED THREADS [DISTRICT|FILE.osm…] [--hours morning,evening]
//! [--volume 1.0] [--budget 30000] [--without tries]`: without those whose name begins so.
//!
//! Each engineer makes a plan on the first seed, as a player does, and it is judged on all of
//! them: what a plan is worth on the morning it was made for, and on mornings it has not seen.
use std::sync::{Arc, Mutex};

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::engineer::{Engineer, For, yardsticks};
use greenwave_sim::import;
use greenwave_sim::measure::Report;
use greenwave_sim::network::{Control, Lane, Use};
use greenwave_sim::plan::{District, Plan};
use greenwave_sim::scenario::{Bundled, DISTRICTS, GOAL, Goal, Standing};
use greenwave_sim::section;
use greenwave_sim::signal::{Layout, Runs};
use greenwave_sim::trial::run;

const ENGINEERS: [Engineer; 41] = [
    Engineer::Idle,
    Engineer::Cycle(50),
    Engineer::Cycle(120),
    Engineer::Layout(Layout::Facing),
    Engineer::Layout(Layout::LeftApart),
    Engineer::Slow(30),
    Engineer::Dark,
    Engineer::Darkest,
    Engineer::WorkedOut,
    Engineer::Runs(Runs::Answers),
    Engineer::RunsAll(Runs::Answers),
    Engineer::Runs(Runs::Pressure),
    Engineer::RunsAll(Runs::Pressure),
    Engineer::Wave,
    Engineer::WorkedWave,
    Engineer::Looks { trials: 40 },
    Engineer::TurnLanes,
    Engineer::LanesWave,
    Engineer::CycleLanes,
    Engineer::CycleRoad,
    Engineer::BusesFirst(Runs::Fixed),
    Engineer::BusesFirst(Runs::Answers),
    Engineer::BusesFirst(Runs::Pressure),
    Engineer::BusLanes,
    Engineer::ForBuses,
    Engineer::Crossings,
    Engineer::WalksApart,
    Engineer::Shuts { times: false },
    Engineer::Shuts { times: true },
    tries(For::All),
    tries(For::Motors),
    tries(For::Bicycles),
    tries(For::Riders),
    tries(For::Walkers),
    tries(For::Fair),
    whole(For::All),
    whole(For::Motors),
    whole(For::Bicycles),
    whole(For::Riders),
    whole(For::Walkers),
    whole(For::Fair),
];

const fn tries(whom: For) -> Engineer {
    Engineer::Tries { trials: 60, whom }
}

const fn whole(whom: For) -> Engineer {
    Engineer::Whole { trials: 60, whom }
}

/// The lanes a plan marks and the roads it closes, a line for each direction of each.
fn marked(district: &District, plan: &Plan) {
    for (link, lanes) in &plan.lanes {
        let road = district.network.link(*link);
        let one = |lane: &Lane| {
            let of = match lane.of {
                Use::Bicycles => "bicycles",
                Use::Buses => "buses",
                Use::Traffic => "cars",
            };
            let ways = lane.arrows.map_or(String::new(), |arrows| {
                let ways = [
                    (arrows.right, "R"),
                    (arrows.through, "S"),
                    (arrows.left, "L"),
                ];
                let ways: String = ways
                    .into_iter()
                    .filter_map(|(is_shown, way)| is_shown.then_some(way))
                    .collect();
                format!(" {ways}")
            });
            let short = lane
                .short
                .map_or(String::new(), |short| format!(" {short:.0} m"));
            format!("{of}{ways} {:.2}{short}", lane.wide)
        };
        let list = |lanes: &[Lane]| lanes.iter().map(one).collect::<Vec<_>>().join(" | ");
        if !section::is_same(&road.lanes, lanes) {
            println!(
                "- link {link}, {} to {}, {:.0} m: {} instead of {}",
                road.name,
                district.network.name(road.to),
                road.length,
                list(lanes),
                list(&road.lanes)
            );
        }
    }
    for (id, help) in &plan.helps {
        let crossing = &district.network.paths.crossings[*id];
        let half = &crossing.halves[0];
        println!(
            "- crossing {id}, {} at {}: {:?}{}",
            district.network.link(half.link).name,
            crossing
                .junction
                .map_or(format!("{:.0} m", half.at), |at| district.network.name(at)),
            help.guard,
            if help.island { ", an island" } else { "" }
        );
    }
    for (link, shut) in &plan.shut {
        let road = district.network.link(*link);
        println!(
            "- link {link}, {} to {}, {:.0} m: closed to {shut:?}",
            road.name,
            district.network.name(road.to),
            road.length
        );
    }
}

/// What the game asks for on a day, and the most that a cheap single measure and any one save then.
type Asked = (Goal, [f64; 2]);

/// What a plan costs and how each morning went with it.
type Played = (Plan, Vec<Report>);

fn main() {
    let mut args = std::env::args().skip(1);
    let mut number = || {
        args.next()
            .and_then(|text| text.parse::<u64>().ok())
            .expect("FIRST LAST THREADS")
    };
    let (first, last, threads) = (number(), number(), number());
    let (mut hours, mut volume, mut places) = (Hour::ALL.to_vec(), 1.0, Vec::new());
    let mut money = GOAL;
    let mut without = "-".to_owned();
    while let Some(word) = args.next() {
        match word.as_str() {
            "--hours" => {
                let wanted = args.next().expect("hours");
                hours.retain(|hour| wanted.contains(&hour.name().to_lowercase()));
            }
            "--volume" => {
                volume = args
                    .next()
                    .and_then(|text| text.parse().ok())
                    .expect("a volume")
            }
            "--budget" => {
                let budget = args.next().and_then(|text| text.parse().ok());
                money.budget = budget.expect("a budget");
            }
            "--without" => without = args.next().expect("how a name begins"),
            _ => places.push(word),
        }
    }
    let engineers: Vec<Engineer> = ENGINEERS
        .into_iter()
        .filter(|one| !one.name().starts_with(&without))
        .collect();
    if places.is_empty() {
        places = DISTRICTS
            .iter()
            .map(|district| district.id.to_owned())
            .collect();
    }
    for place in places {
        let district = match Bundled::find(&place) {
            Some(bundled) => bundled.open(),
            None => {
                let bytes = std::fs::read(&place).expect("a district or a file");
                let plain = import::read(&place, &bytes).expect("a district");
                Arc::new(District::new(plain))
            }
        };
        for hour in &hours {
            let seeds: Vec<u64> = (first..=last).collect();
            let demands: Vec<Arc<Demand>> = seeds
                .iter()
                .map(|seed| Arc::new(Demand::new(&district, *hour, *seed, volume)))
                .collect();
            // Every engineer on every seed.
            let work = Mutex::new((0..engineers.len()).rev().collect::<Vec<_>>());
            let found: Mutex<Vec<Option<Played>>> = Mutex::new(vec![None; engineers.len()]);
            std::thread::scope(|scope| {
                for _ in 0..threads {
                    scope.spawn(|| {
                        loop {
                            let Some(index) = work.lock().unwrap().pop() else {
                                return;
                            };
                            let plan = engineers[index].plan(&district, &demands[0], &money);
                            let reports = demands
                                .iter()
                                .map(|demand| run(&district, demand, plan.clone()).report)
                                .collect();
                            let entry = (plan, reports);
                            found.lock().unwrap()[index] = Some(entry);
                        }
                    });
                }
            });
            let found: Vec<Played> = found.into_inner().unwrap().into_iter().flatten().collect();
            let idle = &found[0].1;
            // What the game would ask for on each of these days, and the most a cheap single measure
            // and any single one save.
            // Of these days, how many a cheap single measure and any single one meet the goal on.
            let mut meets = [0; 2];
            let goals: Vec<Asked> = demands
                .iter()
                .zip(idle)
                .map(|(demand, before)| {
                    let strain = run(&district, demand, Plan::default()).strain;
                    let mut best = [0.0_f64; 2];
                    let mut tried = Vec::new();
                    for plan in yardsticks(&district, &strain, demand.span, money.budget) {
                        let cost = plan.cost(&district);
                        let after = run(&district, demand, plan).report;
                        let saved = Standing::new(&money, cost, before, &after).saved;
                        tried.push((cost, after));
                        best[1] = best[1].max(saved);
                        if money.is_cheap(cost) {
                            best[0] = best[0].max(saved);
                        }
                    }
                    let goal = Goal {
                        budget: money.budget,
                        ..Goal::set_by(best)
                    };
                    let met = |only_cheap: bool| {
                        tried.iter().any(|(cost, after)| {
                            (!only_cheap || money.is_cheap(*cost))
                                && Standing::new(&goal, *cost, before, after).is_met()
                        })
                    };
                    meets[0] += usize::from(met(true));
                    meets[1] += usize::from(met(false));
                    (goal, best)
                })
                .collect();
            let list = |of: &dyn Fn(&Asked) -> f64| -> String {
                let all = goals.iter().map(|one| format!("{:.0} %", of(one) * 100.0));
                all.collect::<Vec<_>>().join(", ")
            };
            println!(
                "\n## {place}, {}, {} trips, seeds {first} to {last}\n",
                hour.name(),
                demands[0].trips.len()
            );
            println!(
                "Asked for: {}; a cheap single measure saves {}, any {}. A cheap one meets it on {} days, any on {}.\n",
                list(&|one| one.0.saving),
                list(&|one| one.1[0]),
                list(&|one| one.1[1]),
                meets[0],
                meets[1]
            );
            println!(
                "| Engineer | cost | lost each | cars | bicycles | riders | on foot | arrived | saved, own seed | saved, other seeds | better on | goal |"
            );
            println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
            for (engineer, (plan, reports)) in engineers.iter().zip(&found) {
                let cost = plan.cost(&district);
                let mean = |of: &dyn Fn(&Report) -> f64| {
                    reports.iter().map(of).sum::<f64>() / reports.len() as f64
                };
                let saved: Vec<f64> = reports
                    .iter()
                    .zip(idle)
                    .map(|(after, before)| 1.0 - after.all().lost() / before.all().lost())
                    .collect();
                let others = &saved[1.min(saved.len() - 1)..];
                let other = others.iter().sum::<f64>() / others.len() as f64;
                let spread = (others.iter().map(|one| (one - other).powi(2)).sum::<f64>()
                    / others.len().saturating_sub(1).max(1) as f64)
                    .sqrt();
                let met = reports
                    .iter()
                    .zip(idle)
                    .zip(&goals)
                    .filter(|((after, before), (goal, _))| {
                        Standing::new(goal, cost, before, after).is_met()
                    })
                    .count();
                println!(
                    "| {} | € {} | {:.0} s | {:.0} s | {:.0} s | {:.0} s | {:.0} s | {:.1} % | {:+.0} % | {:+.0} % ± {:.0} | {}/{} | {met}/{} |",
                    engineer.name(),
                    cost,
                    mean(&|report| report.all().lost()),
                    mean(&|report| report.motors().lost()),
                    mean(&|report| report.kinds[2].lost()),
                    mean(&|report| report.kinds[3].lost()),
                    mean(&|report| report.on_foot.lost()),
                    100.0 * mean(&|report| report.all().arrived_share()),
                    100.0 * saved[0],
                    100.0 * other,
                    100.0 * spread,
                    others.iter().filter(|one| **one > 0.0).count(),
                    others.len(),
                    reports.len(),
                );
            }
            // What those did who tried everything, to do it by hand.
            let greens = |control: &Control| match control {
                Control::Signals(programme) => {
                    let greens: Vec<u32> = programme.phases.iter().map(|one| one.seconds).collect();
                    format!(
                        "greens {greens:?} from {} s, {:?}{}",
                        programme.offset,
                        programme.runs,
                        if programme.buses { ", buses first" } else { "" }
                    )
                }
                _ => "no signals".into(),
            };
            let told = |plan: &Plan| {
                let there = district.marked(plan);
                for (junction, control) in &plan.controls {
                    println!(
                        "- {} ({junction}): {} instead of {}",
                        district.network.name(*junction),
                        greens(control),
                        greens(&there.controls[*junction])
                    );
                }
                marked(&district, plan);
            };
            for (index, engineer) in engineers.iter().enumerate() {
                if matches!(engineer, Engineer::Tries { .. } | Engineer::Whole { .. }) {
                    println!("\n{}:", engineer.name());
                    told(&found[index].0);
                }
            }
        }
    }
}
