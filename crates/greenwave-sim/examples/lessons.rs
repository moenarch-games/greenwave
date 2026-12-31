//! Every scripted engineer in every lesson: `lessons FIRST_SEED LAST_SEED [LESSON|FILE.json…] [--pupils] [--do STEPS…]`.
//! Each lesson is to be passed by those who do what it teaches and failed by those who do not. With `--do`
//! only the plans given, with `--pupils` how many days each pupil passes (`pupil`): steps joined by `+`, such as `ShortLeft:1-0+Motors:5-4+0:30/20`,
//! `Island:1-2`.
use std::collections::BTreeSet;
use std::sync::Arc;

use greenwave_sim::engineer::{Engineer, For};
use greenwave_sim::foot::{Guard, Help};
use greenwave_sim::lesson::{LESSONS, Lesson, Step, plan as does};
use greenwave_sim::measure::Report;
use greenwave_sim::network::Control;
use greenwave_sim::plan::{Plan, Shut};
use greenwave_sim::pupil::pupils;
use greenwave_sim::scenario::Standing;
use greenwave_sim::section::Tool;
use greenwave_sim::signal::Runs;
use greenwave_sim::trial::run;

const ENGINEERS: [Engineer; 20] = [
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
    Engineer::BusesFirst(Runs::Fixed),
    Engineer::BusLanes,
    Engineer::ForBuses,
    Engineer::Shuts { times: false },
    Engineer::Shuts { times: true },
    Engineer::Tries {
        trials: 40,
        whom: For::Fair,
    },
];

fn step(text: &str) -> Option<Step> {
    let (what, place) = text.split_once(':')?;
    if let Ok(junction) = what.parse() {
        // `2:Answers`, or `2:Fixed/buses` where they know of buses.
        let (way, more) = place.split_once('/').unwrap_or((place, ""));
        let runs = Runs::ALL
            .into_iter()
            .find(|runs| format!("{runs:?}") == way);
        if let Some(runs) = runs {
            return Some(Step::Runs(junction, runs, more == "buses"));
        }
        let greens: Option<Vec<u32>> = place.split('/').map(|text| text.parse().ok()).collect();
        return Some(Step::Greens(junction, greens?.leak()));
    }
    let (from, to) = place.split_once('-')?;
    let ends = [from.parse().ok()?, to.parse().ok()?];
    let help = |guard, island| Some(Step::Help(Help { guard, island }, ends));
    match what {
        "Island" => return help(Guard::Gap, true),
        "Zebra" => return help(Guard::Zebra, false),
        "ZebraIsland" => return help(Guard::Zebra, true),
        _ => {}
    }
    let shut = Shut::ALL
        .into_iter()
        .find(|shut| format!("{shut:?}") == what);
    let tool = Tool::all().find(|tool| format!("{tool:?}") == what);
    shut.map(|shut| Step::Shut(shut, ends))
        .or_else(|| tool.map(|tool| Step::Mark(tool, ends)))
}

