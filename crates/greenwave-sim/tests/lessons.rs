//! Every lesson is passed by whoever does what it teaches, and failed by whoever does nothing, half
//! of it, or the same in the wrong place. On a single day that may be chance, so it is asked of a dozen.
//! `examples/lessons --pupils` counts more of them.
use greenwave_sim::foot::{Guard, Help};
use greenwave_sim::lesson::{LESSONS, Lesson, Step, plan as does};
use greenwave_sim::plan::Plan;
use greenwave_sim::pupil::pupils;
use greenwave_sim::scenario::Standing;
use greenwave_sim::trial::run;

/// Days on which no lesson was tuned.
const DAYS: std::ops::RangeInclusive<u64> = 901..=912;

fn check(lesson: &Lesson) {
    let (district, goal, id) = (lesson.open(), lesson.goal(), lesson.id);
    let passes = |day: u64, plans: &[Plan]| -> Vec<bool> {
        let demand = lesson.demand(&district, day);
        let before = run(&district, &demand, Plan::default()).report;
        assert!(!Standing::new(&goal, 0, &before, &before).is_met());
        let one = |plan: &Plan| {
            let after = run(&district, &demand, plan.clone()).report;
            let standing = Standing::new(&goal, plan.cost(&district), &before, &after);
            assert!(standing.is_affordable, "{id}: somebody is only too dear");
            standing.is_met()
        };
        plans.iter().map(one).collect()
    };
    let pupils = pupils(lesson);
    assert!(
        pupils.len() > 1 && pupils[0].is_right,
        "{id}: who tries it?"
    );
    let plans: Vec<Plan> = pupils
        .iter()
        .map(|one| one.plan(lesson, &district).expect("a plan"))
        .collect();
    // Everybody plays the first day, so on that one nothing may be left to chance.
    let first = passes(1, &plans);
    let mut passed = vec![0; plans.len()];
    for day in DAYS {
        for (sum, is_met) in passed.iter_mut().zip(passes(day, &plans)) {
            *sum += usize::from(is_met);
        }
    }
    let days = DAYS.count();
    for ((one, first), passed) in pupils.iter().zip(first).zip(passed) {
        let name = one.name;
        assert_eq!(first, one.is_right, "{id}, {name}, on the day players have");
        let is_so = if one.is_right {
            passed + 1 >= days
        } else {
            passed * 3 <= days
        };
        assert!(is_so, "{id}, {name}: passes on {passed} of {days} days");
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
