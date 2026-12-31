//! People on foot: where they walk, when they cross, and who waits for whom.

use std::sync::Arc;

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::foot::{Paths, Step};
use greenwave_sim::network::Control;
use greenwave_sim::plan::{Command, District, Plan};
use greenwave_sim::scenario::DISTRICTS;
use greenwave_sim::signal::{Programme, Runs};
use greenwave_sim::vehicle::Place;
use greenwave_sim::world::World;

fn kolde() -> (Arc<District>, Arc<Demand>) {
    let district = DISTRICTS[1].open();
    let demand = Arc::new(Demand::new(&district, Hour::Morning, 1, 1.0));
    (district, demand)
}

#[test]
fn a_crossroads_has_four_corners_and_four_crossings() {
    let (district, _) = kolde();
    let network = &district.network;
    let paths: &Paths = &network.paths;
    let mut seen = 0;
    for (junction, at) in paths.at.iter().enumerate() {
        let place = &network.junctions[junction];
        let both = |link: &&usize| network.link(**link).opposite.is_some();
        let is_plain = place
            .arriving
            .iter()
            .chain(&place.leaving)
            .all(|link| both(&link));
        if !is_plain || place.arriving.len() != 4 || at.len() != 4 {
            continue;
        }
        seen += 1;
        let mut corners: Vec<usize> = at.iter().flat_map(|id| paths.crossings[*id].ends).collect();
        corners.sort_unstable();
        // Each corner lies between two crossings.
        assert!(corners.chunks(2).all(|two| two[0] == two[1]));
        corners.dedup();
        assert_eq!(corners.len(), 4);
    }
    assert!(seen > 0);
}

#[test]
fn whoever_walks_goes_from_door_to_door_whatever_the_plan() {
    let (district, demand) = kolde();
    assert!(demand.strolls.len() > 100, "{}", demand.strolls.len());
    let paths = &district.network.paths;
    for stroll in &demand.strolls {
        let (way, metres) = paths.way(stroll.from, stroll.to, |_| Some(0.0)).unwrap();
        assert!(!way.is_empty() && metres > 0.0);
    }
    // Marking lanes anew makes new crossings over the same corners.
    let link = (0..district.network.links().len())
        .find(|link| {
            greenwave_sim::section::Tool::CycleLanes
                .marks(&district.network, *link)
                .is_some()
        })
        .unwrap();
    let marks = greenwave_sim::section::Tool::CycleLanes
        .marks(&district.network, link)
        .unwrap();
    let lanes = marks
        .into_iter()
        .map(|(link, lanes)| (link, Some(lanes)))
        .collect();
    let plan = Plan::default().with(&district, &Command::SetLanes { lanes });
    if let Ok(plan) = plan {
        let marked = district.marked(&plan.lanes);
        assert_eq!(marked.network.paths.corners.len(), paths.corners.len());
        let again = Demand::new(&marked, Hour::Morning, 1, 1.0);
        assert_eq!(again.strolls, demand.strolls);
    }
}

/// How often somebody drives over the part of a crossing somebody else walks on, in all ways of
/// running signals.
#[test]
fn nobody_is_run_over() {
    let (district, demand) = kolde();
    for runs in [Runs::Fixed, Runs::Answers, Runs::Pressure] {
        let mut plan = Plan::default();
        for (junction, old) in greenwave_sim::engineer::signals(&district, &plan.clone()) {
            let control = Some(Control::Signals(Programme { runs, ..old }));
            plan = plan
                .with(&district, &Command::SetControl { junction, control })
                .unwrap();
        }
        let mut world = World::new(Arc::clone(&district), Arc::clone(&demand), plan);
        let (mut hit, mut crossed) = (Vec::new(), 0);
        for _ in 0..3_600 {
            world.tick();
            for (id, over) in world.feet.over.iter().enumerate() {
                let crossing = &district.network.paths.crossings[id];
                for number in over {
                    let me = world.feet.walkers[*number].as_ref().unwrap();
                    let Step::Over { back, .. } = me.way[me.leg] else {
                        panic!("not on a crossing");
                    };
                    crossed += 1;
                    let mut from = 0.0;
                    let mut halves = crossing.halves.clone();
                    if back {
                        halves.reverse();
                    }
                    let half = halves.iter().find(|half| {
                        from += half.wide;
                        me.gone < from
                    });
                    let Some(half) = half else { continue };
                    let is_there = |link: usize, front: f64, rear: f64| {
                        link == half.link && front > half.at + 0.2 && rear < half.at - 0.2
                    };
                    for them in world
                        .vehicles
                        .iter()
                        .flatten()
                        .filter(|one| one.speed > 2.0)
                    {
                        let on_it = match them.place {
                            Place::Link(link, _) => is_there(link, them.at, them.rear()),
                            Place::Turn(_) => false,
                        };
                        if on_it {
                            hit.push((world.tick, id, crossing.junction, *number, them.trip));
                        }
                    }
                }
            }
        }
        assert!(crossed > 1_000, "{crossed}");
        let part = hit.len() as f64 / f64::from(crossed);
        assert!(part < 0.002, "{runs:?}: {part} of {crossed}: {hit:?}");
    }
}

#[test]
fn a_green_too_short_to_walk_across_is_refused() {
    let (district, _) = kolde();
    let (junction, old) = greenwave_sim::engineer::signals(&district, &Plan::default())
        .into_iter()
        .max_by_key(|(junction, old)| {
            let least = greenwave_sim::signal::least(&district.network, *junction, &old.greens());
            least.into_iter().max()
        })
        .unwrap();
    let least = greenwave_sim::signal::least(&district.network, junction, &old.greens());
    let longest = (0..least.len()).max_by_key(|phase| least[*phase]).unwrap();
    assert!(least[longest] > 6, "{least:?}");
    let mut short = old.clone();
    short.phases[longest].seconds = least[longest] - 1;
    let control = Some(Control::Signals(short));
    let why = Plan::default().with(&district, &Command::SetControl { junction, control });
    assert!(why.unwrap_err().contains("on foot"));
}

#[test]
fn nobody_waits_for_ever() {
    let (district, demand) = kolde();
    let verdict = greenwave_sim::trial::run(&district, &demand, Plan::default());
    let fared = verdict.report.on_foot;
    assert!(fared.arrived_share() > 0.95, "{fared:?}");
    assert!(fared.lost() > 1.0 && fared.lost() < 240.0, "{fared:?}");
}
