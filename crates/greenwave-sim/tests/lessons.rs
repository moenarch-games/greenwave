//! Every lesson is passed by an engineer who does what it teaches, and failed by one who does
//! nothing or something else that is as cheap.
use std::sync::Arc;

use greenwave_sim::demand::Demand;
use greenwave_sim::engineer::Engineer;
use greenwave_sim::foot::{Guard, Help};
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
        "bus" => return steps(district, &[knows(0), knows(1)]),
        "lane" => return steps(district, &[AT_THE_QUEUE, Step::Greens(3, &[30, 26])]),
        "zebra" => return steps(district, &[Step::Help(ZEBRA, [0, 1])]),
        "island" => return steps(district, &[Step::Help(ISLAND, [0, 1])]),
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

/// Fixed signals that know of buses.
const fn knows(junction: usize) -> Step {
    Step::Runs(junction, Runs::Fixed, true)
}

const ZEBRA: Help = Help {
    guard: Guard::Zebra,
    island: false,
};
const ISLAND: Help = Help {
    guard: Guard::Gap,
    island: true,
};

const AT_THE_QUEUE: Step = Step::Mark(Tool::BusForCars, [1, 2]);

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

/// Whether these steps pass a lesson, and whether the budget bears them.
fn passes(id: &str, does: &[Step]) -> [bool; 2] {
    let lesson = Lesson::find(id).expect("a lesson");
    let (district, goal) = (lesson.open(), lesson.goal());
    let demand = lesson.demand(&district, 1);
    let before = run(&district, &demand, Plan::default()).report;
    let plan = steps(&district, does);
    let after = run(&district, &demand, plan.clone()).report;
    let standing = Standing::new(&goal, plan.cost(&district), &before, &after);
    println!("{does:?}: {standing:?}");
    [standing.is_met(), standing.is_affordable]
}

#[test]
fn a_bus_let_through_one_signal_waits_at_the_next() {
    for one in [0, 1] {
        assert_eq!(passes("bus", &[knows(one)]), [false, true]);
    }
    // Nor does more green for its road, or a shorter round.
    for greens in [[46, 22], [30, 12]] {
        let greens: &'static [u32] = Box::leak(Box::new(greens));
        let both = [0, 1].map(|junction| Step::Greens(junction, greens));
        assert_eq!(passes("bus", &both), [false, true]);
    }
}

#[test]
fn a_bus_lane_is_to_be_where_the_queue_is_and_the_signals_set_for_who_is_left() {
    let further_out = Step::Mark(Tool::BusForCars, [0, 1]);
    let times = Step::Greens(3, &[30, 26]);
    for half in [
        &[AT_THE_QUEUE][..],
        &[times],
        &[further_out],
        &[further_out, times],
        &[knows(3)],
    ] {
        assert_eq!(passes("lane", half), [false, true], "{half:?}");
    }
}

#[test]
fn a_zebra_crossing_is_to_be_where_many_cross() {
    for quiet in [[1, 3], [2, 0]] {
        assert_eq!(passes("zebra", &[Step::Help(ZEBRA, quiet)]), [false, true]);
    }
    let everywhere = [[0, 1], [1, 3]].map(|road| Step::Help(ZEBRA, road));
    assert!(!passes("zebra", &everywhere)[1]);
}

/// Whoever drives there pays for a zebra crossing, and both together cost too much.
#[test]
fn where_many_drive_and_many_walk_half_a_road_at_a_time_costs_nobody_time() {
    assert_eq!(
        passes("island", &[Step::Help(ZEBRA, [0, 1])]),
        [false, true]
    );
    let both = Help {
        guard: Guard::Zebra,
        island: true,
    };
    assert!(!passes("island", &[Step::Help(both, [0, 1])])[1]);
}
