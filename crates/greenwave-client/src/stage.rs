//! Pictures and timings without a window, and what `check-web.mjs` needs: the places it clicks,
//! found by pressing the same buttons here first.
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use glam::{DVec2, Vec2};
use greenwave_sim::engineer::signals;
use greenwave_sim::foot::{Guard, Help};
use greenwave_sim::lesson::{LESSONS, Lesson};
use greenwave_sim::network::LinkId;
use greenwave_sim::plan::helps;
use greenwave_sim::scenario::Bundled;
use greenwave_sim::section::Tool;
use greenwave_sim::signal::Runs;
use greenwave_sim::vehicle::Bound;
use greenwave_sim::wave;

use crate::app::scale_of;
use crate::camera::Camera;
use crate::controls::Controls;
use crate::game::{Chosen, Game, Overlay, Page, Pointer, Tab};
use crate::gpu::Gpu;
use crate::hud;
use crate::store::Options;
use crate::ui::{Item, Ui};
use crate::view::{self, View};
use crate::words;

struct Stage {
    gpu: Gpu,
    view: View,
    game: Game,
    options: Options,
    size: Vec2,
    /// Seconds, for what blinks.
    time: f64,
}

impl Stage {
    fn new(size: (u32, u32)) -> Result<Self, String> {
        let mut gpu = Gpu::offscreen(size)?;
        let view = View::new(&mut gpu.world, &crate::kit::read()?)?;
        let mut game = Game::default();
        // The same page whoever draws it.
        game.has_save = false;
        Ok(Self {
            gpu,
            view,
            game,
            options: Options::fresh(),
            size: Vec2::new(size.0 as f32, size.1 as f32),
            time: 0.0,
        })
    }

    fn begin(&mut self, id: &str) -> Result<(), String> {
        let district = Bundled::find(id).ok_or("no such district")?;
        self.game.begin(district);
        Ok(())
    }

    fn draw(&mut self) -> Result<(), String> {
        let items = self.hud(Vec2::splat(-1.0), false).items;
        self.game.camera.settle(10.0);
        let marks = self.game.marks();
        if let Some(session) = &self.game.session {
            let sim = &session.world;
            if self.game.replaced {
                self.view.show(&mut self.gpu.world, &sim.district);
            }
            let camera = &self.game.camera;
            self.view.update(
                &mut self.gpu.world,
                sim,
                camera,
                self.time,
                self.game.share(),
                |trip| self.game.place(trip),
            );
            self.view
                .mark(&mut self.gpu.world, &sim.district.network, marks);
        }
        self.game.replaced = false;
        let mut scene = view::scene(&self.game.camera, self.options.shadows());
        self.gpu.render(&mut scene, &items)
    }

    /// A frame of the panels, with the pointer somewhere.
    fn hud(&mut self, pointer: Vec2, click: bool) -> Drawn {
        let scale = scale_of(self.size, self.size.y / 720.0);
        let mut ui = Ui::new(self.size, scale, pointer, click);
        hud::draw(
            &mut ui,
            &mut self.game,
            &Controls::default(),
            &mut self.options,
        );
        if click {
            let pointer = Pointer {
                at: pointer,
                click: ui.clicked,
                ..Pointer::default()
            };
            self.game.point(&pointer, self.size, ui.covered);
        }
        Drawn {
            items: ui.items,
            buttons: ui.buttons,
        }
    }

    /// Presses the button `label`, with a price behind it or not, the `nth` of that name, and
    /// tells where it is.
    fn press(&mut self, label: &str, nth: usize) -> Result<[f32; 2], String> {
        let drawn = self.hud(Vec2::splat(-1.0), false);
        let at = drawn
            .buttons
            .iter()
            .filter(|(name, _)| name == label || name.starts_with(&format!("{label}: ")))
            .nth(nth)
            .ok_or_else(|| format!("no button {label}"))?
            .1;
        self.hud(at, true);
        Ok(at.to_array())
    }

