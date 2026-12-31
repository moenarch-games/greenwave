//! The panels over the map: the hour and the money, how people fare, what the last change was
//! worth, the junction or road that is chosen, and the pages before and beside the game.
use std::collections::BTreeMap;

use glam::{DVec2, Vec2};
use greenwave_sim::demand::Hour;
use greenwave_sim::foot::{CrossingId, Guard, Help};
use greenwave_sim::geometry::heading;
use greenwave_sim::lesson::{LESSONS, Lesson};
use greenwave_sim::measure::{Fared, Report};
use greenwave_sim::network::{Arrows, Class, Control, JunctionId, LinkId, Network, Use};
use greenwave_sim::plan::{Shut, help_price, helps, keeps_signals, main_road, price};
use greenwave_sim::section::Tool;
use greenwave_sim::signal::{self, Layout, Light, Programme, Runs};
use greenwave_sim::vehicle::{Bound, Cause, Kind, TICKS_PER_SECOND};
use greenwave_sim::wave;

use crate::controls::Controls;
use crate::game::{Chosen, Game, Judged, Overlay, Page, Tab, color_of, districts, slowed};
use crate::store::Options;
use crate::ui::{Align, Area, BRASS, FADED, GREEN, INK, PAPER, RED, Ui};
use crate::view::placed;
use crate::words;

/// Height of a line of text in a panel.
const LINE: f32 = 21.0;
const LEFT: f32 = 336.0;
const RIGHT: f32 = 356.0;
/// Neighbours a junction's panel tells about.
const MOST_NEAR: usize = 3;
/// Crossings a road's panel has room for.
const MOST_CROSSINGS: usize = 3;

/// Draws everything and does what is clicked.
pub fn draw(ui: &mut Ui, game: &mut Game, controls: &Controls, options: &mut Options) {
    match game.page {
        Page::Title => title(ui, game, options),
        Page::Help => {
            // Under the help the map stays, but no click reaches it.
            help(ui, game, controls, options);
            ui.covered = true;
        }
        Page::Play => {
            let first = ui.items.len();
            top(ui, game, controls);
            let low = fares(ui, game);
            if let Some(lesson) = game.lesson() {
                lesson_panel(ui, game, options, lesson, low);
            } else if options.hints() {
                first_steps(ui, game, options, low);
            }
            match game.chosen {
                Chosen::Junction(junction) => junction_panel(ui, game, junction),
                Chosen::Road(link) => road_panel(ui, game, link),
                Chosen::Vehicle(trip) => vehicle_panel(ui, game, trip),
                Chosen::Nothing => {}
            }
            over(ui, game);
            // The names lie under the panels, but the panels take the pointer first.
            let panels = ui.items.split_off(first);
            names(ui, game);
            if game.overlay == Overlay::Slow {
                slow_places(ui, game);
                causes(ui);
            }
            ui.items.extend(panels);
        }
    }
    if game.page == Page::Title || game.lesson().is_none() {
        credit(ui);
    }
    notice(ui, game);
}

/// Euros with thousands apart.
fn euros(amount: u32) -> String {
    let digits = amount.to_string();
    let mut text = String::from("€");
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// Minutes and seconds.
fn time(seconds: f64) -> String {
    let seconds = seconds.round().max(0.0) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn top(ui: &mut Ui, game: &mut Game, controls: &Controls) {
    let Some(session) = &game.session else { return };
    let world = &session.world;
    let mut bar = Area::new(12.0, 10.0, ui.size.x - 24.0, 46.0);
    ui.panel(bar);
    bar = bar.inset(8.0);
    bar.column(6.0);
    let clock = world.clock() / TICKS_PER_SECOND;
    let clock = format!("{:02}:{:02}", clock / 3600, clock / 60 % 60);
    ui.text(bar.column(62.0), &clock, 22.0, PAPER, Align::Left);
    let name = &world.district.network.plain.name;
    let mut place = bar.column(210.0);
    place.size.x -= 8.0;
    ui.text(
        place,
        &shortened(ui, name, 16.0, place.size.x),
        16.0,
        FADED,
        Align::Left,
    );

    let cost = game.cost();
    let color = if cost > game.goal.budget { RED } else { PAPER };
    let money = format!("{} of {}", euros(cost), euros(game.goal.budget));
    ui.text(bar.column(142.0), &money, 16.0, color, Align::Left);
    let (text, color, share) = match game.standing() {
        Some(standing) => {
            let color = if game.is_met() {
                GREEN
            } else if standing.saved < 0.0 {
                RED
            } else {
                BRASS
            };
            let word = if standing.saved < 0.0 {
                "more lost"
            } else {
                "less lost"
            };
            let part = (standing.saved.abs() * 100.0).round();
            if game.has_goal {
                let text = format!("{part}% {word}, goal {:.0}%", game.goal.saving * 100.0);
                (text, color, standing.saved / game.goal.saving)
            } else {
                (format!("{part}% {word}, goal to come"), FADED, 0.0)
            }
        }
        None => ("The hour is played ahead…".into(), FADED, 0.0),
    };
    let mut goal = bar.column(166.0);
    ui.text(goal.row(18.0), &text, 15.0, color, Align::Left);
    goal.row(3.0);
    goal.size.y = 7.0;
    ui.bar(goal, share as f32, color);

    if ui.button(bar.right(58.0), "Menu", false) {
        game.leave();
    }
    bar.right(6.0);
    let help = format!("Help {}", controls.name("help"));
    if ui.button(bar.right(62.0), &help, false) {
        game.page = Page::Help;
    }
    bar.right(6.0);
    let label = format!("{} {}", game.overlay.name(), controls.name("queues"));
    if ui.button(bar.right(168.0), &label, false) {
        game.next_overlay();
    }
    bar.right(6.0);
    let again = format!("Again {}", controls.name("again"));
    if ui.button(bar.right(70.0), &again, false) {
        game.again();
    }
    bar.right(12.0);
    for (index, label) in [(3, "30x"), (2, "6x"), (1, "1x"), (0, "Pause")] {
        let width = if index == 0 { 56.0 } else { 40.0 };
        if ui.button(bar.right(width), label, game.speed == index) {
            game.speed = index;
        }
        bar.right(5.0);
    }
}

/// `text`, cut where it is wider than `width`.
fn shortened(ui: &Ui, text: &str, size: f32, width: f32) -> String {
    if ui.width(text, size) <= width {
        return text.into();
    }
    let mut short = text.to_string();
    while short.pop().is_some() {
        let cut = format!("{}…", short.trim_end());
        if ui.width(&cut, size) <= width {
            return cut;
        }
    }
    short
}

/// How people fare now, and what the hour comes to with the plan. Returns where the panel ends.
fn fares(ui: &mut Ui, game: &Game) -> f32 {
    let Some(session) = &game.session else {
        return 0.0;
    };
    let world = &session.world;
    let has_buses = !world.demand.runs.is_empty();
    let has_walkers = !world.demand.strolls.is_empty();
    // Two rows of figures for each, and a line that says where they come from.
    let more = f32::from(u8::from(has_buses) + u8::from(has_walkers)) * 3.0 * LINE;
    let panel = Area::new(12.0, 66.0, LEFT, 326.0 + more);
    ui.panel(panel);
    let mut area = panel.inset(12.0);
    let heading = |ui: &mut Ui, area: &mut Area, text: &str, columns: [&str; 3]| {
        let mut row = area.row(LINE);
        for column in columns.iter().rev() {
            ui.text(row.right(68.0), column, 13.0, FADED, Align::Right);
        }
        ui.text(row, text, 15.0, BRASS, Align::Left);
    };
    heading(
        ui,
        &mut area,
        "On the road now",
        ["on the way", "arrived", "lost each"],
    );
    let report = world.report();
    let mut going = [0_usize; Kind::COUNT];
    for one in world.vehicles.iter().flatten() {
        going[one.kind as usize] += 1;
    }
    let riders = report.of(Kind::Bus);
    going[Kind::Bus as usize] = (riders.due - riders.arrived) as usize;
    let kinds = Kind::ALL.into_iter();
    let kinds = kinds.filter(|kind| *kind != Kind::Bus || has_buses);
    let mut lines: Vec<(&str, &Fared, usize)> = kinds
        .map(|kind| (plural(kind), report.of(kind), going[kind as usize]))
        .collect();
    if has_walkers {
        let walks = world.feet.walkers.iter().flatten().count();
        lines.push(("On foot", &report.on_foot, walks));
    }
    for (name, fared, going) in lines {
        let mut row = area.row(LINE);
        ui.text(
            row.right(68.0),
            &time(fared.lost()),
            15.0,
            PAPER,
            Align::Right,
        );
        ui.text(
            row.right(68.0),
            &fared.arrived.to_string(),
            15.0,
            PAPER,
            Align::Right,
        );
        ui.text(
            row.right(68.0),
            &going.to_string(),
            15.0,
            PAPER,
            Align::Right,
        );
        ui.text(row, name, 15.0, PAPER, Align::Left);
    }
    let waiting = world.waiting();
    let line = if waiting > 0 {
        format!("{waiting} more cannot get into the district yet")
    } else {
        "Everybody who set out is on the road".into()
    };
    let color = if waiting > 20 { RED } else { FADED };
    ui.text(area.row(LINE), &line, 14.0, color, Align::Left);
    area.row(8.0);

    // Each column is the same hour with the same people.
    let columns = ["as found", "before", "now"];
    ui.text(
        area.row(LINE),
        "What each loses in all",
        15.0,
        BRASS,
        Align::Left,
    );
    heading(ui, &mut area, "", columns);
    let judged = [&game.imported, &game.before, &game.now];
    type Figure = fn(&Report) -> Fared;
    let rows: [(&str, Figure); 6] = [
        ("Cars", |report| report.kinds[0]),
        ("Lorries", |report| report.kinds[1]),
        ("Bicycles", |report| report.kinds[2]),
        ("Bus riders", |report| report.kinds[3]),
        ("On foot", |report| report.on_foot),
        ("All", Report::all),
    ];
    for (name, figure) in rows {
        if (name == "Bus riders" && !has_buses) || (name == "On foot" && !has_walkers) {
            continue;
        }
        let mut row = area.row(LINE);
        let first = game
            .imported
            .as_ref()
            .map(|one| figure(&one.verdict.report).lost());
        for one in judged.iter().rev() {
            let place = row.right(68.0);
            let Some(one) = one else {
                ui.text(place, "–", 15.0, FADED, Align::Right);
                continue;
            };
            let lost = figure(&one.verdict.report).lost();
            let color = match first {
                Some(first) if lost < first * 0.98 - 0.5 => GREEN,
                Some(first) if lost > first * 1.02 + 0.5 => RED,
                _ => PAPER,
            };
            ui.text(place, &time(lost), 15.0, color, Align::Right);
        }
        ui.text(row, name, 15.0, PAPER, Align::Left);
    }
    let mut row = area.row(LINE);
    for one in judged.iter().rev() {
        let text = one.as_ref().map_or("–".into(), |one| {
            format!("{:.0}%", one.verdict.report.all().arrived_share() * 100.0)
        });
        ui.text(row.right(68.0), &text, 15.0, PAPER, Align::Right);
    }
    ui.text(row, "Arrived", 15.0, PAPER, Align::Left);
    if has_buses {
        let known = world.district.network.plain.lines.iter();
        let text = if known.clone().all(|line| line.every.is_some()) {
            "Buses come as often as the place says"
        } else {
            "How often buses come and who rides is made up"
        };
        ui.text(area.row(LINE), text, 13.0, FADED, Align::Left);
    }
    if has_walkers {
        let text = "Who walks, and where to, is a guess";
        ui.text(area.row(LINE), text, 13.0, FADED, Align::Left);
    }
    area.row(6.0);
    if game.is_judging() {
        let mut row = area.row(LINE);
        ui.text(
            row.column(180.0),
            "Playing the hour with the plan",
            14.0,
            FADED,
            Align::Left,
        );
        row.at.y += 7.0;
        row.size.y = 7.0;
        ui.bar(row, game.trial_done() as f32, BRASS);
    } else {
        let (text, color) = verdict(game);
        ui.text(area.row(LINE), &text, 14.0, color, Align::Left);
    }
    panel.at.y + panel.size.y
}

fn plural(kind: Kind) -> &'static str {
    match kind {
        Kind::Car => "Cars",
        Kind::Lorry => "Lorries",
        Kind::Bicycle => "Bicycles",
        Kind::Bus => "Bus riders",
    }
}

/// The one thing that still keeps the plan from its goal.
fn verdict(game: &Game) -> (String, u32) {
    let Some(standing) = game.standing() else {
        return (String::new(), FADED);
    };
    if !game.has_goal {
        return (
            "What can be asked for here is being measured.".into(),
            FADED,
        );
    }
    if game.is_met() {
        return ("The goal is met.".into(), GREEN);
    }
    if game.cost() == 0 {
        let (saving, budget) = (game.goal.saving * 100.0, euros(game.goal.budget));
        let text = if game.lesson().is_none() && game.measured[1] < 0.05 {
            // Honest where the place is too full: signals alone do nothing for it.
            format!("Signals alone help little here. The goal: {saving:.0}% less, for {budget}")
        } else {
            format!("The goal: {saving:.0}% less lost, for {budget}")
        };
        return (text, FADED);
    }
    let text = if !standing.all_arrive {
        "Not good: fewer arrive than before."
    } else if !standing.spares_bicycles {
        "Not good: it is paid for by those who cycle."
    } else if !standing.spares_motors {
        "Not good: it is paid for by those who drive."
    } else if !standing.spares_riders {
        "Not good: it is paid for by those who go by bus."
    } else if !standing.spares_walkers {
        "Not good: it is paid for by those who walk."
    } else if !standing.saves_enough {
        "Not enough saved yet."
    } else {
        "It works, but costs more than there is."
    };
    (text.into(), if standing.saved < 0.0 { RED } else { BRASS })
}

/// A panel at the right with a heading. Returns the room for its lines; true if it was closed.
fn side_panel(ui: &mut Ui, height: f32, name: &str, about: &str) -> (Area, bool) {
    let panel = Area::new(
        ui.size.x - RIGHT - 12.0,
        66.0,
        RIGHT,
        height.min(ui.size.y - 104.0),
    );
    ui.panel(panel);
    let mut area = panel.inset(12.0);
    let mut head = area.row(26.0);
    let closed = ui.button(head.right(26.0), "x", false);
    let name = shortened(ui, name, 19.0, head.size.x - 6.0);
    ui.text(head, &name, 19.0, PAPER, Align::Left);
    ui.text(area.row(20.0), about, 14.0, FADED, Align::Left);
    area.row(6.0);
    (area, closed)
}

/// The side a road comes from.
fn side_of(network: &Network, link: LinkId) -> &'static str {
    let from = -heading(&network.link(link).path, true);
    let eighth = (from.x.atan2(from.y) / std::f64::consts::FRAC_PI_4).round() as i32;
    ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][eighth.rem_euclid(8) as usize]
}

