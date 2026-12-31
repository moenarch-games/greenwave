//! Prints hashes that a native and a `wasm32` build must agree on
//! (`scripts/cross-build-hashes.sh`): the import of every bundled district and an hour in two of
//! them, with changes on the way.
use std::sync::Arc;

use greenwave_sim::demand::Hour;
use greenwave_sim::engineer::signals;
use greenwave_sim::network::Control;
use greenwave_sim::plan::{Command, Plan, Shut};
use greenwave_sim::scenario::DISTRICTS;
use greenwave_sim::section::Tool;
use greenwave_sim::signal::{Programme, Runs};
use greenwave_sim::world::World;

fn main() {
    let ticks = std::env::args()
        .nth(1)
        .map_or(3_000, |ticks| ticks.parse().expect("ticks"));
    for (index, bundled) in DISTRICTS.iter().enumerate() {
        let district = bundled.open();
        println!("{}: {:016x}", bundled.id, district.hash);
        if index == 1 {
            continue;
        }
        let demand = bundled.demand(&district, Hour::Evening, 5);
        let mut world = World::new(Arc::clone(&district), demand, Plan::default());
        for tick in 0..ticks {
            if tick == ticks / 4 {
                // Lanes marked anew wherever they fit; the hour begins again.
                for tool in Tool::all() {
                    for link in (0..district.network.links().len()).step_by(5) {
                        let offer = world.plan.offer(&world.district, tool, link, false);
                        if let Ok(offer) = offer {
                            let lanes = offer.lanes;
                            // Some would leave a crossing with too many lanes or too few.
                            let _ = world.apply(&Command::SetLanes { lanes });
                        }
                    }
                }
            }
            if tick == ticks / 3 {
                for (shut, first) in Shut::ALL.into_iter().zip(0..) {
                    let links = (first..district.network.links().len()).step_by(9).collect();
                    let shut = Some(shut);
                    world
                        .apply(&Command::SetShut { links, shut })
                        .expect("some road that can be closed");
                }
            }
            if tick == ticks / 2 {
                // Every way of running signals beside the others, half of them with buses first.
                let ways = Runs::ALL.into_iter().cycle();
                for ((junction, programme), runs) in
                    signals(&world.district, &world.plan).into_iter().zip(ways)
                {
                    let programme = Programme {
                        runs,
                        buses: junction % 2 == 0,
                        ..programme.stretched(&world.district.network, junction, 100)
                    };
                    let control = Some(Control::Signals(programme));
                    world
                        .apply(&Command::SetControl { junction, control })
                        .expect("a longer cycle");
                }
                let links = (0..district.network.links().len()).collect();
                world
                    .apply(&Command::SetLimit { links, limit: 40 })
                    .expect("a lower limit");
            }
            if tick % 100 == 0 {
                println!("{} tick {tick}: {:016x}", bundled.id, world.hash());
            }
            world.tick();
        }
    }
}
