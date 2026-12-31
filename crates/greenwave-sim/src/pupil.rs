//! What scripted pupils do in each lesson: what it teaches, and the half of it, or the same where it
//! does not belong. The first are to pass on nearly every day, the others on hardly any, or passing a
//! lesson says nothing. Tests and `examples/lessons` use them.

use std::sync::Arc;

use crate::engineer::Engineer;
use crate::foot::{Guard, Help};
use crate::lesson::{Lesson, Step, plan};
use crate::network::Control;
use crate::plan::{Command, District, Plan, Shut};
use crate::section::Tool;
use crate::signal::Runs;

/// What a pupil does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    Steps(&'static [Step]),
    /// Has the times of these signals worked out from the hour as found.
    WorkOut(&'static [usize]),
    /// Gives the road between these junctions the right of way where nobody has it.
    Sign([usize; 2]),
    /// The green wave from the west, but only at the first so many signals after the first.
    Wave(usize),
}

pub struct Pupil {
    pub name: &'static str,
    /// Whether that is what the lesson teaches.
    pub is_right: bool,
    pub does: Does,
}

const fn right(name: &'static str, does: Does) -> Pupil {
    Pupil {
        name,
        is_right: true,
        does,
    }
}

const fn half(name: &'static str, does: Does) -> Pupil {
    Pupil {
        name,
        is_right: false,
        does,
    }
}

const fn steps(name: &'static str, steps: &'static [Step]) -> Pupil {
    half(name, Does::Steps(steps))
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
const FURTHER_OUT: Step = Step::Mark(Tool::BusForCars, [0, 1]);
const TIMES: Step = Step::Greens(3, &[30, 26]);
const CLOSED: Step = Step::Shut(Shut::Motors, [5, 6]);
const CYCLES: [Step; 3] = [
    Step::Mark(Tool::CycleForCars, [1, 0]),
    Step::Mark(Tool::CycleForCars, [0, 2]),
    Step::Mark(Tool::CycleForCars, [2, 3]),
];

/// Those who come to a lesson, whoever does what it teaches first. Nobody has to be told that whoever
/// does nothing does not pass.
#[must_use]
pub fn pupils(lesson: &Lesson) -> &'static [Pupil] {
    match lesson.id {
        "stop" => {
            const {
                &[
                    right(
                        "long greens on Mill Road",
                        Does::Steps(&[Step::Greens(0, &[40, 14])]),
                    ),
                    steps("a little more", &[Step::Greens(0, &[16, 14])]),
                    steps("long greens for both", &[Step::Greens(0, &[40, 40])]),
                ]
            }
        }
        "bend" => {
            const {
                &[
                    right(
                        "more green for Quay Road",
                        Does::Steps(&[Step::Greens(0, &[34, 24])]),
                    ),
                    steps("more for Station Road", &[Step::Greens(0, &[24, 34])]),
                    steps("more for both", &[Step::Greens(0, &[34, 34])]),
                ]
            }
        }
        "first" => {
            const {
                &[
                    right("Orchard Road first", Does::Sign([1, 0])),
                    half("Ladder Lane first", Does::Sign([3, 0])),
                ]
            }
        }
        "count" => {
            const {
                &[
                    right("both worked out", Does::WorkOut(&[0, 1])),
                    half("the first alone", Does::WorkOut(&[0])),
                    half("the second alone", Does::WorkOut(&[1])),
                ]
            }
        }
        "wave" => {
            const {
                &[
                    right("the whole road", Does::Wave(3)),
                    half("the first neighbour alone", Does::Wave(1)),
                    half("two of three", Does::Wave(2)),
                ]
            }
        }
        "night" => {
            const {
                &[
                    right(
                        "actuated",
                        Does::Steps(&[Step::Runs(0, Runs::Answers, false)]),
                    ),
                    half("times worked out", Does::WorkOut(&[0])),
                ]
            }
        }
        "full" => {
            const {
                &[
                    right(
                        "pressure at both",
                        Does::Steps(&[
                            Step::Runs(0, Runs::Pressure, false),
                            Step::Runs(1, Runs::Pressure, false),
                        ]),
                    ),
                    steps(
                        "pressure at the first",
                        &[Step::Runs(0, Runs::Pressure, false)],
                    ),
                    steps(
                        "pressure at the second",
                        &[Step::Runs(1, Runs::Pressure, false)],
                    ),
                    steps(
                        "actuated at both",
                        &[
                            Step::Runs(0, Runs::Answers, false),
                            Step::Runs(1, Runs::Answers, false),
                        ],
                    ),
                ]
            }
        }
        "turn" => {
            const {
                &[
                    right(
                        "a short lane west of the junction",
                        Does::Steps(&[Step::Mark(Tool::ShortLeft, [1, 0])]),
                    ),
                    half("Harbour Lane first", Does::Sign([3, 0])),
                ]
            }
        }
        "cycle" => {
            const {
                &[
                    right("on the long stretch", Does::Steps(&[CYCLES[2]])),
                    steps("behind the signals", &[CYCLES[1]]),
                    steps("before the signals", &[CYCLES[0]]),
                    steps("on the whole street", &CYCLES),
                ]
            }
        }
        "shut" => {
            const {
                &[
                    right(
                        "closed, and green for them",
                        Does::Steps(&[CLOSED, Step::Greens(0, &[20, 15])]),
                    ),
                    steps("closed alone", &[CLOSED]),
                    steps("the green alone", &[Step::Greens(0, &[20, 15])]),
                ]
            }
        }
        "bus" => {
            const {
                &[
                    right(
                        "both know of the buses",
                        Does::Steps(&[
                            Step::Runs(0, Runs::Fixed, true),
                            Step::Runs(1, Runs::Fixed, true),
                        ]),
                    ),
                    steps("the first alone", &[Step::Runs(0, Runs::Fixed, true)]),
                    steps("the second alone", &[Step::Runs(1, Runs::Fixed, true)]),
                    steps(
                        "more green for the buses' road",
                        &[Step::Greens(0, &[40, 24]), Step::Greens(1, &[40, 24])],
                    ),
                    steps(
                        "a shorter round",
                        &[Step::Greens(0, &[30, 12]), Step::Greens(1, &[30, 12])],
                    ),
                ]
            }
        }
        "lane" => {
            const {
                &[
                    right(
                        "at the queue, and other times",
                        Does::Steps(&[AT_THE_QUEUE, TIMES]),
                    ),
                    steps("the lane alone", &[AT_THE_QUEUE]),
                    steps("the times alone", &[TIMES]),
                    steps("further out", &[FURTHER_OUT]),
                    steps("further out, and other times", &[FURTHER_OUT, TIMES]),
                    steps(
                        "signals that know of the buses",
                        &[Step::Runs(3, Runs::Fixed, true)],
                    ),
                ]
            }
        }
        "zebra" => {
            const {
                &[
                    right(
                        "where many cross",
                        Does::Steps(&[Step::Help(ZEBRA, [0, 1])]),
                    ),
                    steps("a quiet place", &[Step::Help(ZEBRA, [1, 3])]),
                    steps("the other quiet place", &[Step::Help(ZEBRA, [2, 0])]),
                ]
            }
        }
        "island" => {
            const {
                &[
                    right("an island", Does::Steps(&[Step::Help(ISLAND, [0, 1])])),
                    steps("a zebra crossing", &[Step::Help(ZEBRA, [0, 1])]),
                ]
            }
        }
        _ => &[],
    }
}