fn road_name(network: &Network, link: LinkId) -> String {
    let link = network.link(link);
    if !link.name.is_empty() {
        return link.name.clone();
    }
    match link.class {
        Class::Cycleway => "Cycle path".into(),
        _ => "Road without a name".into(),
    }
}

/// Who has green in a phase: the sides they come from.
fn told(network: &Network, junction: JunctionId, green: u64) -> String {
    if green == 0 {
        return "Everybody on foot".into();
    }
    let movements = &network.junctions[junction].movements;
    let mut straight: Vec<&str> = Vec::new();
    let mut left: Vec<&str> = Vec::new();
    for (index, movement) in movements.iter().enumerate() {
        if green & (1 << index) == 0 {
            continue;
        }
        let list = if movement.left {
            &mut left
        } else {
            &mut straight
        };
        let side = side_of(network, movement.from);
        if !list.contains(&side) {
            list.push(side);
        }
    }
    match (straight.is_empty(), left.is_empty()) {
        (false, true) => format!("From {}", straight.join(", ")),
        (true, _) => format!("From {}, turning left", left.join(", ")),
        (false, false) if left.iter().all(|side| straight.contains(side)) => {
            format!("From {}, left as well", straight.join(", "))
        }
        _ => format!(
            "From {}; left from {}",
            straight.join(", "),
            left.join(", ")
        ),
    }
}

fn junction_panel(ui: &mut Ui, game: &mut Game, junction: JunctionId) {
    let Some(session) = &game.session else { return };
    let district = std::sync::Arc::clone(&session.world.district);
    let control = session.world.plan.control(&district, junction).clone();
    let name = district.network.name(junction);
    let is_changed = session.world.plan.controls.contains_key(&junction);
    let paid = price(&district.controls[junction], &control);
    let about = match &control {
        Control::Signals(programme) if programme.runs == Runs::Fixed => {
            format!("Signals, a cycle of {} s", programme.cycle())
        }
        Control::Signals(programme) => {
            format!("Signals, at most {} s round", programme.cycle())
        }
        Control::Priority { halt: true, .. } => "Who has a stop sign waits".into(),
        Control::Priority { .. } => "Who comes from the side road gives way".into(),
        Control::RightFirst => "Whoever comes from the right goes first".into(),
    };
    let about = if is_changed {
        format!("{about} ({})", euros(paid))
    } else {
        about
    };
    let height = match &control {
        Control::Signals(programme) => {
            let near = wave::approaches(&district, &session.world.plan, junction).len();
            let near = if programme.runs == Runs::Fixed {
                27.0 * near.clamp(1, MOST_NEAR) as f32 + 60.0
            } else {
                0.0
            };
            282.0 + 44.0 * programme.phases.len() as f32 + near
        }
        _ => 244.0 + 28.0 * district.network.junctions[junction].arriving.len() as f32,
    };
    let (mut area, closed) = side_panel(ui, height, &name, &about);
    if closed {
        game.choose(Chosen::Nothing);
        return;
    }
    match &control {
        Control::Signals(programme) => signals(ui, game, &mut area, junction, programme),
        _ => signs(ui, game, &mut area, junction, &control),
    }
    area.row(6.0);
    let mut row = area.row(30.0);
    if is_changed {
        if ui.button(row.column(88.0), "As found", false) {
            game.set(junction, None);
        }
    } else {
        ui.disabled(row.column(88.0), "As found");
    }
    row.column(6.0);
    let arriving = &district.network.junctions[junction].arriving;
    let has_buses = arriving
        .iter()
        .any(|link| !district.network.lines_on(*link).is_empty());
    if let Control::Signals(programme) = &control
        && (has_buses || programme.buses)
    {
        let button = row.column(104.0);
        if button.contains(ui.pointer) {
            beside(ui, button.at.y, words::BUSES_FIRST);
        }
        if ui.button(button, "Buses first", programme.buses) {
            game.buses_first(!programme.buses);
            return;
        }
        row.column(6.0);
    }
    let walkers = game.session.as_ref();
    let has_walkers = walkers.is_some_and(|one| !one.world.demand.strolls.is_empty());
    if let Control::Signals(programme) = &control
        && (has_walkers || programme.walks_apart())
    {
        let button = row.column(128.0);
        let is_apart = programme.walks_apart();
        if button.contains(ui.pointer) {
            beside(ui, button.at.y, words::WALK_APART);
        }
        if ui.button(button, "All on foot at once", is_apart) {
            game.walk_apart(!is_apart);
        }
    }
}

