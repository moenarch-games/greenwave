//! What a junction carries in the game, and what it carries by the book: `carries [DAYS] [saturation|side|left|right|others]…`.
//!
//! An endless queue stands at a test junction, and those who go first come by chance, so many an hour.
//! The book is the Highway Capacity Manual ([`greenwave_sim::book`]).
use greenwave_sim::book::{SATURATION, gap, left_at_green, right_past_walkers};
use greenwave_sim::network::Way;
use greenwave_sim::yard::{Rule, Yard};

const FLOWS: [f64; 7] = [0.0, 200.0, 400.0, 600.0, 800.0, 1_000.0, 1_400.0];

fn head(cells: &[&str]) {
    println!("\n| {} |", cells.join(" | "));
    println!("| {} |", vec!["---"; cells.len()].join(" | "));
}

fn name(way: Way) -> &'static str {
    match way {
        Way::Right => "right",
        Way::Through => "straight on",
        Way::Left | Way::Back => "left",
    }
}

/// Of the queue, of those who go first, and the seconds these lose, on the average of some days.
fn watched(yard: &Yard, days: u64) -> [f64; 3] {
    let mut sum = [0.0; 3];
    for seed in 1..=days {
        let tally = yard.watch(seed);
        for (sum, one) in sum.iter_mut().zip([tally.out, tally.first, tally.lost]) {
            *sum += one / days as f64;
        }
    }
    sum
}

fn saturation(days: u64) {
    println!("\n## At a signal, 40 s of green in 80");
    head(&[
        "The queue goes",
        "lanes",
        "cars an hour of green and lane",
        "by the book",
        "seconds the first four lose",
        "by the book",
    ]);
    for (way, book) in [
        (Way::Through, SATURATION),
        (Way::Right, 0.85 * SATURATION),
        (Way::Left, 0.95 * SATURATION),
    ] {
        let yard = Yard {
            rule: Rule::Green(40, 30),
            is_main: true,
            ..Yard::side(way, 1, 0.0)
        };
        let all: Vec<[f64; 2]> = (1..=days)
            .filter_map(|seed| yard.watch(seed).saturation())
            .collect();
        let mean =
            |index: usize| all.iter().map(|one| one[index]).sum::<f64>() / all.len().max(1) as f64;
        println!(
            "| {} | 1 | {:.0} | {book:.0} | {:.1} | 2.0 |",
            name(way),
            mean(0),
            mean(1)
        );
    }
}

fn side(days: u64) {
    println!("\n## Out of a side road that gives way");
    head(&[
        "Lanes each way",
        "the queue goes",
        "cars an hour on the main road",
        "of them in its way",
        "get out",
        "by the book",
        "times the book",
        "the main road loses, s",
    ]);
    for lanes in [1, 2] {
        for way in [Way::Right, Way::Through, Way::Left] {
            for flow in FLOWS {
                let yard = Yard::side(way, lanes, flow);
                let [out, _, lost] = watched(&yard, days);
                let book = gap(false, way, lanes).carries(yard.against());
                println!(
                    "| {lanes} | {} | {flow:.0} | {:.0} | {out:.0} | {book:.0} | {:.2} | {lost:.1} |",
                    name(way),
                    yard.against(),
                    out / book
                );
            }
        }
    }
}

fn left(days: u64) {
    println!("\n## Left from the main road, without signals");
    head(&[
        "Lanes each way",
        "cars an hour towards it",
        "get over",
        "by the book",
        "times the book",
        "those lose, s",
    ]);
    for lanes in [1, 2] {
        for flow in FLOWS {
            let [out, _, lost] = watched(&Yard::left(lanes, flow), days);
            let book = gap(true, Way::Left, lanes).carries(flow);
            println!(
                "| {lanes} | {flow:.0} | {out:.0} | {book:.0} | {:.2} | {lost:.1} |",
                out / book
            );
        }
    }
    println!("\n## Left at a signal, 40 s of green in 80 for both");
    head(&[
        "Lanes each way",
        "cars an hour towards it",
        "get over",
        "by the book",
        "times the book",
        "of those towards it",
        "those lose, s",
    ]);
    for lanes in [1, 2] {
        for flow in [0.0, 200.0, 400.0, 600.0, 800.0] {
            let yard = Yard {
                rule: Rule::Green(40, 30),
                ..Yard::left(lanes, flow)
            };
            let [out, first, lost] = watched(&yard, days);
            let book = left_at_green(flow, lanes, 40.0, 80.0);
            println!(
                "| {lanes} | {flow:.0} | {out:.0} | {book:.0} | {:.2} | {first:.0} | {lost:.0} |",
                out / book
            );
        }
    }
}

