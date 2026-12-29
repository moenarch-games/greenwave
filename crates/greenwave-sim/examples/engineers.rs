//! Scripted engineers on the same districts, hours and mornings, one table for each district and
//! hour: `engineers FIRST_SEED LAST_SEED THREADS [DISTRICT|FILE.osm…] [--hours morning,evening]
//! [--volume 1.0]`.
//!
//! Each engineer makes a plan on the first seed, as a player does, and it is judged on all of
//! them: what a plan is worth on the morning it was made for, and on mornings it has not seen.
use std::sync::{Arc, Mutex};

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::engineer::Engineer;
use greenwave_sim::import;
use greenwave_sim::measure::Report;
use greenwave_sim::network::Control;
use greenwave_sim::plan::{District, Plan};
use greenwave_sim::scenario::{Bundled, DISTRICTS, GOAL, Standing};
use greenwave_sim::signal::{Layout, Runs};
use greenwave_sim::trial::run;

const ENGINEERS: [Engineer; 18] = [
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
    Engineer::Looks { trials: 12 },
    Engineer::Looks { trials: 40 },
    Engineer::Both { trials: 40 },
];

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
            _ => places.push(word),
        }
    }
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
            let work = Mutex::new((0..ENGINEERS.len()).rev().collect::<Vec<_>>());
            let found: Mutex<Vec<Option<Played>>> = Mutex::new(vec![None; ENGINEERS.len()]);
            std::thread::scope(|scope| {
                for _ in 0..threads {
                    scope.spawn(|| {
                        loop {
                            let Some(index) = work.lock().unwrap().pop() else {
                                return;
                            };
                            let plan = ENGINEERS[index].plan(&district, &demands[0], &GOAL);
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
            println!(
                "\n## {place}, {}, {} trips, seeds {first} to {last}\n",
                hour.name(),
                demands[0].trips.len()
            );
            println!(
                "| Engineer | cost | lost each | cars | bicycles | arrived | saved, own seed | saved, other seeds | better on | goal |"
            );
            println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
            for (engineer, (plan, reports)) in ENGINEERS.iter().zip(&found) {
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
                    .filter(|(after, before)| Standing::new(&GOAL, cost, before, after).is_met())
                    .count();
                println!(
                    "| {} | € {} | {:.0} s | {:.0} s | {:.0} s | {:.1} % | {:+.0} % | {:+.0} % ± {:.0} | {}/{} | {met}/{} |",
                    engineer.name(),
                    cost,
                    mean(&|report| report.all().lost()),
                    mean(&|report| report.motors().lost()),
                    mean(&|report| report.kinds[2].lost()),
                    100.0 * mean(&|report| report.all().arrived_share()),
                    100.0 * saved[0],
                    100.0 * other,
                    100.0 * spread,
                    others.iter().filter(|one| **one > 0.0).count(),
                    others.len(),
                    reports.len(),
                );
            }
            // What the one who looks a little did, to try it by hand.
            let looks = ENGINEERS
                .iter()
                .position(|one| *one == Engineer::Looks { trials: 12 });
            let greens = |control: &Control| match control {
                Control::Signals(programme) => {
                    let greens: Vec<u32> = programme.phases.iter().map(|one| one.seconds).collect();
                    format!(
                        "greens {greens:?} from {} s, {:?}",
                        programme.offset, programme.runs
                    )
                }
                _ => "no signals".into(),
            };
            for (junction, control) in &found[looks.expect("somebody looks")].0.controls {
                println!(
                    "\n{}: {} instead of {}",
                    district.network.name(*junction),
                    greens(control),
                    greens(&district.controls[*junction])
                );
            }
        }
    }
}