    fn save(&self, path: &Path) -> Result<(), String> {
        let pixels = self.gpu.read_frame()?;
        let file = std::fs::File::create(path).map_err(|error| error.to_string())?;
        let (width, height) = self.gpu.size();
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&pixels))
            .map_err(|error| error.to_string())
    }

    fn look(&mut self, at: DVec2, distance: f64, yaw: f64, pitch: f64) {
        let reach = self.game.camera.reach;
        self.game.camera = Camera::over(DVec2::new(at.x, -at.y), distance);
        self.game.camera.reach = reach;
        self.game.camera.yaw = yaw;
        self.game.camera.pitch = pitch;
    }

    /// Lets the hour go on for so many ticks.
    fn run(&mut self, ticks: u64) {
        if let Some(session) = &mut self.game.session {
            for _ in 0..ticks {
                session.world.tick();
            }
        }
    }

    /// Somebody near `at` whom a turn slows.
    fn who_turns(&self, at: DVec2) -> Option<usize> {
        let world = &self.game.session.as_ref()?.world;
        let mut all = world.vehicles.iter().flatten();
        all.find(|one| {
            one.speed > 1.0
                && matches!(one.bound, Bound::Turn | Bound::Bend)
                && world.position(one).0.distance(at) < 60.0
        })
        .map(|one| one.trip)
    }

    /// The signals where most time is stood.
    fn worst_signals(&self) -> Option<usize> {
        let session = self.game.session.as_ref()?;
        let world = &session.world;
        let strain = &self.game.now.as_ref()?.verdict.strain;
        let stood = |junction: usize| strain.movements[junction].iter().sum::<f64>();
        signals(&world.district, &world.plan)
            .into_iter()
            .map(|(junction, _)| junction)
            .max_by(|a, b| stood(*a).total_cmp(&stood(*b)))
    }

    /// The roads where `tool` fits, the longest first, each with its middle.
    fn roads(&self, tool: Tool) -> Vec<(LinkId, DVec2)> {
        let Some(session) = &self.game.session else {
            return Vec::new();
        };
        let world = &session.world;
        let network = &world.district.network;
        let mut all: Vec<LinkId> = (0..network.links().len())
            .filter(|link| {
                let offer = world.plan.offer(&world.district, tool, *link, false);
                offer.is_ok()
            })
            .collect();
        let long = |link: &LinkId| network.link(*link).length;
        all.sort_by(|a, b| long(b).total_cmp(&long(a)));
        let middle = |link: LinkId| {
            let road = network.link(link);
            let lane = road.full_lanes().next()?;
            Some((link, road.place(lane, road.length / 2.0).0))
        };
        all.into_iter().filter_map(middle).collect()
    }

    /// Clicks a road in clear sight where `tool` fits, and tells where.
    fn click_road(&mut self, tool: Tool) -> Result<(Vec2, LinkId), String> {
        for (link, at) in self.roads(tool) {
            let at = view::placed(at, 0.0).as_dvec3();
            let Some(seen) = self.game.camera.project(at, self.size) else {
                continue;
            };
            let clear = Vec2::new(380.0, 90.0) * self.size.y / 720.0;
            let far = Vec2::new(880.0, 640.0) * self.size.y / 720.0;
            if seen.cmplt(clear).any() || seen.cmpgt(far).any() {
                continue;
            }
            self.hud(seen, true);
            if self.game.chosen == Chosen::Road(link) {
                return Ok((seen, link));
            }
        }
        Err(format!("no road in sight for {}", tool.name()))
    }

    fn stage(&mut self, name: &str) -> Result<(), String> {
        self.game.page = Page::Play;
        self.game.tab = Tab::Lanes;
        match name {
            "title" => {
                self.game.session = None;
                self.game.page = Page::Title;
            }
            "eberstadt" | "kolde-ring" | "hammer-strasse" => {
                self.begin(name)?;
                self.game.camera.wanted.1 = 1_700.0;
                self.run(2_400);
            }
            "street" | "near" | "slip" => {
                self.begin(if name == "slip" {
                    "eberstadt"
                } else {
                    "hammer-strasse"
                })?;
                self.game.finish_trials();
                self.run(2_400);
                let worst = self.worst_signals().ok_or("no signals")?;
                self.game.choose(Chosen::Nothing);
                self.look(self.at(worst), 230.0, 0.7, 0.8);
                if name == "near" {
                    self.run(6);
                    self.look(self.at(worst), 62.0, 0.7, 0.62);
                }
            }
            "bus" => {
                self.begin("hammer-strasse")?;
                self.game.finish_trials();
                self.run(2_000);
                // The next that stands at a stop with somebody behind it.
                for _ in 0..1_200 {
                    self.run(1);
                    let world = &self.game.session.as_ref().ok_or("no session")?.world;
                    let mut buses = world.vehicles.iter().flatten();
                    let found = buses.find(|me| {
                        let mut others = world.vehicles.iter().flatten();
                        world.calls_here(me)
                            && others.any(|other| world.before(other.trip) == Some(me.trip))
                    });
                    if let Some((trip, at)) = found.map(|me| (me.trip, world.position(me).0)) {
                        self.game.choose(Chosen::Vehicle(trip));
                        self.look(at, 95.0, 0.6, 0.65);
                        return Ok(());
                    }
                }
                return Err("no bus stops".into());
            }
            "bus-lane" => {
                self.begin("eberstadt")?;
                self.game.finish_trials();
                self.run(2_400);
                let session = self.game.session.as_ref().ok_or("no session")?;
                let links = session.world.district.network.links();
                let link = (0..links.len())
                    .filter(|link| links[*link].bus_lanes().next().is_some())
                    .max_by(|a, b| links[*a].length.total_cmp(&links[*b].length))
                    .ok_or("no bus lane")?;
                let at = links[link].place(0, links[link].length / 2.0).0;
                self.game.choose(Chosen::Road(link));
                self.look(at, 140.0, 0.4, 0.8);
            }
            "junction" | "changed" | "losses" | "slow" | "close" | "vehicle" | "road" => {
                self.begin("kolde-ring")?;
                self.game.finish_trials();
                self.run(2_400);
                let worst = self.worst_signals().ok_or("no signals")?;
                let at = self.at(worst);
                self.game.choose(Chosen::Junction(worst));
                self.look(at, 420.0, 0.3, 0.95);
                match name {
                    "changed" => {
                        self.game.lengthen(0, 10);
                        self.game.finish_trials();
                    }
                    "losses" => {
                        self.game.choose(Chosen::Nothing);
                        self.game.overlay = Overlay::Losses;
                        self.look(at, 1_800.0, 0.0, 1.2);
                    }
                    "slow" => {
                        self.game.choose(Chosen::Nothing);
                        self.game.overlay = Overlay::Slow;
                        self.look(at, 900.0, 0.0, 1.2);
                    }
                    "vehicle" => {
                        self.look(at, 110.0, 0.5, 0.6);
                        // Whoever is the next to turn there.
                        for _ in 0..600 {
                            self.run(1);
                            if let Some(trip) = self.who_turns(at) {
                                self.game.choose(Chosen::Vehicle(trip));
                                return Ok(());
                            }
                        }
                        return Err("nobody turns".into());
                    }
                    "close" => self.look(at, 110.0, 0.5, 0.6),
                    "road" => {
                        let session = self.game.session.as_ref().ok_or("no session")?;
                        let network = &session.world.district.network;
                        let link = network.junctions[worst].arriving[0];
                        self.game.choose(Chosen::Road(link));
                    }
                    _ => {}
                }
            }
            "lanes" | "cycle-lanes" => {
                let (district, tool) = if name == "lanes" {
                    ("hammer-strasse", Tool::ShortLeft)
                } else {
                    ("eberstadt", Tool::CycleForCars)
                };
                self.begin(district)?;
                self.game.finish_trials();
                let (link, _) = *self.roads(tool).first().ok_or("no road for it")?;
                self.game.choose(Chosen::Road(link));
                self.press(tool.name(), 0)?;
                self.game.finish_trials();
                self.run(2_400);
                let session = self.game.session.as_ref().ok_or("no session")?;
                let road = session.world.district.network.link(link);
                let at = road.place(0, road.length - 30.0).0;
                self.look(at, 130.0, 0.3, 0.8);
            }
            "actuated" => {
                self.stage("junction")?;
                self.press(words::name(Runs::Answers), 0)?;
                self.game.finish_trials();
                self.run(240);
            }
            "wave" => {
                self.begin("hammer-strasse")?;
                self.game.finish_trials();
                let (district, plan) = {
                    let session = self.game.session.as_ref().ok_or("no session")?;
                    let world = &session.world;
                    (Arc::clone(&world.district), world.plan.clone())
                };
                // The longest road of signals there is.
                let longest = signals(&district, &plan)
                    .into_iter()
                    .flat_map(|(junction, _)| wave::approaches(&district, &plan, junction))
                    .max_by_key(|approach| wave::road(&district, &plan, approach).len())
                    .ok_or("no neighbours")?;
                self.game.choose(Chosen::Junction(longest.to));
                self.game.wave(&longest);
                self.game.finish_trials();
                self.run(2_400);
                self.look(self.at(longest.to), 900.0, 0.0, 1.0);
            }
            "lesson" => {
                self.game.learn(&LESSONS[0]);
                self.game.finish_trials();
                self.run(600);
            }
            "lesson-passed" => {
                learnt(self)?;
                self.run(600);
            }
            "lesson-wave" => {
                let lesson = Lesson::find("wave").ok_or("no such lesson")?;
                self.game.learn(lesson);
                self.game.finish_trials();
                self.game.choose(Chosen::Junction(3));
                self.run(600);
            }
            "lesson-turn" => {
                self.game
                    .learn(Lesson::find("turn").ok_or("no such lesson")?);
                self.game.finish_trials();
                let (link, _) = *self
                    .roads(Tool::ShortLeft)
                    .first()
                    .ok_or("no road for it")?;
                self.game.choose(Chosen::Road(link));
                self.press(Tool::ShortLeft.name(), 0)?;
                self.game.finish_trials();
                self.run(900);
            }
            "lesson-cycle" => {
                self.game
                    .learn(Lesson::find("cycle").ok_or("no such lesson")?);
                self.game.finish_trials();
                let (link, _) = *self
                    .roads(Tool::CycleForCars)
                    .first()
                    .ok_or("no road for it")?;
                self.game.choose(Chosen::Road(link));
                self.run(900);
            }
            "lesson-bus" => {
                self.game
                    .learn(Lesson::find("bus").ok_or("no such lesson")?);
                self.game.finish_trials();
                self.game.choose(Chosen::Junction(0));
                self.press("Buses first", 0)?;
                self.game.finish_trials();
                self.run(900);
            }
            "lesson-lane" => {
                self.game
                    .learn(Lesson::find("lane").ok_or("no such lesson")?);
                self.game.finish_trials();
                let session = self.game.session.as_ref().ok_or("no lesson")?;
                let links = session.world.district.network.links();
                let road = links.iter().position(|link| (link.from, link.to) == (1, 2));
                self.game.choose(Chosen::Road(road.ok_or("no such road")?));
                self.press(Tool::BusForCars.name(), 0)?;
                self.game.finish_trials();
                self.run(900);
            }
            "lesson-shut" => {
                self.game
                    .learn(Lesson::find("shut").ok_or("no such lesson")?);
                self.game.finish_trials();
                self.game.tab = Tab::Ways;
                let session = self.game.session.as_ref().ok_or("no lesson")?;
                let links = session.world.district.network.links();
                let street = links.iter().position(|link| (link.from, link.to) == (5, 6));
                self.game
                    .choose(Chosen::Road(street.ok_or("no such street")?));
                self.press("Cars too", 0)?;
                self.game.finish_trials();
                self.run(900);
            }
            // The crossing between two junctions at which people wait longest gets an island where
            // there is room for one, and a button where there is not.
            "island" | "button" => {
                self.begin("hammer-strasse")?;
                self.game.finish_trials();
                self.run(2_400);
                let (guard, island) = match name {
                    "island" => (Guard::Gap, true),
                    _ => (Guard::Button, false),
                };
                let help = Help { guard, island };
                let session = self.game.session.as_ref().ok_or("no session")?;
                let now = self.game.now.as_ref().ok_or("no verdict")?;
                let (world, waits) = (&session.world, &now.verdict.strain.crossings);
                let crossings = &world.district.network.paths.crossings;
                let (id, one) = (crossings.iter().enumerate())
                    .filter(|(_, one)| one.junction.is_none() && !one.island)
                    .filter(|(_, one)| one.guard == Guard::Gap)
                    .filter(|(_, one)| helps(&world.district, &world.plan, one, help).is_ok())
                    .max_by(|a, b| waits[a.0][0].total_cmp(&waits[b.0][0]))
                    .ok_or("no crossing for it")?;
                let half = &one.halves[0];
                let at = world.district.network.link(half.link).place(0, half.at).0;
                self.game.choose(Chosen::Road(half.link));
                self.game.tab = Tab::Foot;
                self.game.help(id, Some(help));
                self.game.finish_trials();
                self.run(2_400);
                self.look(at, 60.0, 0.5, 0.7);
            }
            "walk-apart" => {
                self.stage("junction")?;
                self.press("All on foot at once", 0)?;
                self.game.finish_trials();
                self.run(1_200);
                let worst = self.worst_signals().ok_or("no signals")?;
                self.look(self.at(worst), 90.0, 0.5, 0.8);
            }
            "ways" => {
                self.begin("hammer-strasse")?;
                self.game.finish_trials();
                self.game.tab = Tab::Ways;
                // The longest street that can spare a direction.
                let mut roads = self.roads(Tool::OneWayBicycles).into_iter();
                let at = loop {
                    let (link, at) = roads.next().ok_or("no road for it")?;
                    self.game.choose(Chosen::Road(link));
                    self.press(Tool::OneWayBicycles.name(), 0)?;
                    if self.game.cost() > 0 {
                        break at;
                    }
                };
                self.game.finish_trials();
                self.run(2_400);
                self.look(at, 260.0, 0.3, 0.9);
            }
            "help" => {
                self.begin("hammer-strasse")?;
                self.game.page = Page::Help;
            }
            _ => return Err(format!("no picture {name}")),
        }
        Ok(())
    }

    fn at(&self, junction: usize) -> DVec2 {
        let session = self.game.session.as_ref();
        session.map_or(DVec2::ZERO, |session| {
            session.world.district.network.junctions[junction].at
        })
    }
}