fn signals(
    ui: &mut Ui,
    game: &mut Game,
    area: &mut Area,
    junction: JunctionId,
    programme: &Programme,
) {
    let Some(session) = &game.session else { return };
    let district = std::sync::Arc::clone(&session.world.district);
    let network = &district.network;
    let place = &network.junctions[junction];
    let mut row = area.row(28.0);
    let layout = game.layout();
    let mut wanted = None;
    for (one, label, width) in [
        (Layout::Facing, "Facing", 104.0),
        (Layout::LeftApart, "Left apart", 110.0),
        (Layout::OneByOne, "One by one", 106.0),
    ] {
        if ui.button(row.column(width), label, layout == Some(one)) && layout != Some(one) {
            wanted = Some(one);
        }
        row.column(6.0);
    }
    if let Some(wanted) = wanted {
        game.lay_out(wanted);
        return;
    }
    area.row(6.0);
    // The ways to run them, and what the one under the pointer or the one there is does.
    let mut row = area.row(28.0);
    let mut about = words::runs(programme.runs);
    for runs in Runs::ALL {
        let button = row.column(77.0);
        if button.contains(ui.pointer) {
            about = words::runs(runs);
        }
        let on = programme.runs == runs;
        if ui.button(button, words::name(runs), on) && !on {
            game.run_by(runs);
            return;
        }
        row.column(6.0);
    }
    let button = row.column(82.0);
    if button.contains(ui.pointer) {
        about = words::WORKED_OUT;
    }
    if ui.button(button, words::WORK_OUT, false) {
        game.work_out();
        return;
    }
    area.row(3.0);
    let mut lines = area.row(51.0);
    for line in wrapped(ui, about, 13.0, lines.size.x) {
        ui.text(lines.row(17.0), &line, 13.0, FADED, Align::Left);
    }
    area.row(5.0);
    let mut change = None;
    let world = &session.world;
    let stood = game
        .alike()
        .map(|now| &now.verdict.strain.movements[junction]);
    let least = signal::least(network, junction, &programme.greens());
    for (index, phase) in programme.phases.iter().enumerate() {
        let mut row = area.row(24.0);
        let light = (0..place.movements.len())
            .filter(|movement| phase.green & (1 << movement) != 0)
            .filter_map(|movement| world.light(*place.movements[movement].turns.first()?))
            .next();
        let mut dot = row.column(18.0);
        dot.at += Vec2::new(1.0, 7.0);
        dot.size = Vec2::splat(10.0);
        let color = match light {
            Some(Light::Green) => 0x3ddc6a,
            Some(Light::Amber) => 0xffc02e,
            _ => 0xa0382e,
        };
        ui.fill(dot, 5.0, color, 1.0);
        if ui.button(row.right(28.0), "+", false) {
            change = Some((index, 2));
        }
        ui.text(
            row.right(48.0),
            &if programme.runs == Runs::Fixed {
                format!("{} s", phase.seconds)
            } else {
                format!("≤{} s", phase.seconds)
            },
            16.0,
            PAPER,
            Align::Center,
        );
        if ui.button(row.right(28.0), "-", false) {
            change = Some((index, -2));
        }
        let color = if index == game.phase { BRASS } else { PAPER };
        let text = shortened(
            ui,
            &told(network, junction, phase.green),
            15.0,
            row.size.x - 6.0,
        );
        ui.text(row, &text, 15.0, color, Align::Left);
        let mut row = area.row(20.0);
        row.column(18.0);
        if let Some(stood) = stood {
            let sum: f64 = stood
                .iter()
                .enumerate()
                .filter(|(movement, _)| phase.green & (1 << movement) != 0)
                .map(|(_, seconds)| seconds)
                .sum();
            let text = format!("stood {:.0} min in the hour", sum / 60.0);
            ui.text(row.column(170.0), &text, 13.0, FADED, Align::Left);
        }
        if !world.demand.strolls.is_empty() && least[index] > *signal::GREEN.start() {
            let text = format!("on foot {} s to get across", least[index]);
            let color = if phase.seconds == least[index] {
                PAPER
            } else {
                FADED
            };
            ui.text(row, &text, 13.0, color, Align::Left);
        }
    }
    if let Some((phase, by)) = change {
        game.phase = phase;
        game.lengthen(phase, by);
        return;
    }
    if programme.runs == Runs::Fixed {
        clocked(ui, game, area, junction, programme);
    }
    area.row(4.0);
    let paid = price(&district.controls[junction], &Control::RightFirst);
    let row = area.row(28.0);
    if let Some(lanes) = keeps_signals(network, junction) {
        let text = format!("Signals stay: people on foot cross {lanes} lanes");
        ui.text(row, &text, 14.0, FADED, Align::Left);
        return;
    }
    let label = format!("Switch the signals off: {}", euros(paid));
    if ui.button(row, &label, false) {
        let major = main_road(network, junction);
        game.set(junction, Some(Control::Priority { major, halt: false }));
    }
}

/// What only signals have that go by the clock: when the cycle begins, and the neighbours.
fn clocked(
    ui: &mut Ui,
    game: &mut Game,
    area: &mut Area,
    junction: JunctionId,
    programme: &Programme,
) {
    let Some(session) = &game.session else { return };
    let world = &session.world;
    let district = std::sync::Arc::clone(&world.district);
    let network = &district.network;
    area.row(4.0);
    let mut row = area.row(26.0);
    let mut by = 0;
    if ui.button(row.right(28.0), ">", false) {
        by = 2;
    }
    ui.text(
        row.right(48.0),
        &format!("{} s", programme.offset),
        16.0,
        PAPER,
        Align::Center,
    );
    if ui.button(row.right(28.0), "<", false) {
        by = -2;
    }
    ui.text(row, "The cycle begins at", 15.0, PAPER, Align::Left);
    if by != 0 {
        game.shift(by);
        return;
    }
    area.row(6.0);
    let approaches = wave::approaches(&district, &world.plan, junction);
    ui.text(
        area.row(LINE),
        "Those the next signals let go",
        15.0,
        BRASS,
        Align::Left,
    );
    let mut joined = None;
    if approaches.is_empty() {
        ui.text(
            area.row(LINE),
            "No other signals are near.",
            14.0,
            FADED,
            Align::Left,
        );
    }
    let mut wave = None;
    for approach in approaches.iter().take(MOST_NEAR) {
        let mut row = area.row(27.0);
        row.size.y = 24.0;
        let road = wave::road(&district, &world.plan, approach);
        let button = row.right(62.0);
        if road.len() > 1 {
            if button.contains(ui.pointer) {
                beside(ui, button.at.y, words::WAVE);
            }
            if ui.button(button, &format!("Wave {}", road.len() + 1), false) {
                wave = Some(approach.clone());
            }
        }
        row.right(4.0);
        if ui.button(row.right(52.0), "Match", false) {
            joined = Some(approach.clone());
        }
        let side = side_of(network, approach.links[approach.links.len() - 1]);
        let far = approach.metres.round();
        let (text, color) = match approach.late(&district, &world.plan) {
            None => (format!("{side}, {far} m: another cycle"), FADED),
            Some(late) if late > 1 => (format!("{side}, {far} m: wait {late} s"), PAPER),
            Some(late) if late > -10 => (format!("{side}, {far} m: find green"), GREEN),
            Some(late) => (format!("{side}, {far} m: {} s into green", -late), PAPER),
        };
        ui.text(row, &text, 14.0, color, Align::Left);
    }
    if let Some(approach) = joined {
        game.join(&approach);
    } else if let Some(approach) = wave {
        game.wave(&approach);
    }
}

