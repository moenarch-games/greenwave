//! How long somebody on foot waits to cross a road that so many drive on, where nobody has to let him go, beside
//! the figure of the Highway Capacity Manual: `gaps`. What drivers make of such a road is in `carries`.
use std::sync::Arc;

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::foot::Stroll;
use greenwave_sim::plan::{District, Plan};
use greenwave_sim::sketch::Sketch;
use greenwave_sim::trial::run;

fn sketch(lanes: usize, main: f64) -> Sketch {
    let text = format!(
        r#"{{"name":"gaps","junctions":[[0,0],[-700,0],[700,0],[0,-500],[0,500]],
        "roads":[
        {{"name":"Main","class":"Primary","limit":50,"lanes":[{lanes},{lanes}],"cycling":false,"walking":true,"along":[1,0,2]}},
        {{"name":"Side","class":"Tertiary","limit":50,"lanes":[1,1],"cycling":false,"walking":true,"along":[3,0,4]}}],
        "signs":[{{"at":0,"first":["Main"]}}],
        "streams":[{{"from":1,"to":2,"cars":{0}}},{{"from":2,"to":1,"cars":{0}}},{{"from":3,"to":4,"cars":1}}]}}"#,
        main / 2.0
    );
    serde_json::from_str(&text).expect("a sketch")
}

fn main() {
    const SPAN: u64 = 2_400;
    println!("| Lanes | cars an hour on the road | somebody on foot waits | by the book |");
    println!("| --- | --- | --- | --- |");
    for lanes in [1_usize, 2] {
        for main in [200.0, 400.0, 600.0, 800.0, 1_000.0, 1_400.0, 1_800.0] {
            let mut waits = 0.0;
            for seed in 1..=3 {
                let place = sketch(lanes, main);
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
            let gap = 6.5 * lanes as f64 / 1.07 + 3.0;
            let delay = (libm::exp(v * gap) - v * gap - 1.0) / v;
            println!("| {lanes} | {main:.0} | {waits:.0} s | {delay:.0} s |");
        }
    }
}
