//! What the junctions with signals see in the busiest quarter of an hour, and what the book says they would do
//! without: `loads FIRST LAST THREADS [DISTRICT|FILE.osm…] [--hours morning]`.
//!
//! The larger road goes first then, as when a player switches signals off. Beside the book stands what the game
//! says: what everybody loses if this one signal is off, and if all are, whether the rules let them be or not.
//! Only cars, lorries and buses are counted; by the book, people on foot and bicycles would take a little more.
use std::sync::{Arc, Mutex};

use greenwave_sim::book::{Flows, SATURATION, signed, waits_at_signal};
use greenwave_sim::count::Counts;
use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::engineer::signals;
use greenwave_sim::import;
use greenwave_sim::network::{Control, JunctionId};
use greenwave_sim::plan::{District, Plan, keeps_signals, main_road};
use greenwave_sim::scenario::{Bundled, DISTRICTS};
use greenwave_sim::signal::Programme;
use greenwave_sim::trial::{Verdict, run};

/// The busiest quarter of an hour against the mean of the forty minutes in which people set out: two
/// thirds of them do in the middle half.
const PEAK: f64 = 1.3;

/// Seconds each waits at a signal as it is timed, by the book, and what part of the fullest phase's green is used.
fn lit(
    district: &District,
    junction: JunctionId,
    programme: &Programme,
    counts: &Counts,
) -> [f64; 2] {
    let network = &district.network;
    let phases: Vec<u64> = programme.phases.iter().map(|phase| phase.green).collect();
    let needs = counts.needs(network, junction, &phases);
    let cycle = f64::from(programme.cycle());
    let (mut waited, mut all, mut load) = (0.0, 0.0, 0.0_f64);
    for (index, count) in counts.movements[junction].iter().enumerate() {
        let has = |phase: &usize| phases[*phase] & (1 << index) != 0;
        let green: u32 = (0..phases.len())
            .filter(has)
            .map(|phase| programme.phases[phase].seconds)
            .sum();
        let cars = count.lane;
        if cars <= 0.0 || green == 0 {
            continue;
        }
        // Those who wait for a gap to turn left take longer, and with them the lane.
        let need = (0..phases.len())
            .filter(has)
            .map(|phase| needs[phase])
            .sum::<f64>();
        let own = if needs.len() > 1 {
            need.min(cars * 4.0).max(cars)
        } else {
            cars
        };
        let alone = if count.left > 0.0 { own } else { cars };
        let saturation = SATURATION * cars / alone;
        let green = f64::from(green);
        load = load.max(cars / (saturation * green / cycle));
        waited += cars * waits_at_signal(cars, saturation, green, cycle);
        all += cars;
    }
    [waited / all.max(1.0), load]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |index: usize| args[index].parse::<u64>().expect("a number");
    let (first, last, threads) = (number(0), number(1), number(2));
    let mut hours = Hour::ALL.to_vec();
    let mut places = Vec::new();
    let mut rest = args[3..].iter();
    while let Some(word) = rest.next() {
        if word == "--hours" {
            let wanted = rest.next().expect("hours").to_lowercase();
            hours.retain(|hour| wanted.contains(&hour.name().to_lowercase()));
        } else {
            places.push(word.clone());
        }
    }
    if places.is_empty() {
        places = DISTRICTS.iter().map(|one| one.id.to_owned()).collect();
    }
    let days = (last - first + 1) as f64;
    for place in places {
        let district = match Bundled::find(&place) {
            Some(bundled) => bundled.open(),
            None => {
                let bytes = std::fs::read(&place).expect("a district or a file");
                Arc::new(District::new(
                    import::read(&place, &bytes).expect("a district"),
                ))
            }
        };
        let network = &district.network;
        let all = signals(&district, &Plan::default());
        let off = |junctions: &[JunctionId]| {
            let mut plan = Plan::default();
            for junction in junctions {
                let major = main_road(network, *junction);
                let control = Control::Priority { major, halt: false };
                plan.controls.insert(*junction, control);
            }
            plan
        };
        let mut plans = vec![Plan::default()];
        plans.extend(all.iter().map(|(junction, _)| off(&[*junction])));
        plans.push(off(&all.iter().map(|one| one.0).collect::<Vec<_>>()));
        for hour in &hours {
            let work: Vec<(usize, u64)> = (0..plans.len())
                .flat_map(|plan| (first..=last).map(move |seed| (plan, seed)))
                .collect();
            let (work, done) = (Mutex::new(work), Mutex::new(Vec::<(usize, Verdict)>::new()));
            std::thread::scope(|scope| {
                for _ in 0..threads {
                    scope.spawn(|| {
                        loop {
                            let Some((plan, seed)) = work.lock().unwrap().pop() else {
                                return;
                            };
                            let demand = Arc::new(Demand::new(&district, *hour, seed, 1.0));
                            let verdict = run(&district, &demand, plans[plan].clone());
                            done.lock().unwrap().push((plan, verdict));
                        }
                    });
                }
            });
            let done = done.into_inner().unwrap();
            let lost = |plan: usize| {
                let of = done.iter().filter(|one| one.0 == plan);
                of.map(|one| one.1.report.all().lost()).sum::<f64>() / days
            };
            let mut came = vec![0_u32; network.turns.len()];
            for (_, verdict) in done.iter().filter(|one| one.0 == 0) {
                for (sum, came) in came.iter_mut().zip(&verdict.strain.came) {
                    *sum += came;
                }
            }
            let mut flows = Flows::new();
            for (turn, came) in network.turns.iter().zip(&came) {
                let hourly = f64::from(*came) / days / 2_400.0 * 3_600.0 * PEAK;
                *flows.entry((turn.from, turn.to)).or_default() += hourly;
            }
            // The same peak, for the signals: `seen` adds one of its own.
            let scaled: Vec<u32> = came
                .iter()
                .map(|came| (f64::from(*came) / days * PEAK / 1.2).round() as u32)
                .collect();
            let counts = Counts::seen(network, &scaled, 2_400);
            println!(
                "\n## {place}, {}, days {first} to {last}\n\nEverybody loses {:.1} s as found, {:.1} s with all signals off.\n",
                hour.name(),
                lost(0),
                lost(plans.len() - 1)
            );
            println!(
                "| Junction | cars an hour at the peak | off by the book: fullest lane | waits, s | on by the book: fullest lane | waits, s | the book prefers | the game, off alone: everybody loses more, s | may be off |"
            );
            println!("| {} |", ["---"; 9].join(" | "));
            let mut agree = [[0; 2]; 2];
            for (index, (junction, programme)) in all.iter().enumerate() {
                let major = main_road(network, *junction);
                let without = signed(network, *junction, &major, &flows);
                let [waits, load] = lit(&district, *junction, programme, &counts);
                let prefers_off = without.waits < waits;
                let more = lost(index + 1) - lost(0);
                agree[usize::from(prefers_off)][usize::from(more < 0.0)] += 1;
                println!(
                    "| {} ({junction}) | {:.0} | {:.2} | {:.0} | {load:.2} | {waits:.0} | {} | {more:+.1} | {} |",
                    network.name(*junction),
                    without.cars,
                    without.load,
                    without.waits,
                    if prefers_off { "off" } else { "signals" },
                    if keeps_signals(network, *junction).is_none() {
                        "yes"
                    } else {
                        "no"
                    },
                );
            }
            println!(
                "\nBook off, game off: {}; book off, game signals: {}; book signals, game off: {}; both signals: {}.",
                agree[1][1], agree[1][0], agree[0][1], agree[0][0]
            );
        }
    }
}