/// An explanation at the left of the side panel.
fn beside(ui: &mut Ui, top: f32, text: &str) {
    let lines = wrapped(ui, text, 14.0, 236.0);
    let height = 16.0 + 18.0 * lines.len() as f32;
    let area = Area::new(ui.size.x - RIGHT - 280.0, top, 256.0, height);
    ui.fill(area, 6.0, INK, 0.97);
    let mut rows = area.inset(8.0);
    for line in &lines {
        ui.text(rows.row(18.0), line, 14.0, PAPER, Align::Left);
    }
}

/// `text` in lines no wider than `width`.
fn wrapped(ui: &Ui, text: &str, size: f32, width: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let last = lines.len() - 1;
        let longer = format!("{} {word}", lines[last]);
        if ui.width(longer.trim_start(), size) > width {
            lines.push(word.into());
        } else {
            lines[last] = longer.trim_start().into();
        }
    }
    lines
}

fn signs(ui: &mut Ui, game: &mut Game, area: &mut Area, junction: JunctionId, control: &Control) {
    let Some(session) = &game.session else { return };
    let district = std::sync::Arc::clone(&session.world.district);
    let network = &district.network;
    let (major, halt) = match control {
        Control::Priority { major, halt } => (major.clone(), *halt),
        _ => (main_road(network, junction), false),
    };
    let is_right = *control == Control::RightFirst;
    let mut wanted = None;
    let mut row = area.row(28.0);
    if ui.button(row.column(108.0), "Right first", is_right) {
        wanted = Some(Control::RightFirst);
    }
    row.column(6.0);
    let with = |halt| Control::Priority {
        major: major.clone(),
        halt,
    };
    if ui.button(row.column(108.0), "Give way", !is_right && !halt) {
        wanted = Some(with(false));
    }
    row.column(6.0);
    if ui.button(row.column(100.0), "Stop", !is_right && halt) {
        wanted = Some(with(true));
    }
    area.row(3.0);
    let mut lines = area.row(51.0);
    for line in wrapped(ui, words::signs(control), 13.0, lines.size.x) {
        ui.text(lines.row(17.0), &line, 13.0, FADED, Align::Left);
    }
    area.row(5.0);
    for link in &network.junctions[junction].arriving {
        let mut row = area.row(28.0);
        row.size.y = 25.0;
        let is_major = major.contains(link);
        if is_right {
            ui.text(row.right(96.0), "as it comes", 14.0, FADED, Align::Right);
        } else if ui.button(
            row.right(96.0),
            if is_major { "goes first" } else { "waits" },
            is_major,
        ) {
            let mut major = major.clone();
            if !major.remove(link) {
                major.insert(*link);
            }
            wanted = Some(Control::Priority { major, halt });
        }
        let text = format!("{} {}", side_of(network, *link), road_name(network, *link));
        let text = shortened(ui, &text, 15.0, row.size.x - 6.0);
        ui.text(row, &text, 15.0, PAPER, Align::Left);
    }
    area.row(8.0);
    let mut programme = district.programme(junction, Layout::Facing, 60);
    programme.offset = 0;
    let signals = Control::Signals(programme);
    let cost = euros(price(&district.controls[junction], &signals));
    let row = area.row(28.0);
    if ui.button(row, &format!("Put up signals: {cost}"), false) {
        wanted = Some(signals);
    }
    if let Some(wanted) = wanted.filter(|wanted| wanted != control) {
        game.set(junction, Some(wanted));
    }
}

fn road_panel(ui: &mut Ui, game: &mut Game, id: LinkId) {
    let Some(session) = &game.session else { return };
    let world = &session.world;
    let district = std::sync::Arc::clone(&world.district);
    let network = &district.network;
    let link = network.link(id);
    let limit = world.plan.limit(&district, id);
    let to = network.name(link.to);
    let mut about = format!("{:.0} m, towards {to}", link.length);
    let buses = network.lines_on(id);
    if !buses.is_empty() {
        about = format!("{about}; bus {}", buses.join(", "));
    }
    let about = shortened(ui, &about, 14.0, 300.0);
    let bend = network.bends[id]
        .iter()
        .map(|bend| bend.radius)
        .min_by(f64::total_cmp)
        .filter(|radius| Kind::Lorry.round(*radius) * 3.6 < f64::from(limit));
    let high = if buses.is_empty() { 584.0 } else { 642.0 };
    let (mut area, closed) = side_panel(ui, high, &road_name(network, id), &about);
    if closed {
        game.choose(Chosen::Nothing);
        return;
    }
    if let Some(now) = &game.now {
        let strain = &now.verdict.strain;
        let (stood, longest, full) = (strain.stood[id], strain.longest[id], strain.full[id]);
        let [cars, bicycles, riders] = stood.map(|seconds| seconds / 60.0);
        let riders = if network.lines_on(id).is_empty() {
            String::new()
        } else {
            format!(", bus riders {riders:.0}")
        };
        let text = format!("Minutes stood: drivers {cars:.0}, cyclists {bicycles:.0}{riders}");
        ui.text(area.row(LINE), &text, 14.0, PAPER, Align::Left);
        let text = if full > 0.0 {
            format!(
                "The queue filled it for {} and blocked the junction",
                time(full)
            )
        } else {
            format!("The longest queue filled {:.0}% of it", longest * 100.0)
        };
        let color = if full > 0.0 { RED } else { FADED };
        ui.text(area.row(LINE), &text, 14.0, color, Align::Left);
        if let Some(speed) = strain.speed(id) {
            let speed = speed * 3.6;
            let text = format!("Driven at {speed:.0} km/h on the average, {limit} allowed");
            ui.text(area.row(LINE), &text, 14.0, PAPER, Align::Left);
            let text = strain
                .worst(id)
                .map_or("Nothing slows them much.".into(), |(cause, part)| {
                    format!("Slowed most by {} ({:.0}%)", cause.name(), part * 100.0)
                });
            ui.text(area.row(LINE), &text, 14.0, PAPER, Align::Left);
        }
        if let Some(text) = waited_for(&strain.behind[id]) {
            ui.text(area.row(LINE), &text, 14.0, PAPER, Align::Left);
        }
    }
    if let Some(radius) = bend {
        let speed = |kind: Kind| (kind.round(radius) * 3.6).min(f64::from(limit));
        let text = format!(
            "Its tightest bend: cars {:.0} km/h, lorries {:.0}",
            speed(Kind::Car),
            speed(Kind::Lorry)
        );
        ui.text(area.row(LINE), &text, 14.0, FADED, Align::Left);
    }
    area.row(8.0);
    let mut row = area.row(28.0);
    for (tab, label) in [
        (Tab::Lanes, "Lanes"),
        (Tab::Ways, "Access"),
        (Tab::Limit, "Limit"),
        (Tab::Foot, "On foot"),
    ] {
        if ui.button(row.column(56.0), label, game.tab == tab) {
            game.tab = tab;
        }
        row.column(3.0);
    }
    if game.tab == Tab::Foot {
        area.row(8.0);
        on_foot(ui, game, &mut area, id);
        return;
    }
    row.column(3.0);
    // What a change goes for: from this junction to the next, or all along.
    for (whole, label) in [(false, "Stretch"), (true, "Street")] {
        if ui.button(row.column(48.0), label, game.whole_street == whole) {
            game.whole_street = whole;
            game.choose(Chosen::Road(id));
        }
        row.column(4.0);
    }
    area.row(8.0);
    match game.tab {
        Tab::Lanes => lanes(ui, game, &mut area, id),
        Tab::Ways => ways(ui, game, &mut area, id),
        Tab::Limit => limits(ui, game, &mut area, id, limit),
        Tab::Foot => {}
    }
}

