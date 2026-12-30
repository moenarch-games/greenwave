//! Every lesson is passed by an engineer who does what it teaches, and failed by one who does
//! nothing or something else that is as cheap.
use std::sync::Arc;

use greenwave_sim::demand::Demand;
use greenwave_sim::engineer::Engineer;
use greenwave_sim::lesson::{LESSONS, Lesson, Step, plan as does};
use greenwave_sim::plan::{District, Plan, Shut};
use greenwave_sim::scenario::{Goal, Standing};
use greenwave_sim::section::Tool;
use greenwave_sim::signal::Runs;
use greenwave_sim::trial::run;

fn taught(lesson: &Lesson, district: &Arc<District>, demand: &Arc<Demand>, goal: &Goal) -> Plan {
    let engineer = match lesson.id {
        "turn" => return steps(district, &[Step::Mark(Tool::ShortLeft, [1, 0])]),
        "shut" => {
            let closed = Step::Shut(Shut::Motors, [5, 6]);
            return steps(district, &[closed, Step::Greens(0, &[20, 15])]);
        }
        "cycle" => return steps(district, &[Step::Mark(Tool::CycleForCars, [2, 3])]),
        "stop" => Engineer::Looks { trials: 20 },
        "bend" => Engineer::Looks { trials: 20 },
        "first" => Engineer::Signed,
        "count" => Engineer::WorkedOut,
        "wave" => Engineer::Wave,
        "night" => Engineer::RunsAll(Runs::Answers),
        "full" => Engineer::RunsAll(Runs::Pressure),
        id => panic!("nobody has tried lesson {id}"),
    };
    engineer.plan(district, demand, goal)
}

fn steps(district: &Arc<District>, steps: &[Step]) -> Plan {
    does(district, steps).expect("a plan")
}

#[test]
fn whoever_does_what_a_lesson_teaches_passes_and_whoever_does_nothing_does_not() {
    for lesson in &LESSONS {
        let (district, goal) = (lesson.open(), lesson.goal());
        let demand = lesson.demand(&district, 1);
        let before = run(&district, &demand, Plan::default()).report;
        assert!(!Standing::new(&goal, 0, &before, &before).is_met());
        let plan = taught(lesson, &district, &demand, &goal);
        let after = run(&district, &demand, plan.clone()).report;
        let standing = Standing::new(&goal, plan.cost(&district), &before, &after);
        assert!(standing.is_met(), "{}: {standing:?}", lesson.id);
    }
}

/// Its lesson takes both: the closure alone moves the queue, the times alone leave it where it is.
#[test]
fn closing_a_street_alone_only_moves_its_queue() {
    let lesson = Lesson::find("shut").expect("a lesson");
    let (district, goal) = (lesson.open(), lesson.goal());
    let demand = lesson.demand(&district, 1);
    let before = run(&district, &demand, Plan::default()).report;
    let closed = Step::Shut(Shut::Motors, [5, 6]);
    let times = Step::Greens(0, &[20, 15]);
    for half in [closed, times] {
        let plan = steps(&district, &[half]);
        let after = run(&district, &demand, plan.clone()).report;
        let standing = Standing::new(&goal, plan.cost(&district), &before, &after);
        assert!(!standing.is_met(), "{half:?}: {standing:?}");
    }
}

/// The same marking on another stretch of the same road, where the queue needs both lanes.
#[test]
fn a_cycle_lane_where_cars_queue_does_not_pass_its_lesson() {
    let lesson = Lesson::find("cycle").expect("a lesson");
    let (district, goal) = (lesson.open(), lesson.goal());
    let demand = lesson.demand(&district, 1);
    let before = run(&district, &demand, Plan::default()).report;
    let near = Step::Mark(Tool::CycleForCars, [0, 2]);
    let far = Step::Mark(Tool::CycleForCars, [2, 3]);
    let before_it = Step::Mark(Tool::CycleForCars, [1, 0]);
    for wrong in [&[near][..], &[before_it], &[before_it, near, far]] {
        let plan = steps(&district, wrong);
        let after = run(&district, &demand, plan.clone()).report;
        let standing = Standing::new(&goal, plan.cost(&district), &before, &after);
        assert!(!standing.is_met(), "{wrong:?}: {standing:?}");
        assert!(standing.is_affordable, "{wrong:?} is only too dear");
    }
}
