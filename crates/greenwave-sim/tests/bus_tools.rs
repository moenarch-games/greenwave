//! What serves a bus: a lane of its own, and signals that know it is coming.
use std::sync::Arc;

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::lesson::{Step, plan as does};
use greenwave_sim::measure::Report;
use greenwave_sim::network::Use;
use greenwave_sim::plan::{BUSES_FIRST, District, Plan};
use greenwave_sim::section::Tool;
use greenwave_sim::signal::Runs;
use greenwave_sim::sketch::Sketch;
use greenwave_sim::trial::run;
use greenwave_sim::vehicle::Kind;

/// A road from the west with two lanes that a crossing with a signal holds up, and a bus on it every
/// three minutes. For the last metres before the signal it has `lanes`.
fn place(lanes: u32, east: u32, across: u32, greens: [u32; 2]) -> (Arc<District>, Arc<Demand>) {
    let [along, other] = greens;
    let text = format!(
        r#"{{"name": "A crossing", "junctions": [[-900, 0], [-80, 0], [0, 0], [600, 0], [0, 400], [0, -400], [-80, 300]],
        "roads": [
          {{"name": "Main", "class": "Primary", "limit": 50, "lanes": [2, 1], "wide": 9.75, "along": [0, 1]}},
          {{"name": "Main", "class": "Primary", "limit": 50, "lanes": [{lanes}, 1], "wide": 9.75, "along": [1, 2, 3]}},
          {{"name": "Cross", "class": "Secondary", "limit": 50, "lanes": [1, 1], "wide": 6.6, "along": [4, 2, 5]}},
          {{"name": "Lane", "class": "Street", "limit": 30, "lanes": [1, 1], "wide": 6, "along": [1, 6]}}
        ],
        "signals": [{{"at": 2, "layout": "Facing", "greens": [{along}, {other}]}}],
        "signs": [{{"at": 1, "first": ["Main"]}}],
        "streams": [
          {{"from": 0, "to": 3, "cars": {east}}},
          {{"from": 4, "to": 5, "cars": {across}}},
          {{"from": 5, "to": 4, "cars": {across}}}
        ],
        "buses": [{{"line": "7", "along": [0, 1, 2, 3], "every": 3, "riders": [35, 5],
          "stops": [{{"name": "Church", "to": 3, "before": 300}}]}}]}}"#
    );
    let sketch: Sketch = serde_json::from_str(&text).unwrap();
    let district = Arc::new(sketch.open().unwrap());
    let demand = Demand::streams(&district, &sketch, Hour::Midday, [1_200, 1_800], 4);
    (district, Arc::new(demand))
}

/// Seconds lost by each who drives and by each who rides.
fn lost(report: &Report) -> [f64; 2] {
    [report.motors().lost(), report.of(Kind::Bus).lost()]
}

#[test]
fn signals_that_know_of_buses_serve_riders_and_the_cross_street_pays_little() {
    for runs in Runs::ALL {
        let (district, demand) = place(2, 300, 350, [14, 40]);
        let before = Step::Runs(2, runs, false);
        let after = Step::Runs(2, runs, true);
        let [before, after] = [before, after].map(|step| {
            let plan = does(&district, &[step]).unwrap();
            (plan.cost(&district), run(&district, &demand, plan).report)
        });
        assert_eq!(after.0, before.0 + BUSES_FIRST);
        let ([cars, riders], [then_cars, then_riders]) = (lost(&before.1), lost(&after.1));
        println!(
            "{runs:?}: cars {cars:.1} to {then_cars:.1} s, riders {riders:.1} to {then_riders:.1} s"
        );
        assert!(
            then_riders < riders,
            "{runs:?}: {then_riders} s, not {riders}"
        );
        assert!(
            then_cars < cars + 6.0,
            "{runs:?}: {then_cars} s, not {cars}"
        );
        if runs == Runs::Fixed {
            assert!(then_riders < 0.6 * riders, "{then_riders} s, not {riders}");
        }
    }
}

#[test]
fn signals_that_know_of_buses_do_as_before_where_none_comes() {
    let (district, demand) = place(2, 300, 350, [14, 40]);
    let demand = Arc::new((*demand).clone().without_buses());
    let plan = does(&district, &[Step::Runs(2, Runs::Fixed, true)]).unwrap();
    let after = run(&district, &demand, plan).report;
    let before = run(&district, &demand, Plan::default()).report;
    assert_eq!(lost(&before), lost(&after));
}

#[test]
fn a_bus_lane_brings_buses_past_a_queue_and_cars_stay_out_of_it() {
    // One lane at the signal: the queue before that stands on two, and nobody needs the second.
    let (district, demand) = place(1, 960, 700, [26, 26]);
    let plan = does(&district, &[Step::Mark(Tool::BusForCars, [0, 1])]).unwrap();
    let there = district.marked(&plan.lanes);
    let mut links = there.network.links().iter();
    let link = links.find(|link| (link.from, link.to) == (0, 1));
    let uses: Vec<Use> = link.unwrap().lanes.iter().map(|lane| lane.of).collect();
    assert_eq!(uses, [Use::Buses, Use::Traffic]);
    let before = lost(&run(&district, &demand, Plan::default()).report);
    let after = lost(&run(&district, &demand, plan).report);
    println!("cars and riders {before:.1?} s, then {after:.1?} s");
    assert!(after[1] < 0.6 * before[1]);
    assert!(after[0] < 1.15 * before[0]);
}

#[test]
fn a_bus_lane_where_the_signal_needs_every_lane_costs_everybody() {
    let (district, demand) = place(2, 1_500, 500, [24, 28]);
    let plan = does(&district, &[Step::Mark(Tool::BusForCars, [1, 2])]).unwrap();
    let before = lost(&run(&district, &demand, Plan::default()).report);
    let after = lost(&run(&district, &demand, plan).report);
    println!("cars and riders {before:.1?} s, then {after:.1?} s");
    assert!(after[0] > 1.5 * before[0]);
}

#[test]
fn a_bus_lane_is_only_for_roads_with_a_line() {
    let (district, _) = place(2, 300, 350, [14, 40]);
    let network = &district.network;
    for (id, link) in network.links().iter().enumerate() {
        let has_line = !network.lines_on(id).is_empty();
        assert_eq!(
            Tool::BusLane.marks(network, id).is_some(),
            has_line,
            "{}",
            link.name
        );
    }
}
