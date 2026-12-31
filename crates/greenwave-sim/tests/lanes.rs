//! What a lane is for: marking roads anew, on a small place of its own and on the bundled ones.
use std::sync::Arc;

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::network::{Control, Lane, LinkId, Use};
use greenwave_sim::plan::{Command, District, Plan};
use greenwave_sim::replay::{Session, Whereabouts};
use greenwave_sim::scenario::{Bundled, DISTRICTS};
use greenwave_sim::section::{NARROWEST, Tool};
use greenwave_sim::sketch::Sketch;
use greenwave_sim::trial::{Verdict, run};
use greenwave_sim::vehicle::Cause;

/// One long road from west to east, `wide` metres, that a side road leaves to the north. Many come
/// from the west; some of them turn left there, against those who come towards them.
fn place(wide: f64, bicycles: u32, [lefts, towards]: [u32; 2]) -> (Arc<District>, Arc<Demand>) {
    let text = format!(
        r#"{{"name": "A road", "junctions": [[-900, 0], [0, 0], [900, 0], [0, 500]],
        "roads": [
          {{"name": "Main", "class": "Primary", "limit": 50, "lanes": [1, 1], "wide": {wide}, "along": [0, 1, 2]}},
          {{"name": "Side", "class": "Tertiary", "limit": 50, "lanes": [1, 1], "along": [1, 3]}}
        ],
        "signs": [{{"at": 1, "first": ["Main"]}}],
        "streams": [
          {{"from": 0, "to": 2, "cars": 400, "bicycles": {bicycles}}},
          {{"from": 2, "to": 0, "cars": {towards}}},
          {{"from": 0, "to": 3, "cars": {lefts}}}
        ]}}"#
    );
    let sketch: Sketch = serde_json::from_str(&text).unwrap();
    let district = Arc::new(sketch.open().unwrap());
    let demand = Demand::streams(&district, &sketch, Hour::Midday, [1_200, 1_800], 4);
    (district, Arc::new(demand))
}

/// The link by which most come to the crossing.
fn from_the_west(district: &District) -> LinkId {
    let links = district.network.links();
    let is_it = |link: &greenwave_sim::network::Link| (link.from, link.to) == (0, 1);
    links.iter().position(is_it).unwrap()
}

fn marked(district: &Arc<District>, tool: Tool, link: LinkId) -> Result<Plan, String> {
    let plan = Plan::default();
    let offer = plan.offer(district, tool, link, false)?;
    let plan = plan.with(district, &Command::SetLanes { lanes: offer.lanes })?;
    assert_eq!(i64::from(plan.cost(district)), offer.cost);
    Ok(plan)
}

fn cars(verdict: &Verdict) -> f64 {
    verdict.report.motors().lost()
}

#[test]
fn a_short_lane_lets_the_others_past_those_who_turn_left() {
    let (district, demand) = place(10.0, 0, [250, 1_200]);
    let west = from_the_west(&district);
    let before = run(&district, &demand, Plan::default());
    let plan = marked(&district, Tool::ShortLeft, west).unwrap();
    let after = run(&district, &demand, plan);
    let behind = |verdict: &Verdict| verdict.strain.behind[west][Cause::Left as usize];
    println!("{:.1} s, then {:.1} s each", cars(&before), cars(&after));
    assert!(behind(&before) > 300.0, "{}", behind(&before));
    assert!(behind(&after) < 0.2 * behind(&before), "{}", behind(&after));
    assert!(cars(&after) < 0.8 * cars(&before));
    assert_eq!(after.report.all().arrived_share(), 1.0);
}

