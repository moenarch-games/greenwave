//! Every lesson is passed by an engineer who does what it teaches, and failed by one who does
//! nothing or something else that is as cheap.
use greenwave_sim::engineer::Engineer;
use greenwave_sim::lesson::{LESSONS, Lesson};
use greenwave_sim::plan::Plan;
use greenwave_sim::scenario::Standing;
use greenwave_sim::signal::Runs;
use greenwave_sim::trial::run;

fn taught(lesson: &Lesson) -> Engineer {
    match lesson.id {
        "stop" => Engineer::Looks { trials: 20 },
        "bend" => Engineer::Looks { trials: 20 },
        "first" => Engineer::Signed,
        "count" => Engineer::WorkedOut,
        "wave" => Engineer::Wave,
        "night" => Engineer::RunsAll(Runs::Answers),
        "full" => Engineer::RunsAll(Runs::Pressure),
        id => panic!("nobody has tried lesson {id}"),
    }
}

#[test]
fn whoever_does_what_a_lesson_teaches_passes_and_whoever_does_nothing_does_not() {
    for lesson in &LESSONS {
        let (district, goal) = (lesson.open(), lesson.goal());
        let demand = lesson.demand(&district, 1);
        let before = run(&district, &demand, Plan::default()).report;
        assert!(!Standing::new(&goal, 0, &before, &before).is_met());
        let plan = taught(lesson).plan(&district, &demand, &goal);
        let after = run(&district, &demand, plan.clone()).report;
        let standing = Standing::new(&goal, plan.cost(&district), &before, &after);
        assert!(standing.is_met(), "{}: {standing:?}", lesson.id);
    }
}
