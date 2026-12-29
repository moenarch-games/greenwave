//! Every scripted engineer in every lesson: `lessons FIRST_SEED LAST_SEED [LESSON|FILE.json…]`. Each lesson
//! is to be passed by those who do what it teaches and failed by those who do not.
use std::collections::BTreeSet;
use std::sync::Arc;

use greenwave_sim::engineer::{Engineer, For};
use greenwave_sim::lesson::{LESSONS, Lesson};
use greenwave_sim::measure::Report;
use greenwave_sim::network::Control;
use greenwave_sim::plan::Plan;
use greenwave_sim::scenario::Standing;
use greenwave_sim::signal::Runs;
use greenwave_sim::trial::run;

const ENGINEERS: [Engineer; 17] = [
    Engineer::Idle,
    Engineer::Cycle(50),
    Engineer::Cycle(120),
    Engineer::Darkest,
    Engineer::Signed,
    Engineer::WorkedOut,
    Engineer::Wave,
    Engineer::WorkedWave,
    Engineer::Runs(Runs::Answers),
    Engineer::Runs(Runs::Pressure),
    Engineer::Looks { trials: 20 },
    Engineer::TurnLanes,
    Engineer::CycleLanes,
    Engineer::CycleRoad,
    Engineer::Shuts { times: false },
    Engineer::Shuts { times: true },
    Engineer::Tries {
        trials: 40,
        whom: For::Fair,
    },
];

fn main() {
    let mut args = std::env::args().skip(1);
    let mut number = || args.next().and_then(|text| text.parse::<u64>().ok());
    let (first, last) = (number().expect("FIRST"), number().expect("LAST"));
    let only: Vec<String> = args.collect();
    let mut lessons = LESSONS.to_vec();
    if !only.is_empty() {
        lessons.retain(|lesson| only.iter().any(|id| id == lesson.id));
        for path in only.iter().filter(|path| path.ends_with(".json")) {
            let text = std::fs::read_to_string(path).expect("a file");
            lessons.push(Lesson::draft(path.clone().leak(), text.leak()));
        }
    }
    for lesson in &lessons {
        let (district, goal) = (lesson.open(), lesson.goal());
        println!(
            "\n## {}: {}, {:.0} % for € {}\n",
            lesson.id,
            district.network.plain.name,
            goal.saving * 100.0,
            goal.budget
        );
        let network = &district.network;
        for (junction, control) in district.controls.iter().enumerate() {
            if let Control::Signals(programme) = control {
                for phase in &programme.phases {
                    let roads: BTreeSet<&str> = network.junctions[junction]
                        .movements
                        .iter()
                        .enumerate()
                        .filter(|(index, _)| phase.green & (1 << index) != 0)
                        .map(|(_, movement)| network.link(movement.from).name.as_str())
                        .collect();
                    println!("signals {junction}: {} s for {roads:?}", phase.seconds);
                }
            }
        }
        println!();
        println!("| Engineer | cost | lost each | cars | saved | passed |");
        println!("| --- | --- | --- | --- | --- | --- |");
        let mut found: Vec<Report> = Vec::new();
        let mut made = Vec::new();
        for engineer in ENGINEERS {
            let plan = engineer.plan(&district, &lesson.demand(&district, first), &goal);
            let cost = plan.cost(&district);
            let (mut lost, mut cars, mut saved, mut passed) = (0.0, 0.0, 0.0, 0);
            for (index, seed) in (first..=last).enumerate() {
                let demand = lesson.demand(&district, seed);
                if found.len() <= index {
                    let idle = run(&district, &demand, Plan::default());
                    found.push(idle.report);
                }
                let after = run(&Arc::clone(&district), &demand, plan.clone()).report;
                let standing = Standing::new(&goal, cost, &found[index], &after);
                lost += after.all().lost();
                cars += after.kinds[0].lost();
                saved += standing.saved;
                passed += u32::from(standing.is_met());
            }
            let games = (last - first + 1) as f64;
            println!(
                "| {} | € {cost} | {:.0} s | {:.0} s | {:+.0} % | {passed}/{games} |",
                engineer.name(),
                lost / games,
                cars / games,
                saved / games * 100.0
            );
            for (junction, control) in &plan.controls {
                if let Control::Signals(programme) = control {
                    let greens: Vec<u32> = programme.phases.iter().map(|one| one.seconds).collect();
                    let from = programme.offset;
                    made.push(format!(
                        "{}: {junction} {greens:?} from {from}",
                        engineer.name()
                    ));
                }
            }
        }
        println!("\n{}", made.join("\n"));
    }
}
