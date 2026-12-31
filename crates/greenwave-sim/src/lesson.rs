//! Lessons: small places made for one idea each. A lesson is a district like any other with a goal
//! of its own, passed when the same people lose so much less, and by nothing else. The words are
//! the client's.

use std::sync::Arc;

use serde::Deserialize;

use crate::demand::{Demand, Hour};
use crate::foot::Help;
use crate::network::{Control, JunctionId, LinkId};
use crate::plan::{Command, District, Plan, Shut};
use crate::scenario::Goal;
use crate::section::Tool;
use crate::signal::Runs;
use crate::sketch::Sketch;

/// A lesson that comes with the game.
#[derive(Clone, Copy, Debug)]
pub struct Lesson {
    /// What saves and progress call it.
    pub id: &'static str,
    file: &'static str,
}

/// In the order they are taught.
pub const LESSONS: [Lesson; 14] = [
    lesson("stop", include_str!("../lessons/stop.json")),
    lesson("bend", include_str!("../lessons/bend.json")),
    lesson("first", include_str!("../lessons/first.json")),
    lesson("count", include_str!("../lessons/count.json")),
    lesson("wave", include_str!("../lessons/wave.json")),
    lesson("night", include_str!("../lessons/night.json")),
    lesson("full", include_str!("../lessons/full.json")),
    lesson("turn", include_str!("../lessons/turn.json")),
    lesson("cycle", include_str!("../lessons/cycle.json")),
    lesson("shut", include_str!("../lessons/shut.json")),
    lesson("bus", include_str!("../lessons/bus.json")),
    lesson("lane", include_str!("../lessons/lane.json")),
    lesson("zebra", include_str!("../lessons/zebra.json")),
    lesson("island", include_str!("../lessons/island.json")),
];

const fn lesson(id: &'static str, file: &'static str) -> Lesson {
    Lesson { id, file }
}

/// The file of a lesson.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Book {
    pub hour: Hour,
    /// Minutes in which people set out, and after which the lesson is judged.
    pub minutes: u64,
    pub judged: u64,
    pub goal: Goal,
    pub place: Sketch,
}

impl Lesson {
    /// A lesson that is not in the game yet, to try it out.
    #[must_use]
    pub const fn draft(id: &'static str, file: &'static str) -> Self {
        lesson(id, file)
    }

    #[must_use]
    pub fn find(id: &str) -> Option<&'static Self> {
        LESSONS.iter().find(|lesson| lesson.id == id)
    }

    /// # Panics
    ///
    /// If the file is wrong, which a test rules out.
    #[must_use]
    pub fn book(&self) -> Book {
        serde_json::from_str(self.file).unwrap_or_else(|why| panic!("lesson {}: {why}", self.id))
    }

    /// # Panics
    ///
    /// If the place cannot be opened, which a test rules out.
    #[must_use]
    pub fn open(&self) -> Arc<District> {
        let place = self.book().place.open();
        Arc::new(place.unwrap_or_else(|why| panic!("lesson {}: {why}", self.id)))
    }

    #[must_use]
    pub fn goal(&self) -> Goal {
        self.book().goal
    }

    #[must_use]
    pub fn demand(&self, district: &District, seed: u64) -> Arc<Demand> {
        let book = self.book();
        Arc::new(Demand::streams(
            district,
            &book.place,
            book.hour,
            [book.minutes * 60, book.judged * 60],
            seed,
        ))
    }
}

/// One thing done to a place drawn by hand, whose roads are known by the junctions they join.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// A marking on the road from one junction to the next.
    Mark(Tool, [JunctionId; 2]),
    Shut(Shut, [JunctionId; 2]),
    /// Seconds of green, phase by phase.
    Greens(JunctionId, &'static [u32]),
    /// Signals run so, and whether they know of buses.
    Runs(JunctionId, Runs, bool),
    /// Help for people on foot in the middle of the road from one junction to the next.
    Help(Help, [JunctionId; 2]),
    /// A green in which everybody on foot walks and nobody drives.
    WalkApart(JunctionId),
}

/// The plan of somebody who does this and no more.
///
/// # Errors
///
/// Which step cannot be taken and why.
pub fn plan(district: &Arc<District>, steps: &[Step]) -> Result<Plan, String> {
    let mut plan = Plan::default();
    let road = |[from, to]: [JunctionId; 2]| -> Result<LinkId, String> {
        let links = district.network.links();
        links
            .iter()
            .position(|link| link.from == from && link.to == to && link.is_open())
            .ok_or_else(|| format!("no road from {from} to {to}"))
    };
    for step in steps {
        let failed = |why: String| format!("{step:?}: {why}");
        let marked = &district.marked(&plan);
        let command = match *step {
            Step::Mark(tool, ends) => {
                let offer = plan.offer(district, tool, road(ends)?, false);
                let lanes = offer.map_err(failed)?.lanes;
                Command::SetLanes { lanes }
            }
            Step::Shut(shut, ends) => {
                let link = road(ends)?;
                let both = [Some(link), district.network.link(link).opposite];
                Command::SetShut {
                    links: both.into_iter().flatten().collect(),
                    shut: Some(shut),
                }
            }
            Step::Runs(junction, runs, buses) => {
                let Control::Signals(found) = plan.control(marked, junction) else {
                    return Err(failed("no signals there".into()));
                };
                let mut programme = found.clone();
                (programme.runs, programme.buses) = (runs, buses);
                let control = Some(Control::Signals(programme));
                Command::SetControl { junction, control }
            }
            Step::Help(help, ends) => {
                let paths = &marked.network.paths;
                let crossing = paths
                    .between(&marked.network, ends)
                    .ok_or_else(|| failed("nobody crosses there".into()))?;
                Command::SetHelp {
                    crossing,
                    help: Some(help),
                }
            }
            Step::WalkApart(junction) => {
                let Control::Signals(found) = plan.control(marked, junction) else {
                    return Err(failed("no signals there".into()));
                };
                let programme = found.with_walk(&marked.network, junction, true);
                Command::SetControl {
                    junction,
                    control: Some(Control::Signals(programme)),
                }
            }
            Step::Greens(junction, greens) => {
                let Control::Signals(found) = plan.control(marked, junction) else {
                    return Err(failed("no signals there".into()));
                };
                let mut programme = found.clone();
                for (phase, seconds) in programme.phases.iter_mut().zip(greens) {
                    phase.seconds = *seconds;
                }
                Command::SetControl {
                    junction,
                    control: Some(Control::Signals(programme)),
                }
            }
        };
        plan = plan.with(district, &command).map_err(failed)?;
    }
    Ok(plan)
}