struct Drawn {
    items: Vec<Item>,
    buttons: Vec<(String, Vec2)>,
}

const PICTURES: [&str; 33] = [
    "bus",
    "bus-lane",
    "title",
    "lesson",
    "lesson-passed",
    "lesson-wave",
    "lesson-turn",
    "lesson-cycle",
    "lesson-shut",
    "lesson-bus",
    "lesson-lane",
    "hammer-strasse",
    "kolde-ring",
    "eberstadt",
    "street",
    "near",
    "slip",
    "junction",
    "changed",
    "actuated",
    "wave",
    "losses",
    "slow",
    "close",
    "vehicle",
    "road",
    "lanes",
    "cycle-lanes",
    "ways",
    "island",
    "button",
    "walk-apart",
    "help",
];

/// Plays the first lesson to its end, the way it asks for: more green for the busy road until the
/// goal is met. Tells what it clicked.
fn learnt(stage: &mut Stage) -> Result<serde_json::Value, String> {
    let lesson = stage
        .game
        .lesson()
        .map_or(LESSONS[0].id, |lesson| lesson.id);
    if stage.game.lesson().is_none() {
        stage.game.learn(&LESSONS[0]);
    }
    stage.game.finish_trials();
    stage.game.camera.settle(10.0);
    let signals = stage
        .game
        .seen(0, stage.size)
        .ok_or("no signals in sight")?;
    stage.hud(signals, true);
    let mut presses = 0;
    let mut longer = [0.0; 2];
    while !stage.game.is_met() {
        if presses == 15 {
            return Err("the first lesson cannot be passed".into());
        }
        longer = stage.press("+", 0)?;
        presses += 1;
        stage.game.finish_trials();
    }
    Ok(serde_json::json!({
        "id": lesson,
        "signals": signals.to_array(),
        "longer": longer,
        "presses": presses,
        "lost": lost(stage),
    }))
}