/// The places at which people cross a road, what they lose there, and what could help them.
fn on_foot(ui: &mut Ui, game: &mut Game, area: &mut Area, id: LinkId) {
    let Some(session) = &game.session else { return };
    let world = &session.world;
    let district = std::sync::Arc::clone(&world.district);
    let network = &district.network;
    let paths = &network.paths;
    let [begin, end] = paths.mouths[id];
    let here = begin.into_iter().chain(paths.on[id].iter().copied());
    let lost = |crossing: CrossingId| {
        let strain = &game.now.as_ref()?.verdict.strain;
        let [waits, round] = [&strain.crossings, &strain.shunned].map(|of| of.get(crossing));
        Some([*waits?, *round?])
    };
    let mut here: Vec<CrossingId> = here
        .chain(end)
        .filter(|crossing| !paths.crossings[*crossing].is_free)
        .collect();
    if here.is_empty() {
        let text = "Nobody crosses this road on foot.";
        ui.text(area.row(LINE), text, 14.0, FADED, Align::Left);
        return;
    }
    // As many as there is room for: those at which most is lost, in their order along the road.
    let all = |crossing: &CrossingId| lost(*crossing).map_or(0.0, |lost| lost[0][0] + lost[1][0]);
    let mut worst = here.clone();
    worst.sort_by(|a, b| all(b).total_cmp(&all(a)).then(a.cmp(b)));
    worst.truncate(MOST_CROSSINGS);
    here.retain(|crossing| worst.contains(crossing));
    let mut wanted = None;
    for crossing in here {
        let one = &paths.crossings[crossing];
        let along = one.halves.iter().find(|half| half.link == id);
        let place = match (one.junction, along) {
            (Some(junction), _) => format!("At {}", network.name(junction)),
            (None, Some(half)) => format!("After {:.0} m", half.at),
            (None, None) => "Between the junctions".into(),
        };
        let text = shortened(ui, &place, 15.0, area.size.x);
        ui.text(area.row(LINE), &text, 15.0, BRASS, Align::Left);
        let text = match lost(crossing) {
            None => String::new(),
            Some([waits, round]) => {
                let each = waits[0] / waits[1].max(1.0);
                let mut text = format!("{:.0} crossed and waited {each:.0} s each", waits[1]);
                if round[1] > 0.0 {
                    let each = round[0] / round[1];
                    text = format!("{text}; {:.0} went {each:.0} s round", round[1]);
                }
                text
            }
        };
        ui.text(area.row(LINE), &text, 14.0, FADED, Align::Left);
        let mut row = area.row(30.0);
        row.size.y = 26.0;
        let now = Help {
            guard: one.guard,
            island: one.island,
        };
        let before = &district.as_found().network.paths.crossings[crossing];
        let as_found = Help {
            guard: before.guard,
            island: before.island,
        };
        let choices = [
            (Guard::Gap, false, "Nothing", 66.0),
            (Guard::Gap, true, "Island", 56.0),
            (Guard::Zebra, false, "Zebra", 54.0),
            (Guard::Zebra, true, "Both", 48.0),
            (Guard::Button, false, "Button", 62.0),
        ];
        for (guard, island, label, wide) in choices {
            let help = Help { guard, island };
            let button = row.column(wide);
            row.column(4.0);
            let refused = helps(&district, &world.plan, one, help).err();
            let refused = refused.filter(|_| help != as_found);
            if button.contains(ui.pointer) {
                let more = match &refused {
                    Some(why) => format!("Not here: {why}."),
                    None if help == as_found => "As it was found.".into(),
                    None => format!("{}.", euros(help_price(before, help))),
                };
                beside(ui, button.at.y, &format!("{} {more}", words::help(help)));
            }
            if help == now {
                ui.button(button, label, true);
            } else if refused.is_some() {
                ui.disabled(button, label);
            } else if ui.button(button, label, false) {
                wanted = Some((crossing, help));
            }
        }
        area.row(6.0);
    }
    let text = "Roads are built at night: the hour begins again.";
    ui.text(area.row(LINE), text, 13.0, FADED, Align::Left);
    if let Some((crossing, help)) = wanted {
        game.help(crossing, Some(help));
    }
}

/// What most of the time behind others was lost by: what these waited for.
fn waited_for(behind: &[f64; Cause::COUNT]) -> Option<String> {
    let worst = Cause::ALL
        .into_iter()
        .filter(|cause| *cause != Cause::None)
        .max_by(|a, b| behind[*a as usize].total_cmp(&behind[*b as usize]))?;
    let minutes = behind[worst as usize] / 60.0;
    let whom = match worst {
        Cause::None => return None,
        Cause::Red => "those stopped by a red light",
        Cause::Left => "somebody waiting to turn left",
        Cause::Right => "somebody waiting to turn right",
        Cause::Through => "somebody waiting for a gap",
        Cause::Full => "those with no room to go on",
        Cause::Lane => "somebody in the wrong lane",
        Cause::Bicycle => "bicycles",
        Cause::Bus => "a bus at its stop",
        Cause::Foot => "people who cross on foot",
    };
    (minutes >= 1.0).then(|| format!("Lost behind {whom}: {minutes:.0} min"))
}

/// The road from kerb to kerb, who has which part of it, and what can be marked.
fn lanes(ui: &mut Ui, game: &mut Game, area: &mut Area, id: LinkId) {
    let Some(session) = &game.session else { return };
    let world = &session.world;
    let district = std::sync::Arc::clone(&world.district);
    let network = &district.network;
    let link = network.link(id);
    let stood = game.alike().map(|now| &now.verdict.strain.lanes);
    let strip = area.row(66.0);
    section(ui, strip, network, id, stood);
    let room = link.room;
    let text = format!(
        "{:.1} m from kerb to kerb, {}",
        room.wide,
        if room.is_guess {
            "guessed by the kind of road"
        } else {
            "as the map says"
        }
    );
    ui.text(area.row(LINE), &text, 14.0, FADED, Align::Left);
    let is_marked = paid(ui, game, area, id);
    let wanted = offers(ui, game, area, id, &Tool::LANES);
    settle(ui, game, area, id, is_marked, wanted);
}

/// What a road's marking took from whom, and whether there is one.
fn paid(ui: &mut Ui, game: &Game, area: &mut Area, id: LinkId) -> bool {
    let Some(session) = &game.session else {
        return false;
    };
    let network = &session.world.district.network;
    let as_found = &session.world.district.as_found().network;
    let found = as_found.link(id);
    let mut taken = greenwave_sim::section::taken(found, network.link(id));
    let back = found
        .opposite
        .map(|back| (as_found.link(back), network.link(back)));
    if let Some((_, now)) = back.filter(|(found, now)| found.for_cars() && !now.for_cars()) {
        taken.push(if now.is_open() {
            "cars lose the other direction".into()
        } else {
            "nobody goes the other way any more".into()
        });
    }
    let marked = &session.world.plan.lanes;
    let is_marked = game
        .reached(id)
        .iter()
        .any(|link| marked.contains_key(link));
    let text = match (taken.is_empty(), is_marked) {
        (false, _) => format!("Paid for: {}", taken.join("; ")),
        (true, true) => "Marked anew: the road had room for it.".into(),
        (true, false) => "The lanes are as they were found.".into(),
    };
    let color = if taken.is_empty() { FADED } else { BRASS };
    let mut lines = area.row(34.0);
    for line in wrapped(ui, &text, 14.0, lines.size.x) {
        ui.text(lines.row(17.0), &line, 14.0, color, Align::Left);
    }
    area.row(4.0);
    is_marked
}

/// A button for each of these tools that has something to do here, with its price, or why it does
/// not fit; the one that was pressed.
fn offers(ui: &mut Ui, game: &Game, area: &mut Area, id: LinkId, tools: &[Tool]) -> Option<Tool> {
    let world = &game.session.as_ref()?.world;
    let district = &world.district;
    let mut wanted = None;
    for tool in tools.iter().copied() {
        let network = &district.network;
        let has_none = tool.is_for_ways() && tool.marks(network, id).is_none();
        if has_none || (tool.is_for_buses() && network.lines_on(id).is_empty()) {
            continue;
        }
        let mut row = area.row(29.0);
        row.size.y = 26.0;
        let is_under = row.contains(ui.pointer);
        match world.plan.offer(district, tool, id, game.whole_street) {
            Ok(offer) => {
                let sign = if offer.cost < 0 { "-" } else { "" };
                let cost = euros(offer.cost.unsigned_abs() as u32);
                if is_under {
                    beside(ui, row.at.y, words::tool(tool));
                }
                if ui.button(row, &format!("{}: {sign}{cost}", tool.name()), false) {
                    wanted = Some(tool);
                }
            }
            Err(why) => {
                if is_under {
                    let text = format!("{} Here {why}.", words::tool(tool));
                    beside(ui, row.at.y, &text);
                }
                ui.disabled(row, tool.name());
            }
        }
    }
    wanted
}

/// The way back to the lanes as found, and what was pressed carried out.
fn settle(
    ui: &mut Ui,
    game: &mut Game,
    area: &mut Area,
    id: LinkId,
    is_marked: bool,
    wanted: Option<Tool>,
) {
    area.row(4.0);
    let mut row = area.row(28.0);
    let button = row.column(110.0);
    if !is_marked {
        ui.disabled(button, "As found");
    } else if ui.button(button, "As found", false) {
        game.unmark(id);
        return;
    }
    row.column(10.0);
    ui.text(row, "The hour begins again.", 13.0, FADED, Align::Left);
    if let Some(tool) = wanted {
        game.mark(tool, id);
    }
}

/// Which way a road goes, and who may come through it.
fn ways(ui: &mut Ui, game: &mut Game, area: &mut Area, id: LinkId) {
    let Some(session) = &game.session else { return };
    let world = &session.world;
    let network = &world.district.network;
    let link = network.link(id);
    let is_both = link
        .opposite
        .is_some_and(|back| network.link(back).for_cars());
    let text = if is_both {
        format!(
            "Both ways. One-way would be towards {}",
            network.name(link.to)
        )
    } else {
        format!("One-way, towards {}", network.name(link.to))
    };
    for line in wrapped(ui, &text, 14.0, area.size.x) {
        ui.text(area.row(17.0), &line, 14.0, FADED, Align::Left);
    }
    let shut = world.plan.shut.get(&id).copied();
    let is_marked = paid(ui, game, area, id);
    let wanted = offers(ui, game, area, id, &Tool::WAYS);
    settle(ui, game, area, id, is_marked, wanted);
    if wanted.is_some() {
        return;
    }
    area.row(8.0);
    ui.text(
        area.row(LINE),
        "Closed to those who only come through",
        15.0,
        BRASS,
        Align::Left,
    );
    let mut row = area.row(30.0);
    let mut wanted = None;
    let choices = [
        (None, "Open", 58.0),
        (Some(Shut::Lorries), "Lorries", 66.0),
        (Some(Shut::Motors), "Cars too", 72.0),
        (Some(Shut::All), "All", 48.0),
    ];
    for (one, label, wide) in choices {
        let button = row.column(wide);
        if button.contains(ui.pointer) {
            beside(ui, button.at.y, words::shut(one));
        }
        if ui.button(button, label, one == shut) && one != shut {
            wanted = Some(one);
        }
        row.column(4.0);
    }
    let text = shut.map_or("Whoever lives there always may.".into(), |shut| {
        format!("{} a stretch", euros(shut.cost()))
    });
    ui.text(area.row(LINE), &text, 14.0, FADED, Align::Left);
    if let Some(wanted) = wanted {
        game.shut(id, wanted);
    }
}