/// On how many days each pupil of a lesson passes it, whose plan is made on the day players have.
fn count(lesson: &Lesson, days: std::ops::RangeInclusive<u64>) {
    let (district, goal) = (lesson.open(), lesson.goal());
    let demands: Vec<_> = days.map(|day| lesson.demand(&district, day)).collect();
    let found: Vec<Report> = demands
        .iter()
        .map(|demand| run(&district, demand, Plan::default()).report)
        .collect();
    let nothing = ("nothing", Ok(Plan::default()));
    let all = pupils(lesson)
        .iter()
        .map(|one| (one.name, one.plan(lesson, &district)));
    for (name, plan) in std::iter::once(nothing).chain(all) {
        let plan = match plan {
            Ok(plan) => plan,
            Err(why) => {
                println!("| {} | | {name} | {why} |", lesson.id);
                continue;
            }
        };
        let cost = plan.cost(&district);
        let standings: Vec<Standing> = demands
            .iter()
            .zip(&found)
            .map(|(demand, before)| {
                let after = run(&district, demand, plan.clone()).report;
                Standing::new(&goal, cost, before, &after)
            })
            .collect();
        let passed = standings.iter().filter(|one| one.is_met()).count();
        let saved = |start: f64, pick: fn(f64, f64) -> f64| {
            100.0 * standings.iter().map(|one| one.saved).fold(start, pick)
        };
        let days = standings.len();
        let fails = |what: &str, is_so: fn(&Standing) -> bool| {
            let times = standings.iter().filter(|one| !is_so(one)).count();
            (times > 0).then(|| format!("{what} {times}"))
        };
        let fails: Vec<String> = [
            fails("money", |one| one.is_affordable),
            fails("time", |one| one.saves_enough),
            fails("arrivals", |one| one.all_arrive),
            fails("drivers", |one| one.spares_motors),
            fails("cyclists", |one| one.spares_bicycles),
            fails("riders", |one| one.spares_riders),
            fails("on foot", |one| one.spares_walkers),
        ]
        .into_iter()
        .flatten()
        .collect();
        println!(
            "| {} | {:.0} % | {name} | € {cost} | {passed} of {days} | {:+.0}, {:+.0}, {:+.0} % | {} |",
            lesson.id,
            goal.saving * 100.0,
            saved(f64::INFINITY, f64::min),
            saved(0.0, |a, b| a + b) / days as f64,
            saved(f64::NEG_INFINITY, f64::max),
            fails.join(", ")
        );
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut number = || args.next().and_then(|text| text.parse::<u64>().ok());
    let (first, last) = (number().expect("FIRST"), number().expect("LAST"));
    let mut only: Vec<String> = args.collect();
    let mut given: Vec<(String, Vec<Step>)> = Vec::new();
    if let Some(at) = only.iter().position(|word| word == "--do") {
        for text in only.split_off(at).into_iter().skip(1) {
            let steps = text.split('+').map(|one| step(one).expect("a step"));
            given.push((text.clone(), steps.collect()));
        }
    }
    let counts = only.iter().position(|word| word == "--pupils");
    if let Some(at) = counts {
        only.remove(at);
    }
    let mut lessons = LESSONS.to_vec();
    if !only.is_empty() {
        lessons.retain(|lesson| only.iter().any(|id| id == lesson.id));
        for path in only.iter().filter(|path| path.ends_with(".json")) {
            let text = std::fs::read_to_string(path).expect("a file");
            // A draft of a lesson there is has its name, so that its pupils know it.
            let name = std::path::Path::new(path).file_stem().expect("a name");
            let name = name.to_string_lossy().into_owned();
            lessons.push(Lesson::draft(name.leak(), text.leak()));
        }
    }
    if counts.is_some() {
        println!(
            "| Lesson | asks | who | cost | days passed | saved: least, mean, most | fails by |"
        );
        println!("| --- | --- | --- | --- | --- | --- | --- |");
        for lesson in &lessons {
            count(lesson, first..=last);
        }
        return;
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
        println!("| Engineer | cost | lost each | cars | bicycles | riders | saved | passed |");
        println!("| --- | --- | --- | --- | --- | --- | --- | --- |");
        let mut found: Vec<Report> = Vec::new();
        let mut made = Vec::new();
        let mut plans: Vec<(String, Plan)> = Vec::new();
        for (name, steps) in &given {
            match does(&district, steps) {
                Ok(plan) => plans.push((name.clone(), plan)),
                Err(why) => println!("| {name} | {why} |"),
            }
        }
        if given.is_empty() {
            let demand = lesson.demand(&district, first);
            plans.extend(ENGINEERS.map(|one| (one.name(), one.plan(&district, &demand, &goal))));
        }
        for (name, plan) in plans {
            let cost = plan.cost(&district);
            let (mut lost, mut cars, mut bicycles, mut riders) = (0.0, 0.0, 0.0, 0.0);
            let (mut saved, mut passed) = (0.0, 0);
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
                bicycles += after.kinds[2].lost();
                riders += after.kinds[3].lost();
                saved += standing.saved;
                passed += u32::from(standing.is_met());
            }
            let games = (last - first + 1) as f64;
            println!(
                "| {name} | € {cost} | {:.0} s | {:.0} s | {:.0} s | {:.0} s | {:+.0} % | {passed}/{games} |",
                lost / games,
                cars / games,
                bicycles / games,
                riders / games,
                saved / games * 100.0
            );
            for (junction, control) in &plan.controls {
                if let Control::Signals(programme) = control {
                    let greens: Vec<u32> = programme.phases.iter().map(|one| one.seconds).collect();
                    let from = programme.offset;
                    made.push(format!("{name}: {junction} {greens:?} from {from}"));
                }
            }
        }
        println!("\n{}", made.join("\n"));
    }
}
