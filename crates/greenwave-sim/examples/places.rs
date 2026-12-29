//! Where in a district each lesson is found again: `places SEED [DISTRICT…]`. The roads where a
//! bend, a turn or looking who goes first costs most, and what a priority road is worth there;
//! the signals that gain most by times worked out, by answering and by pressure, each alone.
use std::collections::BTreeSet;
use std::sync::Arc;

use greenwave_sim::demand::Hour;
use greenwave_sim::engineer::signals;
use greenwave_sim::network::Control;
use greenwave_sim::plan::{Command, Plan, main_road};
use greenwave_sim::scenario::DISTRICTS;
use greenwave_sim::signal::{Programme, Runs};
use greenwave_sim::trial::run;
use greenwave_sim::vehicle::Bound;

fn main() {
    let mut args = std::env::args().skip(1);
    let seed = args
        .next()
        .and_then(|text| text.parse().ok())
        .expect("SEED");
    let only: Vec<String> = args.collect();
    for bundled in &DISTRICTS {
        if !only.is_empty() && !only.iter().any(|id| id == bundled.id) {
            continue;
        }
        let district = bundled.open();
        let network = &district.network;
        for hour in Hour::ALL {
            let demand = bundled.demand(&district, hour, seed);
            let before = run(&district, &demand, Plan::default());
            let lost = before.report.all().lost();
            println!(
                "\n## {}, {}, {lost:.0} s lost by each\n",
                bundled.id,
                hour.name()
            );
            for cause in [Bound::Bend, Bound::Turn, Bound::Look] {
                let held = |link: &usize| before.strain.held[*link][cause as usize];
                let mut links: Vec<usize> = (0..network.links().len()).collect();
                links.sort_by(|a, b| held(b).total_cmp(&held(a)));
                for link in links.into_iter().take(3) {
                    let to = network.link(link).to;
                    println!(
                        "- {}: {} to {}: {:.0} min in the hour, {:.0} s lost there in all",
                        cause.name(),
                        network.link(link).name,
                        network.name(to),
                        held(&link) / 60.0,
                        before.strain.held[link].iter().sum::<f64>(),
                    );
                }
            }
            let mut tried: Vec<(f64, String)> = Vec::new();
            let mut attempt = |what: &str, junction: usize, control: Control| {
                let control = Some(control);
                let command = Command::SetControl { junction, control };
                if let Ok(plan) = Plan::default().with(&district, &command) {
                    let after = run(&Arc::clone(&district), &demand, plan).report;
                    let saved = 1.0 - after.all().lost() / lost;
                    tried.push((saved, format!("{what} at {}", network.name(junction))));
                }
            };
            for (junction, old) in signals(&district, &Plan::default()) {
                let came = &before.strain.came;
                let new = district.worked_out(junction, &old, came, demand.span);
                attempt("times worked out", junction, Control::Signals(new));
                for runs in [Runs::Answers, Runs::Pressure] {
                    let new = Programme {
                        runs,
                        ..old.clone()
                    };
                    attempt(&format!("{runs:?}"), junction, Control::Signals(new));
                }
            }
            let mut open: Vec<usize> = (0..network.junctions.len())
                .filter(|one| district.controls[*one] == Control::RightFirst)
                .collect();
            let looked = |junction: &usize| -> f64 {
                let arriving = &network.junctions[*junction].arriving;
                arriving
                    .iter()
                    .map(|link| before.strain.held[*link][Bound::Look as usize])
                    .sum()
            };
            open.sort_by(|a, b| looked(b).total_cmp(&looked(a)));
            for junction in open.into_iter().take(6) {
                let major: BTreeSet<usize> = main_road(network, junction);
                let control = Control::Priority { major, halt: false };
                attempt("a priority road", junction, control);
            }
            tried.sort_by(|a, b| b.0.total_cmp(&a.0));
            for what in ["times", "Answers", "Pressure", "a priority"] {
                for (saved, text) in tried.iter().filter(|one| one.1.starts_with(what)).take(3) {
                    println!("- {text}: {:+.1} %", saved * 100.0);
                }
            }
        }
    }
}