/// A cut through the road, those who go this way at the right: each lane as wide as it is to the
/// others, with its arrows, its metres, and the minutes stood in it.
fn section(ui: &mut Ui, area: Area, network: &Network, id: LinkId, stood: Option<&Vec<f64>>) {
    let link = network.link(id);
    let parked = link.room.parked;
    // From the left kerb to the right one: whose lane it is, its number, and its width.
    let mut parts: Vec<(Option<(LinkId, usize)>, f64)> = Vec::new();
    if let Some(back) = link.opposite {
        let other = network.link(back);
        let lanes = other.lanes.iter().enumerate();
        parts.extend(lanes.map(|(lane, one)| (Some((back, lane)), one.wide)));
    }
    for lane in (0..link.lanes.len()).rev() {
        parts.push((Some((id, lane)), link.lanes[lane].wide));
    }
    if parked > 0.5 {
        parts.push((None, parked));
    }
    let all: f64 = parts.iter().map(|(_, wide)| wide).sum();
    let scale = (f64::from(area.size.x) / all.max(0.1)).min(26.0) as f32;
    let mut row = area;
    for (lane, wide) in parts {
        let mut part = row.column(wide as f32 * scale);
        part.size.x -= 2.0;
        let mut top = part;
        top.size.y = 34.0;
        let below = |line: f32| {
            Area::new(
                part.at.x - 4.0,
                part.at.y + 35.0 + 15.0 * line,
                part.size.x + 8.0,
                15.0,
            )
        };
        let Some((of, number)) = lane else {
            ui.fill(top, 2.0, 0x39434a, 1.0);
            ui.text(top, "parked", 11.0, FADED, Align::Center);
            continue;
        };
        let road = network.link(of);
        let lane = &road.lanes[number];
        let is_mine = of == id;
        let color = match lane.of {
            Use::Bicycles => 0xa1584a,
            Use::Buses => 0x5b5a86,
            Use::Traffic => 0x5b6469,
        };
        ui.fill(top, 2.0, color, if is_mine { 1.0 } else { 0.5 });
        if lane.short.is_some() {
            // It begins only before the junction.
            let begins = Area::new(top.at.x, top.at.y + 27.0, top.size.x, 7.0);
            ui.fill(begins, 0.0, INK, 0.8);
        }
        if lane.of == Use::Traffic {
            arrows(ui, top, network.arrows(of, number), is_mine);
        }
        if wide > 1.4 {
            let color = if is_mine { PAPER } else { FADED };
            ui.text(
                below(0.0),
                &format!("{wide:.1}"),
                12.0,
                color,
                Align::Center,
            );
        }
        let minutes = stood.map(|stood| stood[network.lane(of, number)] / 60.0);
        if let Some(minutes) = minutes.filter(|minutes| *minutes >= 1.0) {
            let color = if minutes > 20.0 { RED } else { BRASS };
            let text = format!("{minutes:.0} min");
            ui.text(below(1.0), &text, 11.0, color, Align::Center);
        }
    }
}

/// The arrows on a lane: up for those who go this way, down for the others.
fn arrows(ui: &mut Ui, lane: Area, ways: Arrows, is_mine: bool) {
    let alpha = if is_mine { 0.95 } else { 0.4 };
    let middle = lane.at.x + lane.size.x / 2.0;
    let up = |from: f32, to: f32| {
        let (from, to) = if is_mine {
            (from, to)
        } else {
            (34.0 - to, 34.0 - from)
        };
        (lane.at.y + from, to - from)
    };
    let mut bar = |x: f32, wide: f32, from: f32, to: f32| {
        let (y, high) = up(from, to);
        let x = if is_mine { x } else { -x - wide };
        ui.fill(Area::new(middle + x, y, wide, high), 0.5, PAPER, alpha);
    };
    if !(ways.left || ways.through || ways.right) {
        return;
    }
    bar(-1.0, 2.0, if ways.through { 5.0 } else { 14.0 }, 26.0);
    if ways.through {
        bar(-3.0, 6.0, 6.0, 8.0);
    }
    if ways.left {
        bar(-7.0, 7.0, 13.0, 15.0);
        bar(-7.0, 2.0, 11.0, 17.0);
    }
    if ways.right {
        bar(0.0, 7.0, 13.0, 15.0);
        bar(5.0, 2.0, 11.0, 17.0);
    }
}

fn limits(ui: &mut Ui, game: &mut Game, area: &mut Area, id: LinkId, limit: u32) {
    ui.text(area.row(LINE), "Limit in km/h", 15.0, BRASS, Align::Left);
    let mut wanted = None;
    let limits = game.limits(id);
    let mut row = area.row(30.0);
    for one in &limits {
        if ui.button(row.column(38.0), &one.to_string(), *one == limit) && *one != limit {
            wanted = Some(*one);
        }
        row.column(4.0);
    }
    area.row(6.0);
    let first = limits.last().copied().unwrap_or(limit);
    let first = format!("The last is how it was found: {first} km/h.");
    ui.text(area.row(LINE), &first, 14.0, FADED, Align::Left);
    if let Some(wanted) = wanted {
        game.limit(id, wanted);
    }
}

/// Somebody on the way: how fast, how fast is allowed, and what is between the two.
fn vehicle_panel(ui: &mut Ui, game: &mut Game, trip: usize) {
    let Some(session) = &game.session else { return };
    let world = &session.world;
    let Some(me) = &world.vehicles[trip] else {
        game.choose(Chosen::Nothing);
        return;
    };
    let network = &world.district.network;
    let link = me.route[me.leg];
    let bus = world.demand.trips[trip].run.map(|run| {
        let line = &network.plain.lines[world.demand.runs[run].line];
        (line, line.stops.get(world.errands[run].next))
    });
    let name = match bus {
        Some((line, _)) => format!("Bus {}", line.name),
        None => ["A car", "A lorry", "Somebody on a bicycle"][me.kind as usize].into(),
    };
    let about = format!("on {}", road_name(network, link));
    let (speed, limit) = (me.speed * 3.6, world.plan.limit(&world.district, link));
    let most = f64::from(limit).min(me.kind.fastest() * 3.6);
    let why = if me.speed < 0.5 {
        match me.bound {
            Bound::Line => "It stands at the line.".into(),
            Bound::Stop => "It stands at a stop.".into(),
            Bound::Foot => "It lets people cross.".into(),
            Bound::Behind => "It stands behind others.".into(),
            _ => "It is about to go.".into(),
        }
    } else {
        match me.bound {
            Bound::Free => "Nothing slows it.".into(),
            Bound::Gaining => "It is getting up to speed.".into(),
            cause => format!("It is slowed by {}.", cause.name()),
        }
    };
    let begun = world.courses[trip].begun.unwrap_or(world.tick);
    let under_way = (world.tick - begun) as f64 / TICKS_PER_SECOND as f64;
    let (area, closed) = side_panel(ui, if bus.is_some() { 198.0 } else { 156.0 }, &name, &about);
    let mut area = area;
    if closed {
        game.choose(Chosen::Nothing);
        return;
    }
    let text = format!("{speed:.0} km/h; the road allows it {most:.0}");
    ui.text(area.row(LINE), &text, 15.0, PAPER, Align::Left);
    let mut bar = area.row(14.0);
    bar.size.y = 7.0;
    ui.bar(bar, (speed / most) as f32, BRASS);
    ui.text(area.row(LINE), &why, 14.0, PAPER, Align::Left);
    if let Some((_, stop)) = bus {
        let text = format!("{} people in it", world.people(me));
        ui.text(area.row(LINE), &text, 14.0, PAPER, Align::Left);
        let text = stop.map_or("No more stops here".into(), |stop| {
            format!("Next stop: {}", stop.name)
        });
        let text = shortened(ui, &text, 14.0, area.size.x);
        ui.text(area.row(LINE), &text, 14.0, FADED, Align::Left);
    }
    let text = format!("On the way for {}", time(under_way));
    ui.text(area.row(LINE), &text, 14.0, FADED, Align::Left);
}