fn right(days: u64) {
    println!("\n## Right before left: a queue straight on, against those who come from its right");
    println!(
        "\nThe book has no figure for this rule; beside it stands what a side road would carry."
    );
    head(&[
        "Cars an hour from the right",
        "from the left as many",
        "get over",
        "out of a side road by the book",
    ]);
    for flow in [0.0, 100.0, 200.0, 300.0, 400.0, 600.0] {
        for left in [0.0, flow] {
            // The queue comes from the south, so whoever comes from the east is on its right.
            let yard = Yard {
                rule: Rule::Right,
                flow: [left, flow],
                ..Yard::side(Way::Through, 1, 0.0)
            };
            let [out, ..] = watched(&yard, days);
            let book = gap(false, Way::Through, 1).carries(flow + left);
            let left = if left > 0.0 { "yes" } else { "no" };
            println!("| {flow:.0} | {left} | {out:.0} | {book:.0} |");
        }
    }
}

fn others(days: u64) {
    println!("\n## With bicycles on the main road, and people on foot over the side road");
    head(&[
        "The queue",
        "cars an hour in its way",
        "bicycles an hour each way",
        "on foot an hour",
        "get over",
        "by the book",
    ]);
    for (name, yard) in [
        ("side road, straight on", Yard::side(Way::Through, 1, 400.0)),
        ("side road, right", Yard::side(Way::Right, 1, 400.0)),
        ("main road, left", Yard::left(1, 400.0)),
    ] {
        for (bicycles, walkers) in [
            (0.0, 0.0),
            (100.0, 0.0),
            (300.0, 0.0),
            (0.0, 200.0),
            (0.0, 600.0),
        ] {
            // Those on foot cross the side road south of the junction, where nobody goes who turns left into it.
            if walkers > 0.0 && yard.is_main {
                continue;
            }
            let yard = Yard {
                bicycles,
                walkers,
                ..yard
            };
            let [out, ..] = watched(&yard, days);
            // Bicycles are vehicles that go first; each on foot keeps the lane for as long as he needs for it.
            let rides = match (yard.is_main, yard.way) {
                (false, Way::Through) => 2.0 * bicycles,
                _ => bicycles,
            };
            let walks = 1.0 - walkers * (3.25 / 1.2) / 3600.0;
            let book = gap(yard.is_main, yard.way, 1).carries(yard.against() + rides) * walks;
            println!(
                "| {name} | {:.0} | {bicycles:.0} | {walkers:.0} | {out:.0} | {book:.0} |",
                yard.against()
            );
        }
    }
    println!("\n## Right at a signal, past people on foot, 40 s of green in 80");
    head(&["On foot an hour", "get round", "by the book"]);
    for walkers in [0.0, 100.0, 300.0, 600.0] {
        let yard = Yard {
            rule: Rule::Green(40, 30),
            is_main: true,
            walkers,
            ..Yard::side(Way::Right, 1, 0.0)
        };
        let [out, ..] = watched(&yard, days);
        let book = SATURATION * right_past_walkers(walkers, 40.0, 80.0) * 38.0 / 80.0;
        println!("| {walkers:.0} | {out:.0} | {book:.0} |");
    }
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let days = args.next_if(|one| one.parse::<u64>().is_ok());
    let days = days.map_or(3, |days| days.parse().expect("a number"));
    let mut parts: Vec<String> = args.collect();
    if parts.is_empty() {
        parts = ["saturation", "side", "left", "right", "others"]
            .map(str::to_owned)
            .to_vec();
    }
    println!("{days} days each.");
    for part in parts {
        match part.as_str() {
            "saturation" => saturation(days),
            "side" => side(days),
            "left" => left(days),
            "right" => right(days),
            "others" => others(days),
            _ => panic!("there is no part {part}"),
        }
    }
}
