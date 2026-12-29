//! Which way a road goes and to whom it is closed: whoever lives there still gets home.
use std::sync::Arc;

use greenwave_sim::demand::Hour;
use greenwave_sim::network::{Class, LinkId, Network};
use greenwave_sim::plan::{Command, District, Plan, Shut};
use greenwave_sim::replay::{Session, Whereabouts};
use greenwave_sim::scenario::Bundled;
use greenwave_sim::section::Tool;
use greenwave_sim::trial::{Verdict, run};
use greenwave_sim::vehicle::Kind;

fn kolde() -> (&'static Bundled, Arc<District>) {
    let bundled = Bundled::find("kolde-ring").unwrap();
    (bundled, bundled.open())
}

/// Cars and lorries that drove along a link and on into another.
fn through(network: &Network, verdict: &Verdict, link: LinkId) -> u32 {
    let turns = network.onward[link].iter().flatten();
    turns.map(|turn| verdict.strain.came[*turn]).sum()
}

#[test]
fn a_closed_street_has_only_those_who_live_there() {
    let (bundled, district) = kolde();
    let network = &district.network;
    let demand = bundled.demand(&district, Hour::Midday, 2);
    let before = run(&district, &demand, Plan::default());
    // The side street that most come through.
    let link = (0..network.links().len())
        .filter(|link| network.link(*link).class >= Class::Street)
        .max_by_key(|link| through(network, &before, *link))
        .unwrap();
    let links = network.street(link);
    let sum = |verdict: &Verdict| -> u32 {
        links
            .iter()
            .map(|link| through(network, verdict, *link))
            .sum()
    };
    let shut = Some(Shut::Motors);
    let command = Command::SetShut {
        links: links.clone(),
        shut,
    };
    let plan = Plan::default().with(&district, &command).unwrap();
    assert!(plan.cost(&district) > 0);
    let after = run(&district, &demand, plan.clone());
    let (was, is) = (sum(&before), sum(&after));
    println!("{}: {was} before, {is} after", network.link(link).name);
    assert!(was > 40 && is * 2 < was, "{was}, then {is}");
    let share = |verdict: &Verdict| verdict.report.motors().arrived_share();
    assert!(share(&after) > share(&before) - 0.01);
    // Opened again, nothing is left of it.
    let open = Command::SetShut { links, shut: None };
    assert_eq!(plan.with(&district, &open).unwrap(), Plan::default());
}

#[test]
fn roads_that_lead_out_cannot_be_closed_or_made_one_way() {
    let (_, district) = kolde();
    let gates = &district.network.plain.gates;
    let link = gates.iter().find_map(|gate| gate.into).unwrap();
    let shut = Some(Shut::All);
    let links = vec![link];
    let close = Command::SetShut { links, shut };
    assert!(Plan::default().with(&district, &close).is_err());
    for tool in Tool::WAYS {
        assert!(Plan::default().offer(&district, tool, link, false).is_err());
    }
}

#[test]
fn a_one_way_street_can_be_lived_in_turned_and_taken_back() {
    let (bundled, district) = kolde();
    let network = &district.network;
    let demand = bundled.demand(&district, Hour::Midday, 3);
    let mark = |plan: &Plan, tool: Tool, link: LinkId| {
        let there = district.marked(&plan.lanes);
        let lanes = plan.offer(&there, tool, link, false)?.lanes;
        plan.with(&district, &Command::SetLanes { lanes })
    };
    let mut tried = [0; 3];
    let ways = [Tool::OneWayBicycles, Tool::OneWayCars, Tool::OneWay];
    for link in 0..network.links().len() {
        for (tool, tried) in ways.into_iter().zip(&mut tried) {
            let Ok(plan) = mark(&Plan::default(), tool, link) else {
                continue;
            };
            let back = network.link(link).opposite.unwrap();
            let there = district.marked(&plan.lanes);
            assert!(there.network.link(link).takes(Kind::Car));
            assert!(!there.network.link(back).takes(Kind::Car));
            if tool == Tool::OneWayBicycles {
                assert!(there.network.link(back).takes(Kind::Bicycle));
            }
            if let Ok(turned) = mark(&plan, Tool::Turned, link) {
                let there = district.marked(&turned.lanes);
                assert!(!there.network.link(link).takes(Kind::Car));
                assert!(there.network.link(back).takes(Kind::Car));
            }
            // An hour with a few of them.
            if *tried % 12 == 0 {
                let found = run(&district, &demand, Plan::default()).report.all();
                let after = run(&district, &demand, plan.clone()).report.all();
                assert_eq!(found.due, after.due);
                let (found, after) = (found.arrived_share(), after.arrived_share());
                assert!(after > found - 0.03, "{link}: {found}, then {after}");
            }
            *tried += 1;
            let lanes = plan.lanes.keys().map(|link| (*link, None)).collect();
            let as_found = plan.with(&district, &Command::SetLanes { lanes });
            assert_eq!(as_found.unwrap(), Plan::default());
        }
    }
    println!("{tried:?} one-way streets");
    assert!(tried.iter().all(|tried| *tried > 10), "{tried:?}");
}

#[test]
fn a_session_with_closed_roads_can_be_kept() {
    let place = Whereabouts::Bundled("hammer-strasse".into());
    let mut session = Session::new(place, Hour::Evening, 5).unwrap();
    for _ in 0..600 {
        session.world.tick();
    }
    let links: Vec<LinkId> = (0..session.world.district.network.links().len()).collect();
    for (shut, links) in Shut::ALL.into_iter().zip(links.chunks(60)) {
        let command = Command::SetShut {
            links: links.to_vec(),
            shut: Some(shut),
        };
        session.apply(command).unwrap();
        for _ in 0..200 {
            session.world.tick();
        }
    }
    let text = serde_json::to_string(&session.record()).unwrap();
    let again = Session::resume(serde_json::from_str(&text).unwrap()).unwrap();
    assert_eq!(again.world.hash(), session.world.hash());
    assert_eq!(again.world.plan, session.world.plan);
}
