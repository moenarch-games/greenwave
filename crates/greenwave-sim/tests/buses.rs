//! Buses: lines from the map, buses that stop in the road, and people who wait for them and ride.
use std::sync::Arc;

use greenwave_sim::count::Counts;
use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::network::{LinkId, Network};
use greenwave_sim::plan::{Command, District, Plan, Shut};
use greenwave_sim::scenario::DISTRICTS;
use greenwave_sim::sketch::Sketch;
use greenwave_sim::trial::run;
use greenwave_sim::vehicle::{Cause, Kind, TICKS_PER_SECOND};
use greenwave_sim::world::World;

/// A road from west to east with a stop on it, and a bus every five minutes.
fn road(cars: u32, buses: bool) -> (Arc<District>, Arc<Demand>) {
    let line = r#"{"line": "7", "along": [0, 1, 2], "every": 5, "riders": [30, 6],
        "stops": [{"name": "Mill", "to": 1, "before": 250}, {"name": "Church", "to": 2, "before": 300}]}"#;
    let text = format!(
        r#"{{"name": "A road", "junctions": [[-900, 0], [0, 0], [900, 0], [0, 500]],
        "roads": [
          {{"name": "Main", "class": "Primary", "limit": 50, "lanes": [1, 1], "along": [0, 1, 2]}},
          {{"name": "Side", "class": "Tertiary", "limit": 50, "lanes": [1, 1], "along": [1, 3]}}
        ],
        "signs": [{{"at": 1, "first": ["Main"]}}],
        "streams": [{{"from": 0, "to": 2, "cars": {cars}}}],
        "buses": [{}]}}"#,
        if buses { line } else { "" }
    );
    let sketch: Sketch = serde_json::from_str(&text).unwrap();
    let district = Arc::new(sketch.open().unwrap());
    let demand = Demand::streams(&district, &sketch, Hour::Midday, [1_200, 1_800], 4);
    (district, Arc::new(demand))
}

fn link(district: &District, from: usize, to: usize) -> LinkId {
    let links = district.network.links();
    links
        .iter()
        .position(|link| (link.from, link.to) == (from, to))
        .unwrap()
}

#[test]
fn a_bus_that_has_the_road_for_itself_loses_nobody_any_time() {
    let (district, demand) = road(0, true);
    assert_eq!(demand.runs.len(), 4);
    assert!(demand.riders.len() > 100, "{}", demand.riders.len());
    let report = run(&district, &demand, Plan::default()).report;
    let riders = report.of(Kind::Bus);
    assert_eq!(riders.due as usize, demand.riders.len());
    assert_eq!(riders.arrived, riders.due);
    assert!(riders.lost().abs() < 6.0, "{} s each", riders.lost());
    assert_eq!(report.all().due, riders.due, "the bus itself is nobody");
}

#[test]
fn it_stands_at_every_stop_for_as_long_as_its_doors_take() {
    let (district, demand) = road(0, true);
    let mut world = World::new(Arc::clone(&district), Arc::clone(&demand), Plan::default());
    let mut stood = vec![vec![0_u64; 2]; demand.runs.len()];
    while !world.is_over() {
        world.tick();
        for me in world.vehicles.iter().flatten() {
            let run = demand.trips[me.trip].run.unwrap();
            if world.calls_here(me) {
                let next = world.errands[run].next;
                stood[run][next] += 1;
                let line = &district.network.plain.lines[0];
                let stop = &line.stops[next];
                assert_eq!(me.leg, stop.leg);
                assert!((me.at - stop.at).abs() < 1.5, "{} of {}", me.at, stop.at);
            }
        }
    }
    for (run, stood) in stood.iter().enumerate() {
        for (stop, ticks) in stood.iter().enumerate() {
            let seconds = *ticks as f64 / TICKS_PER_SECOND as f64;
            let [_, meant] = demand.runs[run].calls[stop];
            assert!(seconds >= 6.0, "bus {run} stood {seconds} s at {stop}");
            assert!((seconds - meant).abs() < 12.0, "{seconds} s, not {meant}");
        }
    }
}

