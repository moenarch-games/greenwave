//! Every lesson is passed by whoever does what it teaches, and failed by whoever does nothing, half
//! of it, or the same in the wrong place. On one day that may be chance, so it is asked of several.
//! `examples/lessons --pupils` counts more of them.
use std::sync::Arc;

use greenwave_sim::foot::{Guard, Help};
use greenwave_sim::lesson::{LESSONS, Lesson, Step, plan as does};
use greenwave_sim::plan::Plan;
use greenwave_sim::pupil::pupils;
use greenwave_sim::scenario::Standing;
use greenwave_sim::trial::run;

/// The day players have, and three on which no lesson was tuned.
const DAYS: [u64; 4] = [1, 901, 902, 903];

fn check(lesson: &Lesson) {
    let (district, goal) = (lesson.open(), lesson.goal());
    let plans: Vec<(&str, bool, Plan)> = pupils(lesson)
        .iter()
        .map(|one| {
            let plan = one.plan(lesson, &district).expect("a plan");
            (one.name, one.is_right, plan)
        })
        .collect();
    assert!(
        plans[0].1 && plans.len() > 1,
        "{}: who tries it?",
        lesson.id
    );
    for day in DAYS {
        let demand = lesson.demand(&district, day);
        let before = run(&district, &demand, Plan::default()).report;
        assert!(!Standing::new(&goal, 0, &before, &before).is_met());
        for (name, is_right, plan) in &plans {
            let after = run(&Arc::clone(&district), &demand, plan.clone()).report;
            let standing = Standing::new(&goal, plan.cost(&district), &before, &after);
            let id = lesson.id;
            assert_eq!(
                standing.is_met(),
                *is_right,
                "{id}, {name}, day {day}: {standing:?}"
            );
            assert!(standing.is_affordable, "{id}: {name} is only too dear");
        }
    }
}

/// A test for each, so that they run beside each other.
macro_rules! each {
    ($($id:ident)*) => {
        $(#[test]
        fn $id() {
            check(Lesson::find(stringify!($id)).expect("a lesson"));
        })*

        #[test]
        fn every_lesson_is_tried() {
            assert_eq!(LESSONS.map(|lesson| lesson.id), [$(stringify!($id)),*]);
        }
    };
}

each!(stop bend first count wave night full turn cycle shut bus lane zebra island);

fn is_affordable(id: &str, steps: &[Step]) -> bool {
    let lesson = Lesson::find(id).expect("a lesson");
    let (district, goal) = (lesson.open(), lesson.goal());
    does(&district, steps).expect("a plan").cost(&district) <= goal.budget
}

/// What would pass without a choice is too dear.
#[test]
fn there_is_no_money_for_help_everywhere() {
    let zebra = Help {
        guard: Guard::Zebra,
        island: false,
    };
    let both = Help {
        island: true,
        ..zebra
    };
    let everywhere = [[0, 1], [1, 3]].map(|road| Step::Help(zebra, road));
    assert!(!is_affordable("zebra", &everywhere));
    assert!(!is_affordable("island", &[Step::Help(both, [0, 1])]));
}
