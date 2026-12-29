//! Whether letting vehicles in one by one can help where a slip road joins a motorway: how many
//! an hour get past the join, the more want to. Only if fewer do once it has jammed is there
//! anything to gain by holding some back.
use std::sync::Arc;

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::plan::Plan;
use greenwave_sim::sketch::Sketch;
use greenwave_sim::vehicle::TICKS_PER_SECOND;
use greenwave_sim::world::World;

fn place(limit: u32, along: f64, joining: f64) -> Sketch {
    let text = format!(
        r#"{{"name": "A join",
        "junctions": [[-2500, 0], [0, 0], [250, 0], [1500, 0], [-600, -250]],
        "roads": [
          {{"name": "Motorway", "class": "Motorway", "limit": {limit}, "lanes": [2, 0], "cycling": false, "along": [0, 1]}},
          {{"name": "Motorway", "class": "Motorway", "limit": {limit}, "lanes": [3, 0], "cycling": false, "along": [1, 2]}},
          {{"name": "Motorway", "class": "Motorway", "limit": {limit}, "lanes": [2, 0], "cycling": false, "along": [2, 3]}},
          {{"name": "Slip road", "class": "Motorway", "limit": 80, "lanes": [1, 0], "cycling": false, "along": [4, [-150, -40], 1]}}
        ],
        "streams": [
          {{"from": 0, "to": 3, "cars": {along}, "lorries": {}}},
          {{"from": 4, "to": 3, "cars": {joining}, "lorries": 20}}
        ]}}"#,
        along * 0.1
    );
    serde_json::from_str(&text).expect("a sketch")
}

fn main() {
    println!(
        "| limit | want in an hour, along + joining | got past | driven at | lost along, joining |"
    );
    println!("| --- | --- | --- | --- | --- |");
    for limit in [120, 80, 60] {
        for (along, joining) in [
            (1_600.0, 400.0),
            (2_000.0, 600.0),
            (2_400.0, 600.0),
            (2_400.0, 900.0),
            (2_800.0, 600.0),
            (2_800.0, 1_000.0),
            (3_400.0, 0.0),
            (4_200.0, 0.0),
        ] {
            let sketch = place(limit, along, joining);
            let district = Arc::new(sketch.open().expect("a place"));
            let spans = [30 * 60, 31 * 60];
            let demand = Demand::streams(&district, &sketch, Hour::Morning, spans, 3);
            let mut world = World::new(Arc::clone(&district), Arc::new(demand), Plan::default());
            let mut past = [0; 2];
            for minute in 0..30 {
                if minute == 10 {
                    past[0] = world.report().all().arrived;
                }
                for _ in 0..60 * TICKS_PER_SECOND {
                    world.tick();
                }
            }
            past[1] = world.report().all().arrived;
            let speeds: Vec<f64> = world
                .vehicles
                .iter()
                .flatten()
                .map(|one| one.speed)
                .collect();
            println!(
                "| {limit} | {:.0} + {joining:.0} | {} | {:.0} km/h | {:.0} s |",
                along * 1.1,
                (past[1] - past[0]) * 3,
                speeds.iter().sum::<f64>() / speeds.len().max(1) as f64 * 3.6,
                world.report().all().lost(),
            );
        }
    }
}
