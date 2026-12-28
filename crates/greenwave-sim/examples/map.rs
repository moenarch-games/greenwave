//! Tells what the import makes of a file, and draws it as an SVG:
//! `map FILE.osm[.gz|.pbf] [OUT.svg]`.
use std::fmt::Write as _;

use greenwave_sim::import;
use greenwave_sim::network::{Network, Use};

fn main() {
    let mut args = std::env::args().skip(1);
    let file = args.next().expect("a file");
    let bytes = std::fs::read(&file).expect("the file");
    let begun = std::time::Instant::now();
    let plain = match import::read(&file, &bytes) {
        Ok(plain) => plain,
        Err(why) => return println!("refused: {why}"),
    };
    let network = Network::new(plain);
    println!("read in {:?}", begun.elapsed());
    let plain = &network.plain;
    let crossings = network
        .junctions
        .iter()
        .filter(|one| one.is_crossing(&network))
        .count();
    println!(
        "{} links, {} junctions ({crossings} crossings, {} with signals), {} turns, {} gates, {} houses",
        plain.links.len(),
        network.junctions.len(),
        plain.signals.len(),
        network.turns.len(),
        plain.gates.len(),
        plain.buildings.len()
    );
    let sum =
        |of: fn(&greenwave_sim::network::Link) -> f64| plain.links.iter().map(of).sum::<f64>();
    println!(
        "{:.1} km of lanes, {:.0} homes, {:.0} jobs",
        plain
            .links
            .iter()
            .map(|link| link.length * link.lanes.len() as f64)
            .sum::<f64>()
            / 1000.0,
        sum(|link| link.homes),
        sum(|link| link.jobs)
    );
    let mut short: Vec<usize> = (0..plain.links.len())
        .filter(|id| plain.links[*id].length < 12.0)
        .collect();
    short.sort_by(|a, b| plain.links[*a].length.total_cmp(&plain.links[*b].length));
    for id in &short {
        let link = &plain.links[*id];
        let at = network.junctions[link.to].at;
        println!(
            "short link {id} {:?} {}: {:.1} m, {} to {} ({:.0} {:.0}), ring {}",
            link.class, link.name, link.length, link.from, link.to, at.x, at.y, link.ring
        );
    }
    for gate in &plain.gates {
        let link = gate.into.or(gate.out).unwrap();
        let link = &plain.links[link];
        println!(
            "gate {:?} {} into {:?} out {:?}",
            link.class, link.name, gate.into, gate.out
        );
    }
    for junction in &plain.signals {
        let place = &network.junctions[*junction];
        println!(
            "signals {junction} at {:.0} {:.0}: {} roads in, {} movements, {} turns",
            place.at.x,
            place.at.y,
            place.arriving.len(),
            place.movements.len(),
            place.turns.len()
        );
    }
    let Some(out) = args.next() else { return };
    let (mut low, mut high) = (glam::DVec2::MAX, glam::DVec2::MIN);
    for link in &plain.links {
        for at in &link.path {
            low = low.min(*at);
            high = high.max(*at);
        }
    }
    let size = high - low;
    let mut svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='{} {} {} {}' width='{}' height='{}'><rect x='{}' y='{}' width='100%' height='100%' fill='#eee'/>",
        low.x,
        -high.y,
        size.x,
        size.y,
        size.x * 1.6,
        size.y * 1.6,
        low.x,
        -high.y
    );
    let line = |points: &[glam::DVec2], color: &str, wide: f64| {
        let points: String = points
            .iter()
            .map(|at| format!("{:.1},{:.1} ", at.x, -at.y))
            .collect();
        format!("<polyline points='{points}' fill='none' stroke='{color}' stroke-width='{wide}'/>")
    };
    for house in &plain.buildings {
        let points: String = house
            .outline
            .iter()
            .map(|at| format!("{:.1},{:.1} ", at.x, -at.y))
            .collect();
        write!(
            svg,
            "<polygon points='{points}' fill='{}'/>",
            if house.is_home { "#d8cfc0" } else { "#c0c8d8" }
        )
        .unwrap();
    }
    for link in &plain.links {
        for lane in 0..link.lanes.len() {
            let path: Vec<_> = (0..=(link.length / 5.0) as usize + 1)
                .map(|step| link.place(lane, (step as f64 * 5.0).min(link.length)).0)
                .collect();
            let color = match link.lanes[lane].of {
                Use::Traffic => "#555",
                Use::Bicycles => "#c33",
                Use::Buses => "#a80",
            };
            svg += &line(&path, color, link.lanes[lane].width() - 0.6);
        }
    }
    for turn in &network.turns {
        svg += &line(&turn.path, if turn.cycles { "#f99" } else { "#6bf" }, 0.5);
    }
    for (id, junction) in network.junctions.iter().enumerate() {
        let color = if plain.signals.contains(&id) {
            "#0a0"
        } else {
            "#00a"
        };
        write!(
            svg,
            "<circle cx='{:.1}' cy='{:.1}' r='2' fill='{color}'/>",
            junction.at.x, -junction.at.y
        )
        .unwrap();
        if plain.signals.contains(&id) {
            write!(
                svg,
                "<text x='{:.1}' y='{:.1}' font-size='12'>{id}</text>",
                junction.at.x + 4.0,
                -junction.at.y
            )
            .unwrap();
        }
    }
    svg += "</svg>";
    std::fs::write(out, svg).expect("the picture");
}