/// What the colours of the map mean where it shows what slows people.
fn causes(ui: &mut Ui) {
    let all = [
        (Bound::Bend, "a bend"),
        (Bound::Turn, "turning"),
        (Bound::Look, "giving way"),
        (Bound::Gaining, "starting"),
        (Bound::Behind, "the queue"),
        (Bound::Line, "a red light"),
        (Bound::Stop, "a stop"),
        (Bound::Foot, "walkers"),
    ];
    // Each as wide as its words, so that all of it ends before the panel at the right.
    let wide = all.map(|(_, name)| 24.0 + ui.width(name, 13.0));
    let area = Area::new(LEFT + 24.0, 66.0, 6.0 + wide.iter().sum::<f32>(), 30.0);
    ui.panel(area);
    let mut row = area.inset(6.0);
    for ((cause, name), wide) in all.into_iter().zip(wide) {
        let mut part = row.column(wide);
        let mut dot = part.column(15.0);
        dot.at += Vec2::new(1.0, 5.0);
        dot.size = Vec2::splat(9.0);
        ui.fill(dot, 2.0, color_of(cause), 1.0);
        ui.text(part, name, 13.0, PAPER, Align::Left);
    }
}

/// What a lesson is about, and once it is passed, why that worked.
fn lesson_panel(
    ui: &mut Ui,
    game: &mut Game,
    options: &mut Options,
    lesson: &'static Lesson,
    top: f32,
) {
    let Some((number, taught)) = words::taught(lesson.id) else {
        return;
    };
    let is_passed = game.is_met();
    if is_passed {
        options.pass(lesson.id);
    }
    let text = if is_passed {
        taught.after
    } else {
        taught.before
    };
    let lines = wrapped(ui, text, 15.0, LEFT - 24.0);
    let found = match is_passed {
        true => wrapped(ui, taught.found, 14.0, LEFT - 24.0),
        false => Vec::new(),
    };
    let height = 94.0 + 19.0 * (lines.len() + found.len()) as f32;
    let panel = Area::new(12.0, top + 10.0, LEFT, height);
    ui.panel(panel);
    let mut area = panel.inset(12.0);
    let name = format!("{}. {}", number + 1, taught.name);
    ui.text(area.row(24.0), &name, 18.0, BRASS, Align::Left);
    for line in &lines {
        ui.text(area.row(19.0), line, 15.0, PAPER, Align::Left);
    }
    for line in &found {
        ui.text(area.row(19.0), line, 14.0, FADED, Align::Left);
    }
    area.row(8.0);
    let mut row = area.row(28.0);
    if !is_passed {
        let state = if options.has_passed(lesson.id) {
            "You have passed this one before."
        } else {
            "Passed when the goal is met."
        };
        ui.text(row, state, 14.0, FADED, Align::Left);
        return;
    }
    match LESSONS.get(number + 1) {
        Some(next) => {
            if ui.button(row.right(120.0), "Next lesson", true) {
                game.learn(next);
                return;
            }
        }
        None => {
            if ui.button(row.right(120.0), "To the districts", true) {
                game.leave();
                return;
            }
        }
    }
    ui.text(row, "Passed.", 16.0, GREEN, Align::Left);
}

/// What to do first, ticked off as it is done.
fn first_steps(ui: &mut Ui, game: &Game, options: &mut Options, top: f32) {
    let judged = |one: &Option<Judged>| one.is_some();
    let steps = [
        (
            "Wait until the hour as found is judged",
            judged(&game.imported),
        ),
        (
            "Click a white ring: a junction with signals",
            game.programme().is_some() || game.cost() > 0,
        ),
        ("Give more green where more people stand", game.cost() > 0),
        ("See what the same hour comes to now", judged(&game.before)),
        (
            "Match the signals along a main road",
            game.session
                .as_ref()
                .is_some_and(|session| session.world.plan.controls.len() > 1),
        ),
        ("Meet the goal", game.is_met()),
    ];
    if steps.iter().all(|(_, done)| *done) {
        options.set_hints(false);
        return;
    }
    let panel = Area::new(12.0, top + 10.0, LEFT, 42.0 + 23.0 * steps.len() as f32);
    ui.panel(panel);
    let mut area = panel.inset(10.0);
    let mut head = area.row(22.0);
    if ui.button(head.right(50.0), "Hide", false) {
        options.set_hints(false);
    }
    ui.text(head, "First steps", 16.0, BRASS, Align::Left);
    let current = steps.iter().position(|(_, done)| !done);
    for (index, (text, done)) in steps.iter().enumerate() {
        let mut row = area.row(23.0);
        let mut dot = row.column(18.0);
        dot.at += Vec2::new(1.0, 7.0);
        dot.size = Vec2::splat(9.0);
        ui.fill(dot, 4.5, if *done { GREEN } else { 0x55636a }, 1.0);
        let color = if current == Some(index) { PAPER } else { FADED };
        ui.text(row, text, 15.0, color, Align::Left);
    }
}

/// The hour is over: it can be played again.
fn over(ui: &mut Ui, game: &mut Game) {
    if !game
        .session
        .as_ref()
        .is_some_and(|session| session.world.is_over())
    {
        return;
    }
    let area = Area::new(ui.size.x / 2.0 - 190.0, ui.size.y - 104.0, 380.0, 52.0);
    ui.panel(area);
    let mut row = area.inset(10.0);
    if ui.button(row.right(130.0), "Play it again", true) {
        game.again();
    }
    ui.text(row, "The hour is over.", 17.0, PAPER, Align::Left);
}

/// The names of the larger streets, each once.
fn names(ui: &mut Ui, game: &Game) {
    let Some(session) = &game.session else { return };
    let network = &session.world.district.network;
    let size = ui.size * ui.scale;
    let mut best: BTreeMap<&str, (f64, DVec2)> = BTreeMap::new();
    let most = if game.camera.distance < 500.0 {
        Class::Street
    } else {
        Class::Tertiary
    };
    for link in network.links() {
        if link.name.is_empty() || link.class > most || !link.is_open() {
            continue;
        }
        let at = link.place(0, link.length / 2.0).0;
        let Some(seen) = game.camera.project(placed(at, 0.0).as_dvec3(), size) else {
            continue;
        };
        if seen.cmplt(Vec2::ZERO).any() || seen.cmpgt(size).any() {
            continue;
        }
        let entry = best.entry(&link.name).or_insert((0.0, at));
        if link.length > entry.0 {
            *entry = (link.length, at);
        }
    }
    let mut longest: Vec<(&str, f64, DVec2)> = best
        .into_iter()
        .map(|(name, (length, at))| (name, length, at))
        .collect();
    longest.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut taken: Vec<Area> = Vec::new();
    for (name, _, at) in longest.into_iter().take(16) {
        let Some(seen) = game.camera.project(placed(at, 0.0).as_dvec3(), size) else {
            continue;
        };
        let width = ui.width(name, 13.0) + 12.0;
        let area = Area {
            at: seen / ui.scale - Vec2::new(width / 2.0, 9.0),
            size: Vec2::new(width, 18.0),
        };
        let meets = |other: &Area| {
            (area.at - other.at).cmplt(other.size).all()
                && (other.at - area.at).cmplt(area.size).all()
        };
        if taken.iter().any(meets) {
            continue;
        }
        ui.fill(area, 4.0, INK, 0.72);
        ui.text(area, name, 13.0, PAPER, Align::Center);
        taken.push(area);
    }
}

/// A word at each of the places where a bend or a turn costs people most.
fn slow_places(ui: &mut Ui, game: &Game) {
    let (Some(session), Some(now)) = (&game.session, &game.now) else {
        return;
    };
    let network = &session.world.district.network;
    let strain = &now.verdict.strain;
    let mut places: Vec<(LinkId, Bound, f64)> = (0..network.links().len())
        .filter(|link| network.link(*link).is_open())
        .filter_map(|link| Some((link, slowed(strain, link)?)))
        .filter(|(_, cause)| matches!(cause, Bound::Bend | Bound::Turn | Bound::Look))
        .map(|(link, cause)| (link, cause, strain.held[link][cause as usize]))
        .collect();
    places.sort_by(|a, b| b.2.total_cmp(&a.2));
    let size = ui.size * ui.scale;
    for (id, cause, _) in places.into_iter().take(12) {
        let link = network.link(id);
        let bends = &network.bends[id];
        let tightest = bends.iter().min_by(|a, b| a.radius.total_cmp(&b.radius));
        let (at, text) = match (cause, tightest) {
            (Bound::Bend, Some(bend)) => {
                let speed = Kind::Car.round(bend.radius) * 3.6;
                (
                    (bend.begin + bend.end) / 2.0,
                    format!("bend: {speed:.0} km/h"),
                )
            }
            (Bound::Look, _) => (link.length - 6.0, "who goes first?".into()),
            _ => (link.length - 6.0, "turn".into()),
        };
        let at = link.place(0, at.clamp(0.0, link.length)).0;
        let Some(seen) = game.camera.project(placed(at, 0.0).as_dvec3(), size) else {
            continue;
        };
        if seen.cmplt(Vec2::ZERO).any() || seen.cmpgt(size).any() {
            continue;
        }
        let width = ui.width(&text, 13.0) + 12.0;
        let place = seen / ui.scale - Vec2::new(width / 2.0, 26.0);
        let area = Area::new(place.x, place.y, width, 18.0);
        ui.fill(area, 4.0, color_of(cause), 0.95);
        ui.text(area, &text, 13.0, INK, Align::Center);
    }
}