#[test]
fn who_drives_waits_behind_a_bus_at_its_stop() {
    let lost = |buses: bool| {
        let (district, demand) = road(500, buses);
        let verdict = run(&district, &demand, Plan::default());
        let west = link(&district, 0, 1);
        let behind = verdict.strain.behind[west][Cause::Bus as usize];
        (verdict.report.motors().lost(), behind)
    };
    let (free, none) = lost(false);
    let (held, behind) = lost(true);
    assert_eq!(none, 0.0);
    assert!(behind > 60.0, "{behind}");
    assert!(held > free + 1.0, "{held:.1} s against {free:.1} s");
}

#[test]
fn a_bus_goes_where_cars_may_not_and_nobody_can_take_its_way() {
    let (district, demand) = road(0, true);
    let west = link(&district, 0, 1);
    let shut = |shut| {
        let links = vec![west];
        let shut = Some(shut);
        Plan::default().with(&district, &Command::SetShut { links, shut })
    };
    // Whoever comes from outside has no other way, so closing a road where it leads in is refused
    // for the cars' sake or done; the bus goes on in any case.
    if let Ok(plan) = shut(Shut::Motors) {
        let riders = *run(&district, &demand, plan).report.of(Kind::Bus);
        assert_eq!(riders.arrived, riders.due);
    }
    let none = vec![(west, Some(Vec::new()))];
    let lanes = Command::SetLanes { lanes: none };
    assert!(Plan::default().with(&district, &lanes).is_err());
}

#[test]
fn the_bundled_districts_have_lines_that_can_be_driven() {
    for bundled in &DISTRICTS {
        let district = bundled.open();
        let network = &district.network;
        let lines = &network.plain.lines;
        assert!(!lines.is_empty(), "{}", bundled.id);
        for line in lines {
            assert!(line.is_open(network), "{} of {}", line.name, bundled.id);
            let mut last = (0, -1.0);
            for stop in &line.stops {
                assert!((stop.leg, stop.at) > last, "stops in their order");
                last = (stop.leg, stop.at);
                assert!(stop.at <= network.link(line.way[stop.leg]).length);
            }
        }
        // Signals start as they did before there were buses.
        let mut plain = network.plain.clone();
        plain.lines.clear();
        assert_eq!(Network::new(plain).hash(), network.hash());
        let demand = bundled.demand(&district, Hour::Morning, 1);
        let without = (*demand).clone().without_buses();
        assert!(demand.trips.len() > without.trips.len());
        let others = Demand::with_buses(&district, Hour::Morning, 1, 1.0, 0.0);
        assert_eq!(others, without, "the others go as they would without buses");
    }
}

#[test]
fn people_come_by_bus_in_a_district_and_most_arrive() {
    let bundled = &DISTRICTS[1];
    let district = bundled.open();
    let demand = bundled.demand(&district, Hour::Midday, 2);
    let report = run(&district, &demand, Plan::default()).report;
    let riders = report.of(Kind::Bus);
    println!("{riders:?}, {:.1} s each", riders.lost());
    assert!(riders.due > 100);
    assert!(riders.arrived_share() > 0.85, "{}", riders.arrived_share());
}

/// The busiest signals bear so much and no more, the buses among it: where lines run, fewer drive.
#[test]
fn buses_take_their_part_of_what_the_signals_bear() {
    let mut fewer = 0;
    for bundled in &DISTRICTS {
        let with = bundled.open();
        let mut plain = with.network.plain.clone();
        plain.lines.clear();
        let without = District::new(plain);
        println!(
            "{}: {:.3}, {:.3}",
            bundled.id, with.traffic, without.traffic
        );
        assert!(with.traffic <= without.traffic, "{}", bundled.id);
        fewer += usize::from(with.traffic < without.traffic - 0.001);
        // The buses come by their timetable, however many drive.
        let network = &with.network;
        let nobody = with.counts.scaled(network, 0.0);
        let lanes = |counts: &Counts| -> f64 {
            let all = counts.movements.iter().flatten();
            all.map(|count| count.lane).sum()
        };
        assert!(lanes(&nobody) > 0.0);
        assert!(lanes(&nobody) < 0.5 * lanes(&with.counts));
    }
    assert!(fewer > 0);
}