/// Plays the lesson of the short lane for turning left to its end, from the title page and back to
/// it. Tells what it clicked.
fn turned(stage: &mut Stage) -> Result<serde_json::Value, String> {
    let (number, taught) = words::taught("turn").ok_or("no such lesson")?;
    let learn = stage.press(&format!("{}. {}", number + 1, taught.name), 0)?;
    stage.game.finish_trials();
    stage.game.camera.settle(10.0);
    let tool = Tool::ShortLeft;
    let (road, _) = stage.click_road(tool)?;
    let mark = stage.press(tool.name(), 0)?;
    stage.game.finish_trials();
    if !stage.game.is_met() {
        return Err("the lane for turning left does not pass its lesson".into());
    }
    Ok(serde_json::json!({
        "id": taught.id,
        "learn": learn,
        "road": road.to_array(),
        "mark": mark,
        "lost": lost(stage),
        "menu": stage.press("Menu", 0)?,
    }))
}

/// What each loses with the plan as it is.
fn lost(stage: &Stage) -> f64 {
    let now = stage.game.now.as_ref();
    now.map_or(0.0, |now| now.verdict.report.all().lost())
}

/// Where `scripts/check-web.mjs` clicks in a frame of 1280 by 720, one after the other: play the
/// first lesson to its end and that of the turning lane, begin the first district, choose signals,
/// give their first phase more green, take the change back, let them answer to who comes, and take that back too; then mark a lane on a road and take it back.
/// With them the figures the game shows then, which the page has to show as well.
fn clicks() -> Result<serde_json::Value, String> {
    let mut stage = Stage::new((1280, 720))?;
    // A lesson first, from the title page to the next lesson and back.
    let first = format!("1. {}", words::LESSONS[0].name);
    let learn = stage.press(&first, 0)?;
    let mut lesson = learnt(&mut stage)?;
    lesson["learn"] = serde_json::json!(learn);
    lesson["next"] = serde_json::json!(stage.press("Next lesson", 0)?);
    lesson["menu"] = serde_json::json!(stage.press("Menu", 0)?);
    let turning = turned(&mut stage)?;
    let begin = stage.press("Begin", 0)?;
    stage.game.finish_trials();
    let imported = lost(&stage);
    stage.game.camera.settle(10.0);
    let session = stage.game.session.as_ref().ok_or("nothing began")?;
    let all = signals(&session.world.district, &session.world.plan);
    // Clear of the panels, and far from its neighbours.
    let seen: Vec<Vec2> = all
        .iter()
        .filter_map(|(junction, _)| stage.game.seen(*junction, stage.size))
        .collect();
    let apart = |at: Vec2| {
        let others = seen.iter().filter(|other| **other != at);
        others
            .map(|other| other.distance(at))
            .fold(f32::MAX, f32::min)
    };
    let clear = seen
        .iter()
        .copied()
        .filter(|at| (380.0..880.0).contains(&at.x) && (90.0..640.0).contains(&at.y))
        .max_by(|a, b| apart(*a).total_cmp(&apart(*b)))
        .ok_or("no signals in sight")?;
    stage.hud(clear, true);
    if stage.game.programme().is_none() {
        return Err("the click chose no signals".into());
    }
    let longer = stage.press("+", 0)?;
    for _ in 0..4 {
        stage.press("+", 0)?;
    }
    stage.game.finish_trials();
    let changed = lost(&stage);
    let cost = stage.game.cost();
    let found = stage.press("As found", 0)?;
    let answers = stage.press(words::name(Runs::Answers), 0)?;
    stage.game.finish_trials();
    let (answered, answers_cost) = (lost(&stage), stage.game.cost());
    let found_again = stage.press("As found", 0)?;
    // A road's lanes, and as they were found again.
    let tool = Tool::ShortLeft;
    let (road, _) = stage.click_road(tool)?;
    let mark = stage.press(tool.name(), 0)?;
    stage.game.finish_trials();
    let (marked, marked_cost) = (lost(&stage), stage.game.cost());
    let unmark = stage.press("As found", 0)?;
    let menu = stage.press("Menu", 0)?;
    Ok(serde_json::json!({
        "road": road.to_array(),
        "mark": mark,
        "marked": marked,
        "markedCost": marked_cost,
        "unmark": unmark,
        "lesson": lesson,
        "turning": turning,
        "begin": begin,
        "signals": clear.to_array(),
        "longer": longer,
        "presses": 5,
        "found": found,
        "menu": menu,
        "imported": imported,
        "changed": changed,
        "cost": cost,
        "answers": answers,
        "answered": answered,
        "answersCost": answers_cost,
        "foundAgain": found_again,
    }))
}