#[test]
fn a_cycle_lane_frees_the_cars_where_there_is_room_and_slows_them_where_there_is_not() {
    let lost = |wide: f64| {
        let (district, demand) = place(wide, 150, [0, 900]);
        let west = from_the_west(&district);
        let before = run(&district, &demand, Plan::default());
        let plan = marked(&district, Tool::CycleLanes, west).unwrap();
        let there = district.marked(&plan);
        let after = run(&district, &demand, plan);
        let behind = after.strain.behind[west][Cause::Bicycle as usize];
        assert!(before.strain.behind[west][Cause::Bicycle as usize] > 600.0);
        assert!(behind < 60.0, "{behind}");
        (there, before, after)
    };
    let (wide, before, after) = lost(10.0);
    assert!(!wide.network.links().iter().any(|link| link.narrowed));
    assert!(cars(&after) < 0.7 * cars(&before));
    let (narrow, _, slower) = lost(8.5);
    let west = from_the_west(&narrow);
    assert!(narrow.network.link(west).narrowed);
    // The same people on the same errands, but nobody goes faster than 40.
    assert!(cars(&slower) > cars(&after) + 5.0);
    assert!(slower.strain.speed(west).unwrap() < 11.2);
}

#[test]
fn a_road_is_only_so_wide() {
    let (district, _) = place(6.5, 0, [0, 900]);
    let west = from_the_west(&district);
    for tool in [Tool::ShortLeft, Tool::CycleLanes] {
        let why = marked(&district, tool, west).unwrap_err();
        assert!(why.contains("m are missing"), "{why}");
    }
    // Nothing that would leave out who lives there or comes through.
    let give = |lanes: Vec<Lane>| {
        let lanes = vec![(west, Some(lanes))];
        Plan::default().with(&district, &Command::SetLanes { lanes })
    };
    assert!(give(Vec::new()).unwrap_err().contains("leads out"));
    assert!(give(vec![Lane::plain(Use::Traffic); 12]).is_err());
    assert!(give(vec![Lane::plain(Use::Traffic), Lane::plain(Use::Bicycles)]).is_err());
}

#[test]
fn whatever_is_marked_in_a_district_can_be_driven_and_taken_back() {
    let mut marks = 0;
    for bundled in &DISTRICTS {
        let district = bundled.open();
        for link in 0..district.network.links().len() {
            for tool in Tool::all() {
                let Ok(plan) = marked(&district, tool, link) else {
                    continue;
                };
                marks += 1;
                let there = district.marked(&plan);
                assert_eq!(there.hash, district.hash);
                let network = &there.network;
                for (junction, control) in there.controls.iter().enumerate() {
                    if let Control::Signals(programme) = control {
                        programme.check(network, junction).unwrap();
                    }
                }
                for (link, lanes) in &plan.lanes {
                    let mut full = lanes.iter().filter(|lane| lane.of == Use::Traffic);
                    let least = district.network.link(*link).room.wide / 8.0;
                    assert!(full.all(|lane| lane.wide >= NARROWEST.min(least)));
                }
                let back = plan.lanes.keys().map(|link| (*link, None)).collect();
                let back = plan.with(&district, &Command::SetLanes { lanes: back });
                assert_eq!(back.unwrap(), Plan::default());
            }
        }
    }
    println!("{marks} markings");
    assert!(marks > 60);
}

#[test]
fn a_session_with_marked_lanes_can_be_kept() {
    let bundled = Bundled::find("kolde-ring").unwrap();
    let place = Whereabouts::Bundled(bundled.id.into());
    let mut session = Session::new(place, Hour::Morning, 3).unwrap();
    for _ in 0..400 {
        session.world.tick();
    }
    let district = Arc::clone(&session.world.district);
    let offer = (0..district.network.links().len())
        .find_map(|link| {
            let plan = Plan::default();
            plan.offer(&district, Tool::ShortLeft, link, false).ok()
        })
        .unwrap();
    let lanes = offer.lanes;
    session.apply(Command::SetLanes { lanes }).unwrap();
    // Roads are marked at night: the hour begins again.
    assert_eq!(session.world.tick, 0);
    for _ in 0..300 {
        session.world.tick();
    }
    let links = (0..district.network.links().len()).collect();
    session
        .apply(Command::SetLimit { links, limit: 30 })
        .unwrap();
    for _ in 0..300 {
        session.world.tick();
    }
    let text = serde_json::to_string(&session.record()).unwrap();
    let again = Session::resume(serde_json::from_str(&text).unwrap()).unwrap();
    assert_eq!(again.world.hash(), session.world.hash());
    assert_eq!(again.world.plan, session.world.plan);
}
