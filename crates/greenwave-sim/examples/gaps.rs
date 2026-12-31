//! How well a junction without signals does against the books: how many get out of a side road
//! across a main road that so many drive on, and how long somebody on foot waits to cross that
//! road: `gaps`. The books are the Highway Capacity Manual's rules for two-way stops and for
//! people who cross where nobody has to let them go.
use std::sync::Arc;

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::foot::Stroll;
use greenwave_sim::plan::{District, Plan};
use greenwave_sim::sketch::Sketch;
use greenwave_sim::trial::run;
use greenwave_sim::world::World;

fn sketch(lanes: usize, main: f64, side: f64) -> Sketch {
    let text = format!(
        r#"{{"name":"gaps","junctions":[[0,0],[-700,0],[700,0],[0,-500],[0,500]],
        "roads":[
        {{"name":"Main","class":"Primary","limit":50,"lanes":[{lanes},{lanes}],"cycling":false,"walking":true,"along":[1,0,2]}},
        {{"name":"Side","class":"Tertiary","limit":50,"lanes":[1,1],"cycling":false,"walking":true,"along":[3,0,4]}}],
        "signs":[{{"at":0,"first":["Main"]}}],
        "streams":[{{"from":1,"to":2,"cars":{0}}},{{"from":2,"to":1,"cars":{0}}},{{"from":3,"to":4,"cars":{side}}}]}}"#,
        main / 2.0
    );
    serde_json::from_str(&text).expect("a sketch")
}

fn main() {
    const SPAN: u64 = 2_400;
    println!(
        "| Lanes | cars an hour on the main road | get out of the side road | by the book | somebody on foot waits | by the book |"
    );
    println!("| --- | --- | --- | --- | --- | --- |");
    for lanes in [1_usize, 2] {
        for main in [200.0, 400.0, 600.0, 800.0, 1_000.0, 1_400.0, 1_800.0] {
            let (mut out, mut waits) = (0.0, 0.0);
            for seed in 1..=3 {
                let place = sketch(lanes, main, 900.0);
                let district = Arc::new(place.open().expect("a place"));
                let demand = Demand::streams(&district, &place, Hour::Midday, [SPAN, SPAN], seed);
                out += crossed(&district, demand) / 3.0;

                let place = sketch(lanes, main, 1.0);
                let district = Arc::new(place.open().expect("a place"));
                let mut demand =
                    Demand::streams(&district, &place, Hour::Midday, [SPAN, SPAN + 600], seed);
                let paths = &district.network.paths;
                // Over the main road, right beside the junction.
                let crossing = paths.at[0]
                    .iter()
                    .map(|id| &paths.crossings[*id])
                    .find(|one| district.network.link(one.halves[0].link).name == "Main")
                    .expect("a crossing");
                let [from, to] = crossing.ends;
                demand.strolls = (0..SPAN / 8)
                    .map(|index| Stroll {
                        due: 16 * index,
                        from,
                        to,
                        pace: 1.0 + 0.6 * (index % 7) as f64 / 6.0,
                        empty: crossing.wide() / (1.0 + 0.6 * (index % 7) as f64 / 6.0),
                    })
                    .collect();
                let verdict = run(&district, &Arc::new(demand), Plan::default());
                waits += verdict.report.on_foot.lost() / 3.0;
            }
            let v = main / 3600.0;
            let capacity = main * libm::exp(-v * 6.5) / (1.0 - libm::exp(-v * 4.0));
            let gap = 6.5 * lanes as f64 / 1.07 + 3.0;
            let delay = (libm::exp(v * gap) - v * gap - 1.0) / v;
            println!(
                "| {lanes} | {main:.0} | {out:.0} | {capacity:.0} | {waits:.0} s | {delay:.0} s |"
            );
        }
    }
}

/// Cars an hour that got from the side road over the main one.
fn crossed(district: &Arc<District>, demand: Demand) -> f64 {
    let hours = demand.end as f64 / 3600.0;
    let mut world = World::new(Arc::clone(district), Arc::new(demand), Plan::default());
    while !world.is_over() {
        world.tick();
    }
    let trips = world.demand.trips.iter().zip(&world.courses);
    let out = trips.filter(|(trip, course)| {
        district.network.link(trip.from).name == "Side" && course.ended.is_some()
    });
    out.count() as f64 / hours
}