/// Writes the pictures into `directory`, or only those `only` names, with commas between, and
/// `clicks.json`.
///
/// # Errors
///
/// If there is no adapter or a file cannot be written.
pub fn pictures(directory: &Path, size: (u32, u32), only: Option<&str>) -> Result<(), String> {
    std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    std::fs::write(directory.join("clicks.json"), clicks()?.to_string())
        .map_err(|error| error.to_string())?;
    let mut stage = Stage::new(size)?;
    for name in PICTURES {
        if only.is_some_and(|only| only.split(',').all(|only| only != name)) {
            continue;
        }
        stage.stage(name)?;
        stage.draw()?;
        let path = directory.join(format!("{name}.png"));
        stage.save(&path)?;
        println!("{}", path.display());
    }
    Ok(())
}

/// Times `count` frames over a district in its busiest minutes.
///
/// # Errors
///
/// If there is no adapter.
pub fn frames(count: u64, size: (u32, u32)) -> Result<(), String> {
    let begun = Instant::now();
    let mut stage = Stage::new(size)?;
    stage.begin("kolde-ring")?;
    println!("opened in {:.2} s", begun.elapsed().as_secs_f64());
    let begun = Instant::now();
    stage.game.finish_trials();
    println!("the hour tried in {:.2} s", begun.elapsed().as_secs_f64());
    stage.run(2_400);
    stage.draw()?;
    let mut spent = [0.0; 2];
    for _ in 0..count.max(1) {
        let begun = Instant::now();
        stage.game.pass(1.0 / 60.0);
        spent[0] += begun.elapsed().as_secs_f64();
        stage.draw()?;
        spent[1] += begun.elapsed().as_secs_f64();
    }
    let [update, all] = spent.map(|seconds| seconds * 1000.0 / count.max(1) as f64);
    println!("{count} frames, {all:.1} ms each, {update:.2} ms of it the traffic");
    Ok(())
}