/// Where the map is from. The licence asks for it wherever the map shows.
fn credit(ui: &mut Ui) {
    let text = "Map data © OpenStreetMap contributors, ODbL: openstreetmap.org/copyright";
    let width = ui.width(text, 13.0) + 16.0;
    let area = Area::new(ui.size.x - width - 12.0, ui.size.y - 28.0, width, 20.0);
    ui.fill(area, 4.0, INK, 0.82);
    ui.text(area, text, 13.0, PAPER, Align::Center);
}

fn notice(ui: &mut Ui, game: &Game) {
    let text = match (&game.opening, &game.notice) {
        (Some((name, ..)), _) => format!("Reading {name}…"),
        (None, Some((text, _))) => text.clone(),
        _ => return,
    };
    // In as many lines as it takes.
    let lines = wrapped(ui, &text, 16.0, 560.0);
    let height = 20.0 + LINE * lines.len() as f32;
    let area = Area::new(
        ui.size.x / 2.0 - 300.0,
        ui.size.y - 116.0 - height,
        600.0,
        height,
    );
    ui.fill(area, 7.0, INK, 0.97);
    ui.fill(
        Area::new(area.at.x + 8.0, area.at.y + 10.0, 4.0, height - 20.0),
        2.0,
        BRASS,
        1.0,
    );
    let mut rows = area.inset(10.0);
    for line in lines {
        ui.text(rows.row(LINE), &line, 16.0, PAPER, Align::Center);
    }
}

/// A panel in the middle.
fn middle(ui: &mut Ui, width: f32, height: f32) -> Area {
    let area = Area {
        at: (ui.size - Vec2::new(width, height)) / 2.0,
        size: Vec2::new(width, height),
    };
    ui.panel(area);
    area.inset(24.0)
}

fn title(ui: &mut Ui, game: &mut Game, options: &Options) {
    let mut area = middle(ui, 1_000.0, 640.0);
    ui.text(area.row(46.0), "GREEN WAVE", 44.0, BRASS, Align::Center);
    area.row(6.0);
    for line in [
        "You are the traffic engineer of a real place. Its roads are what they are;",
        "you change how they are used, so that people lose less time on them.",
    ] {
        ui.text(area.row(LINE), line, 16.0, PAPER, Align::Center);
    }
    area.row(12.0);
    let begun = game.session.is_some();
    if (begun || game.has_save) && game.opening.is_none() {
        if ui.button(
            {
                let mut row = area.row(36.0);
                row.column(200.0);
                row.right(200.0);
                row
            },
            if begun {
                "Back to the game"
            } else {
                "Go on with the saved game"
            },
            true,
        ) {
            if begun {
                game.page = Page::Play;
            } else {
                game.resume();
            }
            return;
        }
    } else {
        area.row(36.0);
    }
    area.row(16.0);
    let mut learn = area.right(350.0);
    area.right(24.0);
    ui.text(
        learn.row(30.0),
        "Learn how traffic is run",
        17.0,
        BRASS,
        Align::Left,
    );
    learn.row(4.0);
    for (index, (lesson, taught)) in LESSONS.iter().zip(&words::LESSONS).enumerate() {
        let mut row = learn.row(30.0);
        row.size.y = 26.0;
        let label = format!("{}. {}", index + 1, taught.name);
        if ui.button(row, &label, false) {
            game.learn(lesson);
            return;
        }
        if options.has_passed(lesson.id) {
            ui.text(row.right(62.0), "passed", 14.0, GREEN, Align::Left);
        }
    }
    let mut row = area.row(30.0);
    ui.text(row.column(90.0), "The hour", 16.0, FADED, Align::Left);
    for hour in [Hour::Morning, Hour::Midday, Hour::Evening] {
        if ui.button(row.column(120.0), hour.name(), game.hour == hour) {
            game.hour = hour;
        }
        row.column(8.0);
    }
    area.row(10.0);
    for district in districts() {
        let mut row = area.row(58.0);
        row.size.y = 52.0;
        ui.fill(row, 6.0, 0x2b3439, 1.0);
        let mut inner = row.inset(8.0);
        let begin = inner.right(90.0);
        if ui.button(begin, "Begin", false) {
            game.begin(district);
            return;
        }
        ui.text(inner.row(19.0), district.name, 17.0, PAPER, Align::Left);
        ui.text(inner.row(18.0), district.about, 13.0, FADED, Align::Left);
    }
    area.row(4.0);
    let mut row = area.row(34.0);
    let open = row.column(170.0);
    if cfg!(target_arch = "wasm32") {
        if ui.button(open, "Open a map file", false) {
            game.wants_file = true;
        }
    } else {
        ui.disabled(open, "Drop a map file");
    }
    row.column(12.0);
    let about = "A few square km from openstreetmap.org, Export: .osm or .osm.pbf";
    ui.text(row, about, 14.0, FADED, Align::Left);
}

fn help(ui: &mut Ui, game: &mut Game, controls: &Controls, options: &mut Options) {
    let mut area = middle(ui, 720.0, 684.0 + LINE);
    let mut head = area.row(34.0);
    if ui.button(head.right(80.0), "Close", true) {
        game.page = Page::Play;
    }
    ui.text(
        head,
        "How to make a district flow",
        26.0,
        BRASS,
        Align::Left,
    );
    area.row(6.0);
    let key = |action| controls.name(action);
    let lines = [
        "Everybody has somewhere to go. What they lose is the time they take over the same way on empty roads.".into(),
        "After each change the whole hour is played again behind the map, with the same people on the same".into(),
        "errands. So the figures at the left differ by your change and by nothing else.".into(),
        format!(
            "The goal: {:.0}% less lost than as found, for {} at most, and neither those who drive nor those who",
            game.goal.saving * 100.0,
            euros(game.goal.budget)
        ),
        "cycle may pay for it. What you take back costs nothing. In a district it is more than any cheap single".into(),
        "measure saves there; the game tries a few behind the map when you begin.".into(),
        "White rings are junctions with signals. A longer cycle lets more through but makes everybody wait".into(),
        "longer; between two phases nobody goes for five seconds. Where few turn left, let them go together".into(),
        "with those they cross; where many do, they need a phase of their own.".into(),
        "A queue that reaches back to the last junction blocks it. Less green there can then be better.".into(),
        "Signals close together work as one: with the same cycle, begun the right time apart, those the one".into(),
        "lets go find the next one green. That suits one direction, and cars and bicycles differ in speed.".into(),
        "People on foot cross beside those who go straight on, and who turns lets them go. The slowest set how".into(),
        "short a green can be. Without a light they wait for a gap, and one in five avoids wide and fast roads.".into(),
        "Every stop costs time beyond the waiting: a car needs nine seconds to be at 50 km/h, a lorry over".into(),
        "twenty. Bends and turns are driven slowly, and all behind wait along. Ask the map what slows people.".into(),
        "A lower limit costs time on an empty road, but shortens the gaps that others need to get in.".into(),
        "Bicycles without a lane of their own ride among the cars, and cars wait for room to pass them.".into(),
        "A road is only so wide: click one and see who has which part of it. What a lane gives to some it".into(),
        "takes from others, and after a change the hour begins again, for roads are marked at night.".into(),
        "A map does not know how signals are timed: what you find is a guess, and so is who drives and walks where.".into(),
        String::new(),
        "Drag the map to move it, drag with the right button to turn it, scroll to come nearer.".into(),
        format!(
            "{}{}{}{} move, {} and {} turn. {} pauses, 1, 2 and 3 set the speed, {} plays the hour again.",
            key("north"), key("west"), key("south"), key("east"),
            key("turn_left"), key("turn_right"), key("pause"), key("again")
        ),
        format!(
            "{} goes to the next signals, {} to the next phase, {} and {} give it more or less green,",
            key("next"), key("phase"), key("longer"), key("shorter")
        ),
        format!(
            "{} and {} shift the cycle, {} puts the movements together otherwise, {} changes what the map shows.",
            key("earlier"), key("later"), key("layout"), key("queues")
        ),
        "The game saves itself.".into(),
    ];
    for line in lines {
        ui.text(area.row(LINE), &line, 15.0, PAPER, Align::Left);
    }
    area.row(12.0);
    let mut row = area.row(30.0);
    ui.text(row.column(64.0), "Sound", 15.0, FADED, Align::Left);
    for (label, volume) in [("Off", 0.0), ("Low", 0.3), ("Full", 0.6)] {
        let on = (options.volume() - volume).abs() < 0.05;
        if ui.button(row.column(54.0), label, on) {
            options.set_volume(volume);
        }
        row.column(6.0);
    }
    row.column(20.0);
    let shadows = options.shadows();
    if ui.button(row.column(110.0), "Shadows", shadows) {
        options.set_shadows(!shadows);
    }
    row.column(6.0);
    let hints = options.hints();
    if ui.button(row.column(110.0), "First steps", hints) {
        options.set_hints(!hints);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figures_read_well() {
        assert_eq!(euros(1_500), "€1,500");
        assert_eq!(euros(400), "€400");
        assert_eq!(time(83.4), "1:23");
    }
}