impl Pupil {
    /// The plan of the pupil, made on the day that players have.
    ///
    /// # Errors
    ///
    /// Which step cannot be taken and why.
    pub fn plan(&self, lesson: &Lesson, district: &Arc<District>) -> Result<Plan, String> {
        let network = &district.network;
        let start = Plan::default();
        let only = |whole: Plan, some: &[usize]| {
            let kept = whole.controls.into_iter();
            Plan {
                controls: kept
                    .filter(|(junction, _)| some.contains(junction))
                    .collect(),
                ..Plan::default()
            }
        };
        let demand = || lesson.demand(district, 1);
        match self.does {
            Does::Steps(steps) => plan(district, steps),
            Does::WorkOut(some) => {
                let whole = Engineer::WorkedOut.plan(district, &demand(), &lesson.goal());
                Ok(only(whole, some))
            }
            Does::Wave(signals) => {
                let whole = Engineer::Wave.plan(district, &demand(), &lesson.goal());
                Ok(only(whole, &[0, 1, 2, 3][..=signals]))
            }
            Does::Sign([from, junction]) => {
                let named = |link: &usize| &network.link(*link).name;
                let arriving = &network.junctions[junction].arriving;
                let road = arriving
                    .iter()
                    .find(|link| network.link(**link).from == from);
                let road = named(road.ok_or("no such road")?);
                let major = arriving.iter().filter(|link| named(link) == road);
                let control = Some(Control::Priority {
                    major: major.copied().collect(),
                    halt: false,
                });
                start.with(district, &Command::SetControl { junction, control })
            }
        }
    }
}
