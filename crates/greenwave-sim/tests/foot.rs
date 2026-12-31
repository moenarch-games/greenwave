//! People on foot: where they walk, when they cross, and who waits for whom.

use std::sync::Arc;

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::foot::{Guard, Help, Paths, Step};
use greenwave_sim::network::Control;
use greenwave_sim::plan::{BUTTON, Command, District, ISLAND, Plan, ZEBRA};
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
        let marked = district.marked(&plan);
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

/// The plan with help at the first crossing that takes it, and that crossing.
fn helped(district: &Arc<District>, help: Help) -> (usize, Plan) {
    let crossings = 0..district.network.paths.crossings.len();
    let give = |crossing: usize| {
        let as_found = &district.network.paths.crossings[crossing];
        let command = Command::SetHelp {
            crossing,
            help: Some(help),
        };
        let is_new = as_found.guard == Guard::Gap && !as_found.island;
        let plan = is_new.then(|| Plan::default().with(district, &command).ok());
        plan.flatten().map(|plan| (crossing, plan))
    };
    crossings.into_iter().find_map(give).expect("a crossing")
}

#[test]
fn help_costs_what_it_says_and_nothing_once_it_is_taken_back() {
    let (district, demand) = kolde();
    for (guard, island, cost) in [
        (Guard::Zebra, false, ZEBRA),
        (Guard::Gap, true, ISLAND),
        (Guard::Zebra, true, ZEBRA + ISLAND),
        (Guard::Button, false, BUTTON),
    ] {
        let (crossing, plan) = helped(&district, Help { guard, island });
        assert_eq!(plan.cost(&district), cost);
        let world = World::new(Arc::clone(&district), Arc::clone(&demand), plan.clone());
        let there = &world.district.network.paths.crossings[crossing];
        assert_eq!((there.guard, there.island), (guard, island));
        assert!(there.is_open);
        let command = Command::SetHelp {
            crossing,
            help: None,
        };
        let back = plan.with(&district, &command).unwrap();
        assert_eq!(back, Plan::default());
    }
}

#[test]
fn a_zebra_crossing_is_for_narrow_and_slow_roads_without_signals() {
    let (district, _) = kolde();
    let network = &district.network;
    let give = |crossing: usize| {
        let help = Some(Help {
            guard: Guard::Zebra,
            island: false,
        });
        Plan::default().with(&district, &Command::SetHelp { crossing, help })
    };
    let mut refused = 0;
    for (id, crossing) in network.paths.crossings.iter().enumerate() {
        let is_wide = crossing.halves.iter().any(|half| {
            let link = network.link(half.link);
            link.car_lanes().count() > 1
        });
        let has_signals = crossing
            .junction
            .is_some_and(|at| matches!(district.controls[at], Control::Signals(_)));
        if is_wide || has_signals {
            refused += 1;
            assert!(give(id).is_err() || crossing.guard == Guard::Zebra);
        }
    }
    assert!(refused > 0);
}

#[test]
fn green_for_all_on_foot_is_red_for_all_who_drive() {
    let (district, demand) = kolde();
    let mut plan = Plan::default();
    let signals = greenwave_sim::engineer::signals(&district, &plan);
    for (index, (junction, old)) in signals.iter().enumerate() {
        let mut new = old.with_walk(&district.network, *junction, true);
        assert!(new.walks_apart());
        assert_eq!(
            new.with_walk(&district.network, *junction, false)
                .phases
                .len(),
            old.phases.len()
        );
        new.runs = Runs::ALL[index % 3];
        let control = Some(Control::Signals(new));
        let junction = *junction;
        plan = plan
            .with(&district, &Command::SetControl { junction, control })
            .unwrap();
    }
    let mut world = World::new(Arc::clone(&district), demand, plan);
    let mut walked = 0;
    for _ in 0..3_600 {
        world.tick();
        for (junction, _) in &signals {
            let place = &world.district.network.junctions[*junction];
            let crossings = &world.district.network.paths.at[*junction];
            if crossings.iter().any(|id| world.walk(*id) == Some(true)) {
                walked += 1;
                let goes =
                    |turn: &usize| world.light(*turn) == Some(greenwave_sim::signal::Light::Green);
                assert!(!place.turns.iter().any(goes));
            }
        }
    }
    assert!(walked > 1_000, "{walked}");
}
