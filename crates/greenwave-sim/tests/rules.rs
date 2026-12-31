//! The rules held against small districts of their own and against the bundled ones.

use std::fmt::Write;
use std::sync::Arc;

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::import;
use greenwave_sim::network::{Control, JunctionId, Network};
use greenwave_sim::plan::{Command, District, Plan, RETIME, SIGNALS_OFF, keeps_signals};
use greenwave_sim::replay::{Session, Whereabouts};
use greenwave_sim::scenario::{Bundled, DISTRICTS};
use greenwave_sim::signal::{self, Programme};
use greenwave_sim::trial::run;
use greenwave_sim::vehicle::{Kind, TICKS_PER_SECOND};
use greenwave_sim::wave::approaches;
use greenwave_sim::world::World;

/// Metres in a thousandth of a degree of latitude.
const STEP: f64 = 111.195;

/// A straight main road from west to east with two signals on it, each crossed by a side road, as
/// an OpenStreetMap file. `apart` metres lie between the signals.
fn arterial(apart: f64) -> String {
    let mut nodes = String::new();
    let mut node = |id: u32, x: f64, y: f64, tags: &str| {
        // On the equator a degree is as long both ways.
        let (lon, lat) = (x / STEP / 1000.0, y / STEP / 1000.0);
        writeln!(
            nodes,
            r#"<node id="{id}" lon="{lon:.7}" lat="{lat:.7}">{tags}</node>"#
        )
        .unwrap();
    };
    let signals = r#"<tag k="highway" v="traffic_signals"/>"#;
    node(1, -500.0, 0.0, "");
    node(2, 0.0, 0.0, signals);
    node(3, apart, 0.0, signals);
    node(4, apart + 500.0, 0.0, "");
    node(5, 0.0, 400.0, "");
    node(6, 0.0, -400.0, "");
    node(7, apart, 400.0, "");
    node(8, apart, -400.0, "");
    let way = |id: u32, nodes: &[u32], class: &str, name: &str| {
        let nodes: String = nodes
            .iter()
            .map(|id| format!(r#"<nd ref="{id}"/>"#))
            .collect();
        format!(
            r#"<way id="{id}">{nodes}<tag k="highway" v="{class}"/><tag k="name" v="{name}"/><tag k="maxspeed" v="50"/></way>"#
        )
    };
    format!(
        r#"<?xml version="1.0"?><osm version="0.6">{nodes}{}{}{}</osm>"#,
        way(1, &[1, 2, 3, 4], "primary", "Main"),
        way(2, &[5, 2, 6], "secondary", "First"),
        way(3, &[7, 3, 8], "secondary", "Second"),
    )
}

fn own(text: &str) -> Arc<District> {
    Arc::new(District::new(
        import::read("test", text.as_bytes()).unwrap(),
    ))
}

fn at(network: &Network, x: f64) -> JunctionId {
    // The import puts the middle of the nodes at the origin, so the order is what counts.
    let mut signals: Vec<JunctionId> = network.plain.signals.iter().copied().collect();
    signals.sort_by(|a, b| {
        network.junctions[*a]
            .at
            .x
            .total_cmp(&network.junctions[*b].at.x)
    });
    signals[usize::from(x > 0.0)]
}

fn programme<'a>(district: &'a District, plan: &'a Plan, junction: JunctionId) -> &'a Programme {
    match plan.control(district, junction) {
        Control::Signals(programme) => programme,
        other => panic!("no signals: {other:?}"),
    }
}

fn set(junction: JunctionId, programme: Programme) -> Command {
    Command::SetControl {
        junction,
        control: Some(Control::Signals(programme)),
    }
}

/// The programme with `share` of the greens for the main road.
fn shared(old: &Programme, network: &Network, junction: JunctionId, share: f64) -> Programme {
    let mut programme = old.clone();
    let movements = &network.junctions[junction].movements;
    let weights: Vec<f64> = programme
        .phases
        .iter()
        .map(|phase| {
            let main = movements.iter().enumerate().any(|(index, one)| {
                phase.green & (1 << index) != 0 && network.link(one.from).name == "Main"
            });
            if main { share } else { 1.0 - share }
        })
        .collect();
    let greens = programme.phases.iter().map(|phase| phase.seconds).sum();
    let least = signal::least(network, junction, &programme.greens());
    programme.share(&weights, greens, &least);
    programme
}

#[test]
fn a_file_becomes_two_crossings_with_signals() {
    let district = own(&arterial(250.0));
    let network = &district.network;
    assert_eq!(network.plain.signals.len(), 2);
    let crossings = network
        .junctions
        .iter()
        .filter(|one| one.is_crossing(network));
    assert_eq!(crossings.count(), 2);
    let first = at(network, 0.0);
    assert_eq!(network.junctions[first].arriving.len(), 4);
    // Three ways on from each of four roads.
    let turns = network.junctions[first]
        .turns
        .iter()
        .filter(|turn| network.turns[**turn].for_cars());
    assert_eq!(turns.count(), 12);
    assert_eq!(network.plain.gates.len(), 6);
}

#[test]
fn what_cannot_be_played_is_refused_with_a_sentence() {
    for text in [
        "",
        "no map at all",
        "<osm version=\"0.6\"></osm>",
        "<html></html>",
    ] {
        let why = import::read("test", text.as_bytes()).unwrap_err();
        assert!(why.ends_with('.') && why.len() > 20, "{why}");
    }
    let large = vec![0; import::LARGEST_FILE + 1];
    assert!(
        import::read("test", &large)
            .unwrap_err()
            .contains("60 MB is the most")
    );
}

#[test]
fn a_badly_timed_signal_fills_the_road_back_to_the_junction_before() {
    let district = own(&arterial(200.0));
    let network = &district.network;
    let demand = Arc::new(Demand::new(&district, Hour::Midday, 3, 1.0));
    let (first, second) = (at(network, 0.0), at(network, 1.0));
    let between = network
        .links()
        .iter()
        .position(|link| link.from == first && link.to == second)
        .unwrap();
    let plan = Plan::default();
    let good = shared(programme(&district, &plan, second), network, second, 0.7);
    let bad = shared(&good, network, second, 0.0);
    let [good, bad] = [good, bad].map(|programme| {
        let plan = plan.with(&district, &set(second, programme)).unwrap();
        run(&district, &demand, plan)
    });
    println!(
        "full for {:.0} s, and for {:.0} s with the bad programme",
        good.strain.full[between], bad.strain.full[between]
    );
    assert!(
        good.strain.full[between] < 60.0,
        "{}",
        good.strain.full[between]
    );
    assert!(
        bad.strain.full[between] > 300.0,
        "{}",
        bad.strain.full[between]
    );
    // Those on the side road never pass the bad signal, and wait for it all the same.
    let side = |verdict: &greenwave_sim::trial::Verdict| -> f64 {
        let links = network.links().iter().enumerate();
        links
            .filter(|(_, link)| link.to == first && link.name == "First")
            .map(|(id, _)| verdict.strain.stood[id][0])
            .sum()
    };
    assert!(
        side(&bad) > 1.3 * side(&good),
        "{} against {}",
        side(&bad),
        side(&good)
    );
}

#[test]
fn cars_and_bicycles_hold_each_other_up() {
    let district = own(&arterial(300.0));
    let mixed = Arc::new(Demand::new(&district, Hour::Morning, 1, 1.0));
    let only = |bicycles: bool| {
        let mut demand = (*mixed).clone();
        demand
            .trips
            .retain(|trip| trip.kind.is_bicycle() == bicycles);
        Arc::new(demand)
    };
    let lost = |demand: &Arc<Demand>| run(&district, demand, Plan::default()).report;
    let together = lost(&mixed);
    let cars = lost(&only(false)).motors().lost();
    let bicycles = lost(&only(true)).of(Kind::Bicycle).lost();
    assert!(
        together.motors().lost() > cars + 1.0,
        "{} against {cars}",
        together.motors().lost()
    );
    let both = together.of(Kind::Bicycle).lost();
    assert!(both > bicycles + 1.0, "{both} against {bicycles}");
}

#[test]
fn alone_on_the_road_nobody_loses_much() {
    let bundled = &DISTRICTS[0];
    let district = bundled.open();
    let mut demand = (*bundled.demand(&district, Hour::Midday, 1))
        .clone()
        .without_buses()
        .without_walkers();
    // One every minute.
    let mut next = 0;
    demand.trips.retain(|trip| {
        let goes = trip.due >= next;
        if goes {
            next = trip.due + 60 * TICKS_PER_SECOND;
        }
        goes
    });
    let count = demand.trips.len();
    let report = run(&district, &Arc::new(demand), Plan::default())
        .report
        .all();
    assert!(count > 20);
    assert_eq!(report.arrived as usize, count);
    // Signals are all there is to wait for.
    assert!((0.0..60.0).contains(&report.lost()), "{}", report.lost());
}

/// A road with a bend of `radius` metres by a right angle, or as long and straight without one.
fn bent(radius: Option<f64>) -> String {
    let (mut nodes, mut refs) = (String::new(), String::new());
    let mut places = vec![(-200.0, 0.0)];
    let around = radius.unwrap_or(20.0);
    for step in 0..=9 {
        let angle = f64::from(step) * 10.0_f64.to_radians();
        places.push(match radius {
            Some(_) => (
                libm::sin(angle) * around,
                around - libm::cos(angle) * around,
            ),
            None => (angle * around, 0.0),
        });
    }
    places.push(match radius {
        Some(_) => (around, 100.0 + around),
        None => (100.0 + around * std::f64::consts::FRAC_PI_2, 0.0),
    });
    // A lane on the way, or it would be no network of roads.
    places.extend([(-120.0, 0.0), (-120.0, -150.0)]);
    for (id, (x, y)) in (1..).zip(places) {
        let (lon, lat) = (x / STEP / 1000.0, y / STEP / 1000.0);
        write!(nodes, r#"<node id="{id}" lon="{lon:.7}" lat="{lat:.7}"/>"#).unwrap();
        if id < 13 {
            write!(refs, r#"<nd ref="{id}"/>"#).unwrap();
        }
        if id == 1 {
            refs.push_str(r#"<nd ref="13"/>"#);
        }
    }
    format!(
        r#"<?xml version="1.0"?><osm version="0.6">{nodes}<way id="1">{refs}<tag k="highway" v="secondary"/><tag k="name" v="Bend"/><tag k="maxspeed" v="50"/></way><way id="2"><nd ref="13"/><nd ref="14"/><tag k="highway" v="residential"/><tag k="name" v="Lane"/></way></osm>"#
    )
}

#[test]
fn a_bend_slows_whoever_drives_and_lorries_most() {
    // Seconds one of each kind takes, alone, and the slowest it gets on the way.
    let drive = |radius: Option<f64>, kind: Kind| -> (f64, f64) {
        let district = own(&bent(radius));
        let mut demand = Demand::new(&district, Hour::Midday, 1, 1.0);
        let name = |link: usize| &district.network.link(link).name;
        demand
            .trips
            .retain(|trip| name(trip.from) == "Bend" && name(trip.to) == "Bend");
        demand.trips.truncate(1);
        demand.trips[0].kind = kind;
        let mut world = World::new(Arc::clone(&district), Arc::new(demand), Plan::default());
        let mut slowest = f64::MAX;
        while !world.is_over() {
            world.tick();
            if let Some(me) = world.vehicles.iter().flatten().next() {
                slowest = slowest.min(me.speed);
            }
        }
        let course = world.courses[0];
        let ticks = course.ended.unwrap() - course.begun.unwrap();
        (ticks as f64 / TICKS_PER_SECOND as f64, slowest)
    };
    let (straight, tight) = (drive(None, Kind::Car), drive(Some(20.0), Kind::Car));
    println!("cars {straight:?} and {tight:?}, in s and m/s");
    assert!(straight.1 > 12.0 && (5.5..8.5).contains(&tight.1));
    assert!((2.0..10.0).contains(&(tight.0 - straight.0)));
    let lorry = drive(Some(20.0), Kind::Lorry);
    println!("a lorry {lorry:?}");
    assert!(lorry.1 < tight.1 * 0.85 && lorry.0 > tight.0);
    // A bicycle leans into it and is no faster on the straight anyway.
    let bicycles = [None, Some(20.0)].map(|radius| drive(radius, Kind::Bicycle).1);
    assert!(bicycles[1] > bicycles[0] * 0.9, "{bicycles:?}");
}

#[test]
fn every_district_runs_and_strains() {
    for bundled in &DISTRICTS {
        let district = bundled.open();
        let demand = bundled.demand(&district, Hour::Morning, 1);
        let verdict = run(&district, &demand, Plan::default());
        let all = verdict.report.all();
        assert!(all.due > 500, "{}: {} trips", bundled.name, all.due);
        assert!(
            all.arrived_share() > 0.75,
            "{}: {:.2} arrive",
            bundled.name,
            all.arrived_share()
        );
        assert!(
            all.lost() > 20.0,
            "{}: {:.1} s lost",
            bundled.name,
            all.lost()
        );
    }
}

#[test]
fn a_session_is_its_commands() {
    let place = Whereabouts::Bundled("hammer-strasse".into());
    let mut session = Session::new(place, Hour::Evening, 5).unwrap();
    for _ in 0..900 {
        session.world.tick();
    }
    let district = Arc::clone(&session.world.district);
    let junction = *district.network.plain.signals.first().unwrap();
    let mut longer = programme(&district, &Plan::default(), junction).clone();
    longer.phases[0].seconds += 8;
    session.apply(set(junction, longer)).unwrap();
    session
        .apply(Command::SetLimit {
            links: district.network.street(0),
            limit: 20,
        })
        .unwrap();
    for _ in 0..900 {
        session.world.tick();
    }
    let text = serde_json::to_string(&session.record()).unwrap();
    let again = Session::resume(serde_json::from_str(&text).unwrap()).unwrap();
    assert_eq!(again.world.hash(), session.world.hash());
    assert_eq!(again.world.plan, session.world.plan);

    let mut old = session.record();
    old.version = 0;
    assert!(
        Session::resume(old)
            .unwrap_err()
            .contains("another version")
    );
}

#[test]
fn a_players_own_district_is_saved_whole() {
    let plain = import::read("test", arterial(250.0).as_bytes()).unwrap();
    let mut session = Session::new(Whereabouts::Own(Box::new(plain)), Hour::Morning, 2).unwrap();
    for _ in 0..600 {
        session.world.tick();
    }
    let text = serde_json::to_string(&session.record()).unwrap();
    let again = Session::resume(serde_json::from_str(&text).unwrap()).unwrap();
    assert_eq!(again.world.hash(), session.world.hash());
}

#[test]
fn whatever_signals_were_found_can_be_changed() {
    for bundled in &DISTRICTS {
        let district = bundled.open();
        for (junction, control) in district.controls.iter().enumerate() {
            let Control::Signals(programme) = control else {
                continue;
            };
            let command = set(
                junction,
                programme.stretched(&district.network, junction, 100),
            );
            Plan::default()
                .with(&district, &command)
                .unwrap_or_else(|why| panic!("{}: {why}", district.network.name(junction)));
        }
    }
}

#[test]
fn what_is_taken_back_costs_nothing_and_changes_nothing() {
    let bundled = Bundled::find("hammer-strasse").unwrap();
    let district = bundled.open();
    let mut signals = district.network.plain.signals.iter().copied();
    let is_small = |junction: &JunctionId| keeps_signals(&district.network, *junction).is_none();
    let junction = signals.clone().find(is_small).unwrap();
    let first = Plan::default();
    let large = signals.find(|junction| !is_small(junction)).unwrap();
    let why = first.with(
        &district,
        &Command::SetControl {
            junction: large,
            control: Some(Control::RightFirst),
        },
    );
    assert!(why.unwrap_err().contains("on foot"));
    let mut programme = programme(&district, &first, junction).clone();
    programme.phases[0].seconds += 4;
    let changed = first.with(&district, &set(junction, programme)).unwrap();
    assert_eq!(changed.cost(&district), RETIME);
    let off = Command::SetControl {
        junction,
        control: Some(Control::RightFirst),
    };
    let dark = changed.with(&district, &off).unwrap();
    assert_eq!(dark.cost(&district), SIGNALS_OFF);
    let back = Command::SetControl {
        junction,
        control: None,
    };
    assert_eq!(dark.with(&district, &back).unwrap(), first);
}

#[test]
fn matched_signals_let_the_road_flow() {
    let district = own(&arterial(300.0));
    let network = &district.network;
    let (first, second) = (at(network, 0.0), at(network, 1.0));
    let start = Plan::default();
    // How long cars stand on the way from the first signal to the second.
    let between = network
        .links()
        .iter()
        .position(|link| link.from == first && link.to == second)
        .unwrap();
    let stood = |programme: &Programme| -> f64 {
        let plan = start
            .with(&district, &set(second, programme.clone()))
            .unwrap();
        (1..=3)
            .map(|seed| {
                let mut demand = Demand::new(&district, Hour::Midday, seed, 1.0);
                // A platoon of those who go straight on, for whom the wave is.
                let name = |link: usize| &network.link(link).name;
                demand
                    .trips
                    .retain(|trip| name(trip.from) == name(trip.to) && !trip.kind.is_bicycle());
                run(&district, &Arc::new(demand), plan.clone()).strain.stood[between][0] / 180.0
            })
            .sum()
    };
    let approach = approaches(&district, &start, second)
        .into_iter()
        .find(|approach| approach.from == first)
        .unwrap();
    let matched = approach.matched(&district, &start).unwrap();
    let cycle = matched.cycle();
    let by_offset: Vec<f64> = (0..8)
        .map(|step| {
            let mut other = matched.clone();
            other.offset = (matched.offset + step * cycle / 8) % cycle;
            stood(&other)
        })
        .collect();
    println!("minutes stood, each an eighth of the cycle later than matched: {by_offset:.0?}");
    let worst = by_offset.iter().copied().fold(0.0, f64::max);
    assert!(by_offset.iter().all(|other| by_offset[0] <= *other));
    assert!(worst > by_offset[0] * 1.5, "{by_offset:?}");
}

#[test]
fn a_programme_nobody_could_drive_by_is_refused() {
    let district = own(&arterial(250.0));
    let junction = at(&district.network, 0.0);
    let plan = Plan::default();
    let first = programme(&district, &plan, junction);
    let mut short = first.clone();
    short.phases[0].seconds = 2;
    // A movement that never gets green.
    let mut forgotten = first.clone();
    forgotten.phases.pop();
    // Everybody at once.
    let mut together = first.clone();
    let all = first.phases.iter().fold(0, |all, phase| all | phase.green);
    together.phases[0].green = all;
    for programme in [short, forgotten, together] {
        assert!(plan.with(&district, &set(junction, programme)).is_err());
    }
}

#[test]
fn a_district_comes_with_its_surroundings_and_a_save_of_it_fits_a_browser() {
    for bundled in &DISTRICTS {
        let plain = &bundled.open().network.plain;
        let scenery = &plain.scenery;
        assert!(plain.buildings.len() > 300, "{}", bundled.name);
        assert!(scenery.things.len() > 200 && scenery.areas.len() > 20 && scenery.ways.len() > 200);
        // A page may keep five million characters.
        let long = serde_json::to_string(plain).unwrap().len();
        assert!(long < 3_000_000, "{} takes {long}", bundled.name);
    }
}
