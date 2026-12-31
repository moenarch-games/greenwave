//! The game as the player holds it: the hour that is shown, what is chosen, and the same hour
//! played again behind it whenever the plan changes, which tells what the change was worth.

use std::collections::VecDeque;
use std::sync::Arc;

use glam::{DVec2, DVec3, Vec2};
use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::engineer::yardsticks;
use greenwave_sim::foot::{CrossingId, Help};
use greenwave_sim::import;
use greenwave_sim::lesson::Lesson;
use greenwave_sim::measure::Strain;
use greenwave_sim::network::{Control, JunctionId, LinkId};
use greenwave_sim::plan::{Command, District, LIMITS, Plan, Shut};
use greenwave_sim::replay::{Session, Whereabouts};
use greenwave_sim::scenario::{Bundled, DISTRICTS, GOAL, Goal, Standing};
use greenwave_sim::section::Tool;
use greenwave_sim::signal::{Layout, Programme, Runs};
use greenwave_sim::trial::{Trial, Verdict};
use greenwave_sim::vehicle::{Bound, TICKS_PER_SECOND};
use greenwave_sim::wave::{self, Approach};

use crate::camera::Camera;
use crate::controls::Controls;
use crate::store;
use crate::view::{Marks, extent, placed};

/// Seconds of the hour that pass in one, by the speed chosen.
pub const SPEEDS: [f64; 4] = [0.0, 1.0, 6.0, 30.0];
/// Pixels around a junction's middle that choose it.
const NEAR: f32 = 20.0;
/// The part of a frame the trial behind the picture may take, and at least so many seconds.
const TRIAL_SHARE: f64 = 0.4;
const TRIAL_LEAST: f64 = 0.007;
/// Seconds between two savings.
const SAVES: f64 = 30.0;

/// What the pointer did since the last frame, in frame pixels.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pointer {
    pub at: Vec2,
    pub drag: Vec2,
    pub swing: Vec2,
    pub wheel: f32,
    pub click: bool,
    pub back: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Title,
    Play,
    Help,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen {
    Nothing,
    Junction(JunctionId),
    Road(LinkId),
    /// Somebody on the way, by the number of the trip.
    Vehicle(usize),
}

/// What a road's panel shows below what happened there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Lanes,
    /// Which way it goes, and to whom it is closed.
    Ways,
    Limit,
    /// How people get over it.
    Foot,
}

/// What is laid over the roads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlay {
    /// Where people stand now.
    Queues,
    /// Where most time was stood in the hour as last judged.
    Losses,
    /// What kept people from driving as fast as is allowed, in the hour as last judged.
    Slow,
    Nothing,
}

impl Overlay {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Queues => "Queues now",
            Self::Losses => "Time stood in the hour",
            Self::Slow => "What slows people",
            Self::Nothing => "Roads alone",
        }
    }
}

/// A plan and what the hour came to with it.
#[derive(Clone, Debug)]
pub struct Judged {
    pub plan: Plan,
    pub cost: u32,
    pub verdict: Verdict,
}

pub struct Game {
    pub page: Page,
    /// The hour the title page offers.
    pub hour: Hour,
    pub session: Option<Session>,
    /// What is asked for there, once it is known: a lesson has its goal, a district's follows
    /// from what single measures save there.
    pub goal: Goal,
    pub has_goal: bool,
    /// The single measures still to be tried for that, whether one is on trial, and the most one
    /// has saved: one that is cheap, and any.
    yardsticks: VecDeque<Plan>,
    measures: bool,
    pub measured: [f64; 2],
    pub camera: Camera,
    pub speed: usize,
    pub chosen: Chosen,
    /// The phase the keys change.
    pub phase: usize,
    /// Whether a change to a road goes for its whole street, not for the one stretch alone.
    pub whole_street: bool,
    pub tab: Tab,
    pub overlay: Overlay,
    /// The hour as imported, with the plan before the last change, and with the plan as it is.
    pub imported: Option<Judged>,
    pub before: Option<Judged>,
    pub now: Option<Judged>,
    trial: Option<Trial>,
    /// Plans that are to be tried after the one under way.
    pending: VecDeque<Plan>,
    /// A sentence for the player and the seconds it stays.
    pub notice: Option<(String, f64)>,
    pub sounds: Vec<&'static str>,
    /// The district is another one than was drawn.
    pub replaced: bool,
    /// The player asked to open a file.
    pub wants_file: bool,
    /// A file that is about to be read, and the frames until then: reading takes a moment in which
    /// nothing moves, and the player is told before.
    pub opening: Option<(String, Vec<u8>, u8)>,
    owed: f64,
    /// The tick the hour on show goes on to at once, after lanes were marked and it began again.
    catches_up: u64,
    last_places: Vec<Option<(DVec2, DVec2)>>,
    since_saved: f64,
    since_marked: f64,
    marks: Marks,
    pub has_save: bool,
}

impl Default for Game {
    fn default() -> Self {
        Self {
            page: Page::Title,
            hour: Hour::Morning,
            session: None,
            goal: GOAL,
            has_goal: false,
            yardsticks: VecDeque::new(),
            measures: false,
            measured: [0.0; 2],
            camera: Camera::over(DVec2::ZERO, 900.0),
            speed: 2,
            chosen: Chosen::Nothing,
            phase: 0,
            whole_street: false,
            tab: Tab::Lanes,
            overlay: Overlay::Queues,
            imported: None,
            before: None,
            now: None,
            trial: None,
            pending: VecDeque::new(),
            notice: None,
            sounds: Vec::new(),
            replaced: false,
            wants_file: false,
            opening: None,
            owed: 0.0,
            catches_up: 0,
            last_places: Vec::new(),
            since_saved: 0.0,
            since_marked: f64::MAX,
            marks: Marks::default(),
            has_save: store::saved_game().is_some(),
        }
    }
}

impl Game {
    pub fn say(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), 7.0));
    }

    // Beginning.

    /// Begins the hour chosen in one of the game's districts.
    pub fn begin(&mut self, bundled: &Bundled) {
        let district = bundled.open();
        let demand = bundled.demand(&district, self.hour, 1);
        let place = Whereabouts::Bundled(bundled.id.into());
        self.take_up(Session::of(place, district, demand, Plan::default()));
    }

    /// Begins a lesson.
    pub fn learn(&mut self, lesson: &Lesson) {
        let district = lesson.open();
        let demand = lesson.demand(&district, 1);
        let place = Whereabouts::Lesson(lesson.id.into());
        self.take_up(Session::of(place, district, demand, Plan::default()));
    }

    /// The lesson being played.
    #[must_use]
    pub fn lesson(&self) -> Option<&'static Lesson> {
        match &self.session.as_ref()?.place {
            Whereabouts::Lesson(id) => Lesson::find(id),
            _ => None,
        }
    }

    /// Begins the hour chosen in a district of the player's own.
    pub fn open_file(&mut self, name: &str, bytes: &[u8]) {
        let short = name.rsplit(['/', '\\']).next().unwrap_or(name);
        let short = short.split(".osm").next().unwrap_or(short);
        match import::read(short, bytes) {
            Ok(plain) => {
                let place = Whereabouts::Own(Box::new(plain.clone()));
                let district = Arc::new(District::new(plain));
                let demand = Arc::new(Demand::new(&district, self.hour, 1, 1.0));
                if demand.trips.is_empty() {
                    self.refuse("Nobody has anywhere to go here: the file has no road that leads out and no houses.");
                    return;
                }
                self.take_up(Session::of(place, district, demand, Plan::default()));
            }
            Err(why) => self.refuse(&why),
        }
    }

    /// A file came in, or did not.
    pub fn arrive(&mut self, name: &str, read: Result<Vec<u8>, String>) {
        match read {
            Ok(bytes) => self.opening = Some((name.into(), bytes, 3)),
            Err(why) => self.refuse(&why),
        }
    }

    pub fn refuse(&mut self, why: &str) {
        self.say(why);
        self.sounds.push("refused");
    }

    /// Goes on with the saved game.
    pub fn resume(&mut self) {
        match store::saved_game()
            .ok_or("there is no saved game".into())
            .and_then(Session::resume)
        {
            Ok(session) => self.take_up(session),
            Err(why) => self.refuse(&why),
        }
    }

    fn take_up(&mut self, session: Session) {
        let network = &session.world.district.network;
        let (low, high) = extent(network);
        let middle = (low + high) / 2.0;
        // The signals are what there is to do: look at where they are.
        let signals = &network.plain.signals;
        let focus = if signals.is_empty() {
            middle
        } else {
            signals
                .iter()
                .map(|one| network.junctions[*one].at)
                .sum::<DVec2>()
                / signals.len() as f64
        };
        let size = high - low;
        // A lesson is seen whole, beside the panel at the left.
        let (focus, distance) = match session.place {
            Whereabouts::Lesson(_) => {
                let distance = (size.x * 1.15).max(size.y * 1.5).clamp(500.0, 2_200.0);
                (middle - DVec2::new(distance * 0.14, 0.0), distance)
            }
            _ => (focus, 900.0),
        };
        self.camera = Camera::over(DVec2::new(focus.x, -focus.y), distance);
        self.goal = session.place.goal();
        self.has_goal = matches!(session.place, Whereabouts::Lesson(_));
        self.yardsticks.clear();
        (self.measures, self.measured) = (false, [0.0; 2]);
        let reach = low.abs().max(high.abs());
        self.camera.reach = reach;
        self.page = Page::Play;
        self.speed = 2;
        self.chosen = Chosen::Nothing;
        (self.imported, self.before, self.now, self.trial) = (None, None, None, None);
        self.pending = VecDeque::from([Plan::default()]);
        if session.world.plan != Plan::default() {
            self.pending.push_back(session.world.plan.clone());
        }
        self.last_places = Vec::new();
        self.since_marked = f64::MAX;
        self.replaced = true;
        self.catches_up = 0;
        self.session = Some(session);
    }

    pub fn save(&mut self) {
        self.since_saved = 0.0;
        if let Some(session) = &self.session {
            match store::save_game(&session.record()) {
                Ok(()) => self.has_save = true,
                Err(why) => crate::log(&format!("the game could not be saved: {why}")),
            }
        }
    }

    // What the player does.

    /// Gives a command; the hour on show goes on with it, and is played again from the beginning
    /// behind it.
    pub fn give(&mut self, command: Command) {
        self.give_all(vec![command]);
    }

    /// Several commands as one change, judged once.
    fn give_all(&mut self, commands: Vec<Command>) {
        let Some(session) = &mut self.session else {
            return;
        };
        let shown = session.world.tick;
        let given = commands
            .into_iter()
            .try_for_each(|command| session.apply(command));
        if session.world.tick < shown {
            // The roads are drawn anew, and the hour is played again up to where it was.
            self.catches_up = shown;
            self.replaced = true;
            self.last_places = Vec::new();
            self.since_marked = f64::MAX;
        }
        match given {
            Ok(()) => {
                self.sounds.push("changed");
                let plan = session.world.plan.clone();
                // What was asked for before does not matter any more, but the hour as imported does.
                self.pending.retain(|plan| *plan == Plan::default());
                if self
                    .trial
                    .as_ref()
                    .is_some_and(|trial| *trial.plan() != Plan::default())
                {
                    // What the goal is measured by can wait until the change is judged.
                    let trial = self.trial.take().filter(|_| self.measures);
                    if let Some(trial) = trial {
                        self.yardsticks.push_front(trial.plan().clone());
                    }
                    self.measures = false;
                }
                if self.now.as_ref().is_none_or(|now| now.plan != plan) {
                    self.pending.push_back(plan);
                }
                self.save();
            }
            Err(why) => self.refuse(&sentence(&why)),
        }
    }

    /// The programme of the junction chosen, if it has signals.
    #[must_use]
    pub fn programme(&self) -> Option<(JunctionId, &Programme)> {
        let Chosen::Junction(junction) = self.chosen else {
            return None;
        };
        let world = &self.session.as_ref()?.world;
        match world.plan.control(&world.district, junction) {
            Control::Signals(programme) => Some((junction, programme)),
            _ => None,
        }
    }

    pub fn change(&mut self, change: impl FnOnce(&mut Programme)) {
        let Some((junction, programme)) = self.programme() else {
            return;
        };
        let mut programme = programme.clone();
        change(&mut programme);
        let cycle = programme.cycle().max(1);
        programme.offset %= cycle;
        self.set(junction, Some(Control::Signals(programme)));
    }

    pub fn set(&mut self, junction: JunctionId, control: Option<Control>) {
        self.give(Command::SetControl { junction, control });
    }

    /// Makes a phase's green longer or shorter.
    pub fn lengthen(&mut self, phase: usize, seconds: i32) {
        self.change(|programme| {
            if let Some(phase) = programme.phases.get_mut(phase) {
                phase.seconds = phase.seconds.saturating_add_signed(seconds);
            }
        });
    }

    pub fn shift(&mut self, seconds: i32) {
        self.change(|programme| {
            let cycle = programme.cycle() as i32;
            programme.offset = (programme.offset as i32 + seconds).rem_euclid(cycle) as u32;
        });
    }

    pub fn lay_out(&mut self, layout: Layout) {
        let Some((junction, old)) = self.programme() else {
            return;
        };
        let Some(session) = &self.session else { return };
        let district = &session.world.district;
        let mut programme = district.programme(junction, layout, old.cycle());
        if old.walks_apart() {
            programme = programme.with_walk(&district.network, junction, true);
        }
        programme.offset = old.offset;
        programme.runs = old.runs;
        programme.buses = old.buses;
        self.phase = 0;
        self.set(junction, Some(Control::Signals(programme)));
    }

    /// The layout the programme chosen has, if it is one of the three.
    #[must_use]
    pub fn layout(&self) -> Option<Layout> {
        let (junction, programme) = self.programme()?;
        let network = &self.session.as_ref()?.world.district.network;
        // One for people on foot alone goes with each of the three.
        let mut greens = programme.greens();
        greens.retain(|green| *green != 0);
        Layout::ALL
            .into_iter()
            .find(|layout| layout.phases(network, junction) == greens)
    }

    /// Sets the signals chosen so that those the neighbour lets go arrive on green.
    pub fn join(&mut self, approach: &Approach) {
        let Some(session) = &self.session else { return };
        let world = &session.world;
        if let Some(programme) = approach.matched(&world.district, &world.plan) {
            self.set(approach.to, Some(Control::Signals(programme)));
        }
    }

    /// Sets all signals of the road a neighbour's traffic comes along to each other.
    pub fn wave(&mut self, approach: &Approach) {
        let Some(session) = &self.session else { return };
        let world = &session.world;
        let road = wave::road(&world.district, &world.plan, approach);
        let commands = wave::along(&world.district, &world.plan, &road);
        if commands.is_empty() {
            self.say("This road is a green wave already.");
        } else {
            self.give_all(commands);
        }
    }

    /// Lets the signals chosen be run another way, with the phases they have.
    pub fn run_by(&mut self, runs: Runs) {
        self.change(|programme| programme.runs = runs);
    }

    /// Tells the signals chosen of the buses that come, or no more.
    pub fn buses_first(&mut self, buses: bool) {
        self.change(|programme| programme.buses = buses);
    }

    /// Works the times of the signals chosen out from who came in the hour as last judged.
    pub fn work_out(&mut self) {
        let (Some((junction, old)), Some(now), Some(session)) =
            (self.programme(), self.alike(), &self.session)
        else {
            self.say("The hour has to be played once before times can be worked out.");
            return;
        };
        let came = &now.verdict.strain.came;
        let mut new =
            session
                .world
                .district
                .worked_out(junction, old, came, session.world.demand.span);
        new.runs = old.runs;
        new.buses = old.buses;
        if new == *old {
            self.say("These are the times that come out already.");
        } else {
            self.set(junction, Some(Control::Signals(new)));
        }
    }

    /// Marks the lanes of a road, or of its whole street, by a tool.
    pub fn mark(&mut self, tool: Tool, link: LinkId) {
        let Some(session) = &self.session else { return };
        let world = &session.world;
        match world
            .plan
            .offer(&world.district, tool, link, self.whole_street)
        {
            Ok(offer) => {
                let refused = offer.refused;
                self.give(Command::SetLanes { lanes: offer.lanes });
                if refused > 0 && self.notice.is_none() {
                    let word = if refused == 1 { "stretch" } else { "stretches" };
                    self.say(format!(
                        "On {refused} {word} there is no room for it: these stay as they are."
                    ));
                }
            }
            Err(why) => self.refuse(&sentence(&why)),
        }
    }

    /// The lanes of a road, or of its whole street, as they were found.
    pub fn unmark(&mut self, link: LinkId) {
        let Some(session) = &self.session else { return };
        let lanes = self.reached(link).into_iter();
        let lanes: Vec<_> = lanes
            .filter(|link| session.world.plan.lanes.contains_key(link))
            .map(|link| (link, None))
            .collect();
        self.give(Command::SetLanes { lanes });
    }

    /// Gives people other help at a crossing; none is as it was found.
    pub fn help(&mut self, crossing: CrossingId, help: Option<Help>) {
        self.give(Command::SetHelp { crossing, help });
    }

    /// Gives people on foot a green at the signals chosen in which nobody drives, or takes it back.
    pub fn walk_apart(&mut self, apart: bool) {
        let (Some((junction, old)), Some(session)) = (self.programme(), &self.session) else {
            return;
        };
        let network = &session.world.district.network;
        let new = old.with_walk(network, junction, apart);
        self.phase = 0;
        self.set(junction, Some(Control::Signals(new)));
    }

    /// Closes a road, or its whole street, to these, or opens it.
    pub fn shut(&mut self, link: LinkId, shut: Option<Shut>) {
        let links = self.reached(link);
        self.give(Command::SetShut { links, shut });
    }

    /// The links a change to a road goes for: both directions, of the whole street if that is
    /// chosen.
    #[must_use]
    pub fn reached(&self, link: LinkId) -> Vec<LinkId> {
        let Some(session) = &self.session else {
            return Vec::new();
        };
        let network = &session.world.district.network;
        if self.whole_street {
            network.street(link)
        } else {
            let both = [Some(link), network.link(link).opposite];
            both.into_iter().flatten().collect()
        }
    }

    /// The hour as last judged, if it was played on the lanes there are now: only then do its
    /// figures by lane and by movement belong to these.
    #[must_use]
    pub fn alike(&self) -> Option<&Judged> {
        let world = &self.session.as_ref()?.world;
        self.now
            .as_ref()
            .filter(|now| now.plan.lanes == world.plan.lanes)
    }

    pub fn limit(&mut self, link: LinkId, limit: u32) {
        let links = self.reached(link);
        self.give(Command::SetLimit { links, limit });
    }

    /// The limits that can be put up on a road, the one it came with last.
    #[must_use]
    pub fn limits(&self, link: LinkId) -> Vec<u32> {
        let Some(session) = &self.session else {
            return Vec::new();
        };
        let first = session.world.district.limit(link);
        let lower = LIMITS.into_iter().filter(|limit| *limit < first);
        lower.chain([first]).collect()
    }

    /// Plays the hour from its beginning with the plan as it is.
    pub fn again(&mut self) {
        if let Some(session) = &mut self.session {
            session.restart();
            self.last_places = Vec::new();
            self.owed = 0.0;
        }
    }

    /// Chooses the next junction with signals and looks at it.
    fn next_signals(&mut self) {
        let Some(session) = &self.session else { return };
        let world = &session.world;
        let all = greenwave_sim::engineer::signals(&world.district, &world.plan);
        let after = match self.chosen {
            Chosen::Junction(junction) => junction + 1,
            _ => 0,
        };
        let next = all
            .iter()
            .find(|(junction, _)| *junction >= after)
            .or(all.first());
        if let Some((junction, _)) = next {
            let at = world.district.network.junctions[*junction].at;
            self.choose(Chosen::Junction(*junction));
            self.camera.wanted.0 = DVec2::new(at.x, -at.y);
        }
    }

    pub fn choose(&mut self, chosen: Chosen) {
        self.chosen = chosen;
        self.phase = 0;
        self.since_marked = f64::MAX;
    }

    pub fn keys(&mut self, controls: &Controls, seconds: f64) {
        if self.page != Page::Play {
            if controls.pressed("cancel") && self.session.is_some() {
                self.page = Page::Play;
            }
            return;
        }
        let far = self.camera.distance * seconds * 0.9;
        let by = DVec2::new(
            controls.axis("west", "east"),
            controls.axis("south", "north"),
        );
        self.camera.pan(by * far);
        self.camera.turn(
            controls.axis("turn_left", "turn_right") * seconds * 1.6,
            0.0,
        );
        let nearer = controls.axis("nearer", "farther");
        self.camera.zoom((nearer * seconds * 1.5).exp(), None);
        for speed in 1..SPEEDS.len() {
            if controls.pressed(&format!("speed_{speed}")) {
                self.speed = speed;
            }
        }
        if controls.pressed("pause") {
            self.speed = if self.speed == 0 { 1 } else { 0 };
        }
        if controls.pressed("cancel") {
            if self.chosen == Chosen::Nothing {
                self.leave();
            } else {
                self.choose(Chosen::Nothing);
            }
        }
        if controls.pressed("help") {
            self.page = Page::Help;
        }
        if controls.pressed("queues") {
            self.next_overlay();
        }
        if controls.pressed("again") {
            self.again();
        }
        if controls.pressed("next") {
            self.next_signals();
        }
        let phases = self
            .programme()
            .map_or(0, |(_, programme)| programme.phases.len());
        if phases > 0 {
            if controls.pressed("phase") {
                self.phase = (self.phase + 1) % phases;
            }
            for (key, by) in [("longer", 2), ("shorter", -2)] {
                if controls.pressed(key) {
                    self.lengthen(self.phase, by);
                }
            }
            for (key, by) in [("later", 2), ("earlier", -2)] {
                if controls.pressed(key) {
                    self.shift(by);
                }
            }
            if controls.pressed("layout") {
                let at = Layout::ALL
                    .iter()
                    .position(|layout| Some(*layout) == self.layout());
                self.lay_out(Layout::ALL[at.map_or(0, |at| (at + 1) % Layout::ALL.len())]);
            }
        }
    }

    pub fn next_overlay(&mut self) {
        self.overlay = match self.overlay {
            Overlay::Queues => Overlay::Losses,
            Overlay::Losses => Overlay::Slow,
            Overlay::Slow => Overlay::Nothing,
            Overlay::Nothing => Overlay::Queues,
        };
        self.since_marked = f64::MAX;
    }

    /// Back to the title page.
    pub fn leave(&mut self) {
        self.save();
        self.page = Page::Title;
    }

    pub fn point(&mut self, pointer: &Pointer, size: Vec2, covered: bool) {
        if self.page != Page::Play {
            return;
        }
        let ground = self.camera.ground(pointer.at, size);
        if pointer.drag != Vec2::ZERO {
            let from = self.camera.ground(pointer.at - pointer.drag, size);
            if let (Some(from), Some(to)) = (from, ground) {
                let limit = self.camera.reach;
                let wanted = (self.camera.wanted.0 + from - to).clamp(-limit, limit);
                self.camera.wanted.0 = wanted;
                self.camera.focus = wanted;
            }
        }
        let swing = pointer.swing.as_dvec2() * 0.005;
        self.camera.turn(swing.x, swing.y);
        if covered {
            return;
        }
        if pointer.wheel != 0.0 {
            self.camera
                .zoom(f64::from(-pointer.wheel * 0.16).exp(), ground);
        }
        if pointer.back {
            self.choose(Chosen::Nothing);
        }
        if pointer.click {
            let chosen = ground.map_or(Chosen::Nothing, |ground| self.at(pointer.at, ground, size));
            self.choose(chosen);
        }
    }

    /// What lies under the pointer: a junction where something can be decided, else a road.
    fn at(&self, pixel: Vec2, ground: DVec2, size: Vec2) -> Chosen {
        let Some(session) = &self.session else {
            return Chosen::Nothing;
        };
        let world = &session.world;
        let district = &world.district;
        let network = &district.network;
        let at = DVec2::new(ground.x, -ground.y);
        // Whoever drives is small: near enough to see them, one can point at them.
        let close = world
            .vehicles
            .iter()
            .flatten()
            .filter(|_| self.camera.distance < 450.0)
            .filter_map(|me| {
                let (place, to) = self.place(me.trip)?;
                // From its front to its rear.
                let back = (place - at).dot(to).clamp(0.0, me.kind.length());
                Some(((place - to * back).distance(at), me.trip))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, trip)) = close.filter(|(apart, _)| *apart < 3.0) {
            return Chosen::Vehicle(trip);
        }
        let near = network
            .junctions
            .iter()
            .enumerate()
            .filter(|(id, junction)| junction.at.distance(at) < 80.0 && district.is_managed(*id))
            .filter_map(|(id, junction)| {
                let seen = self
                    .camera
                    .project(placed(junction.at, 0.0).as_dvec3(), size)?;
                let apart = seen.distance(pixel);
                let is_on = apart < NEAR || junction.at.distance(at) < 9.0;
                is_on.then_some((apart, id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, junction)) = near {
            return Chosen::Junction(junction);
        }
        let road = network
            .links()
            .iter()
            .enumerate()
            .filter(|(_, link)| link.for_cars())
            .map(|(id, link)| (greenwave_sim::geometry::nearest(&link.path, at).0, id))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        // Of the two directions of a road, the one on whose side the pointer is.
        let road = road.map(|(apart, id)| {
            let link = network.link(id);
            let along = greenwave_sim::geometry::nearest(&link.path, at).1;
            let (middle, to) = greenwave_sim::geometry::along(&link.path, along);
            let is_right = (at - middle).dot(greenwave_sim::geometry::side(to)) >= 0.0;
            let back = link.opposite.filter(|back| network.link(*back).for_cars());
            (apart, back.filter(|_| !is_right).unwrap_or(id))
        });
        let reach = 8.0 + self.camera.distance * 0.008;
        match road {
            Some((apart, link)) if apart < reach => Chosen::Road(link),
            _ => Chosen::Nothing,
        }
    }

    /// The ring around somebody on the way.
    fn around(&self, trip: usize) -> Option<(DVec2, f32, u32)> {
        let (at, _) = self.place(trip)?;
        Some((at, 6.0, 0xe2b04a))
    }

    /// Where a junction shows in a frame.
    #[must_use]
    pub fn seen(&self, junction: JunctionId, size: Vec2) -> Option<Vec2> {
        let network = &self.session.as_ref()?.world.district.network;
        let at = placed(network.junctions[junction].at, 0.0);
        self.camera.project(DVec3::from(at), size)
    }

    // Time.

    /// Lets `seconds` pass on the player's side.
    pub fn pass(&mut self, seconds: f64) {
        if let Some((_, left)) = &mut self.notice {
            *left -= seconds;
            if *left <= 0.0 {
                self.notice = None;
            }
        }
        self.since_marked += seconds;
        if let Some((name, bytes, frames)) = &mut self.opening {
            *frames -= 1;
            if *frames == 0 {
                let (name, bytes) = (std::mem::take(name), std::mem::take(bytes));
                self.opening = None;
                self.open_file(&name, &bytes);
            }
            return;
        }
        if self.page != Page::Play {
            return;
        }
        self.since_saved += seconds;
        if self.since_saved > SAVES {
            self.save();
        }
        let Some(session) = &mut self.session else {
            return;
        };
        if self.catches_up > 0 {
            let begun = web_time::Instant::now();
            while session.world.tick < self.catches_up && !session.world.is_over() {
                session.world.tick();
                if begun.elapsed().as_secs_f64() > TRIAL_LEAST.max(seconds * TRIAL_SHARE) {
                    return;
                }
            }
            self.catches_up = 0;
        }
        self.owed += seconds * SPEEDS[self.speed] * TICKS_PER_SECOND as f64;
        let ticks = self.owed.floor();
        self.owed -= ticks;
        for left in (0..ticks as u64).rev() {
            if session.world.is_over() {
                break;
            }
            if left == 0 {
                let world = &session.world;
                self.last_places = world
                    .vehicles
                    .iter()
                    .map(|one| one.as_ref().map(|one| world.position(one)))
                    .collect();
            }
            session.world.tick();
        }
        if session.world.is_over() {
            self.owed = 0.0;
        }
        self.try_plans(seconds);
    }

    /// Goes on with the trial behind the picture, for a part of the frame.
    fn try_plans(&mut self, frame: f64) {
        let Some(session) = &self.session else { return };
        let world = &session.world;
        if self.trial.is_none() {
            let asked = self.pending.pop_front();
            self.measures = asked.is_none();
            let Some(plan) = asked.or_else(|| self.yardsticks.pop_front()) else {
                return;
            };
            self.trial = Some(Trial::new(&world.district, &world.demand, plan));
        }
        let Some(trial) = &mut self.trial else { return };
        let begun = web_time::Instant::now();
        let most = (frame * TRIAL_SHARE).max(TRIAL_LEAST);
        let verdict = loop {
            if let Some(verdict) = trial.go_on(20) {
                break verdict;
            }
            if begun.elapsed().as_secs_f64() > most {
                return;
            }
        };
        let judged = Judged {
            cost: trial.plan().cost(trial.district()),
            plan: trial.plan().clone(),
            verdict,
        };
        self.trial = None;
        if self.measures {
            self.measure(&judged);
        } else {
            self.judge(judged);
        }
    }

    /// Takes a single measure into account for the goal, which is set once all were tried.
    fn measure(&mut self, judged: &Judged) {
        if let Some(found) = &self.imported {
            let (before, after) = (&found.verdict.report, &judged.verdict.report);
            let standing = Standing::new(&self.goal, judged.cost, before, after);
            let [cheap, dear] = &mut self.measured;
            *dear = dear.max(standing.saved);
            if self.goal.is_cheap(judged.cost) {
                *cheap = cheap.max(standing.saved);
            }
        }
        self.measures = false;
        if self.yardsticks.is_empty() {
            self.goal = Goal::set_by(self.measured);
            self.has_goal = true;
        }
    }

    /// Plays whatever is still to be tried to its end, for pictures and tests.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn finish_trials(&mut self) {
        while self.is_trying() {
            self.try_plans(10.0);
        }
    }

    fn judge(&mut self, judged: Judged) {
        if judged.plan == Plan::default() && self.imported.is_none() {
            self.imported = Some(judged.clone());
            if !self.has_goal
                && let Some(session) = &self.session
            {
                let world = &session.world;
                let found = world.district.marked(&Plan::default());
                let strain = &judged.verdict.strain;
                let span = world.demand.span;
                self.yardsticks = yardsticks(&found, strain, span, self.goal.budget).into();
                if self.yardsticks.is_empty() {
                    self.goal = Goal::set_by([0.0; 2]);
                    self.has_goal = true;
                }
            }
        } else if let Some(now) = &self.now {
            let lost = |judged: &Judged| judged.verdict.report.all().lost();
            self.sounds.push(if lost(&judged) < lost(now) {
                "better"
            } else {
                "worse"
            });
        }
        self.before = self.now.replace(judged);
        self.since_marked = f64::MAX;
    }

    #[must_use]
    pub fn is_trying(&self) -> bool {
        self.is_judging() || self.trial.is_some() || !self.yardsticks.is_empty()
    }

    /// Whether the plan as it is has still to be judged.
    #[must_use]
    pub fn is_judging(&self) -> bool {
        (self.trial.is_some() && !self.measures) || !self.pending.is_empty()
    }

    /// How much of the hour the trial has done.
    #[must_use]
    pub fn trial_done(&self) -> f64 {
        self.trial.as_ref().map_or(0.0, Trial::done)
    }

    /// What the plan costs.
    #[must_use]
    pub fn cost(&self) -> u32 {
        self.session.as_ref().map_or(0, |session| {
            session.world.plan.cost(&session.world.district)
        })
    }

    /// How the plan as last judged stands against the goal.
    #[must_use]
    pub fn standing(&self) -> Option<Standing> {
        let (imported, now) = (self.imported.as_ref()?, self.now.as_ref()?);
        Some(Standing::new(
            &self.goal,
            now.cost,
            &imported.verdict.report,
            &now.verdict.report,
        ))
    }

    /// Whether the plan as last judged meets the goal, if that is known yet.
    #[must_use]
    pub fn is_met(&self) -> bool {
        self.has_goal && self.standing().is_some_and(|standing| standing.is_met())
    }

    /// The game in figures, for whoever looks at the page from outside.
    #[cfg(target_arch = "wasm32")]
    pub fn figures(&self) -> Vec<(&'static str, String)> {
        let lost = |judged: &Option<Judged>| {
            judged.as_ref().map_or(String::new(), |judged| {
                format!("{:.2}", judged.verdict.report.all().lost())
            })
        };
        vec![
            ("data-page", format!("{:?}", self.page).to_lowercase()),
            ("data-imported", lost(&self.imported)),
            ("data-before", lost(&self.before)),
            ("data-now", lost(&self.now)),
            ("data-trying", self.is_trying().to_string()),
            ("data-cost", self.cost().to_string()),
            (
                "data-lesson",
                self.lesson().map_or("", |lesson| lesson.id).into(),
            ),
            ("data-met", self.is_met().to_string()),
            (
                "data-clock",
                self.session
                    .as_ref()
                    .map_or(0, |session| session.world.tick)
                    .to_string(),
            ),
        ]
    }

    /// How much of the next tick has gone by already.
    #[must_use]
    pub fn share(&self) -> f64 {
        self.owed.clamp(0.0, 1.0)
    }

    // For the picture.

    /// Where to draw a trip's vehicle, between the last two ticks.
    #[must_use]
    pub fn place(&self, trip: usize) -> Option<(DVec2, DVec2)> {
        let world = &self.session.as_ref()?.world;
        let now = world.position(world.vehicles[trip].as_ref()?);
        let share = self.share();
        let Some(Some(before)) = self.last_places.get(trip) else {
            return Some(now);
        };
        if before.0.distance(now.0) > 40.0 {
            return Some(now);
        }
        Some((
            before.0.lerp(now.0, share),
            before.1.lerp(now.1, share).normalize_or(now.1),
        ))
    }

    /// What to lay over the map. Queues are looked at twice a second, or the picture flickers.
    pub fn marks(&mut self) -> Marks {
        if self.since_marked < 0.5 {
            // Only the ring goes along with whom it is around.
            if let Chosen::Vehicle(trip) = self.chosen
                && let Some(ring) = self.around(trip)
            {
                self.marks.rings.pop();
                self.marks.rings.push(ring);
            }
            return self.marks.clone();
        }
        self.since_marked = 0.0;
        let Some(session) = &self.session else {
            return Marks::default();
        };
        let world = &session.world;
        let network = &world.district.network;
        let mut marks = Marks::default();
        match self.overlay {
            Overlay::Queues => {
                // Lane by lane: a queue to turn left does not fill the lane beside it.
                for (id, link) in network.links().iter().enumerate() {
                    for lane in link.car_lanes() {
                        let stand: f64 = world.on_lane[network.lane(id, lane)]
                            .iter()
                            .filter_map(|trip| world.vehicles[*trip].as_ref())
                            .filter(|one| one.speed < 1.0 && !one.kind.is_bicycle())
                            .map(|one| one.kind.length() + one.kind.gap())
                            .sum();
                        let long = (link.length - link.begins(lane)).max(1.0);
                        if let Some(color) = heat(stand / long * 1.2) {
                            marks.links.push((id, Some(lane), color));
                        }
                    }
                }
            }
            Overlay::Losses => {
                if let Some(now) = &self.now {
                    let stood = &now.verdict.strain.stood;
                    let sum = |id: usize| stood[id].iter().sum::<f64>();
                    let most = (0..stood.len()).map(sum).fold(1.0, f64::max);
                    for id in 0..stood.len() {
                        if let Some(color) = heat((sum(id) / most).sqrt()) {
                            marks.links.push((id, None, color));
                        }
                    }
                }
            }
            Overlay::Slow => {
                if let Some(now) = &self.now {
                    for id in 0..network.links().len() {
                        if let Some(cause) = slowed(&now.verdict.strain, id) {
                            marks.links.push((id, None, color_of(cause)));
                        }
                    }
                }
            }
            Overlay::Nothing => {}
        }
        for link in world.plan.shut.keys() {
            if !marks.links.iter().any(|(id, ..)| id == link) {
                marks.links.push((*link, None, CLOSED));
            }
        }
        for (junction, _) in greenwave_sim::engineer::signals(&world.district, &world.plan) {
            marks
                .rings
                .push((network.junctions[junction].at, 10.0, 0xf4f1e6));
        }
        match self.chosen {
            Chosen::Junction(junction) => {
                marks
                    .rings
                    .push((network.junctions[junction].at, 22.0, 0xe2b04a));
            }
            Chosen::Road(link) => {
                let links = if self.whole_street {
                    network.street(link)
                } else {
                    vec![link]
                };
                marks.links.retain(|(id, ..)| !links.contains(id));
                marks
                    .links
                    .extend(links.into_iter().map(|link| (link, None, 0xe2b04a)));
            }
            Chosen::Vehicle(trip) => marks.rings.push(self.around(trip).unwrap_or_default()),
            Chosen::Nothing => {}
        }
        self.marks = marks.clone();
        marks
    }
}

/// The part of the time people take on a road that they would not on their own at the limit, from
/// which on it is worth a word.
const SLOWED: f64 = 0.3;

/// What costs people most time on a road where they lose much of it.
#[must_use]
pub fn slowed(strain: &Strain, link: LinkId) -> Option<Bound> {
    let lost: f64 = strain.held[link].iter().sum();
    let taken = strain.driven[link][1];
    if taken < 120.0 || lost < SLOWED * taken {
        return None;
    }
    // A queue hides what it is there for: a bend, a turn or a crossing that costs a good part is the
    // news.
    let held = &strain.held[link];
    let bends = [Bound::Bend, Bound::Turn, Bound::Look]
        .into_iter()
        .max_by(|a, b| held[*a as usize].total_cmp(&held[*b as usize]))
        .filter(|bound| held[*bound as usize] > lost * 0.25);
    bends.or_else(|| Some(strain.worst(link)?.0))
}

/// The colour a cause has on the map.
#[must_use]
pub fn color_of(cause: Bound) -> u32 {
    match cause {
        Bound::Bend => 0x4f8fe8,
        Bound::Turn => 0x9b6be0,
        Bound::Look => 0x35b8a6,
        Bound::Gaining | Bound::Free => 0xf7c948,
        Bound::Behind => 0xf0702a,
        Bound::Line => 0xd7261e,
        Bound::Stop => 0xd45fa8,
        Bound::Foot => 0x8fd14f,
    }
}

/// What a road is coloured in that is closed to somebody.
const CLOSED: u32 = 0x4b5fa8;

/// From pale yellow to red; nothing where nothing is wrong.
fn heat(share: f64) -> Option<u32> {
    match share {
        share if share > 0.75 => Some(0xd7261e),
        share if share > 0.45 => Some(0xf0702a),
        share if share > 0.18 => Some(0xf7c948),
        _ => None,
    }
}

/// `why` with a capital and a full stop.
fn sentence(why: &str) -> String {
    let mut why = why.to_owned();
    if let Some(first) = why.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    format!("{why}.")
}

/// The game's own districts, for the title page.
#[must_use]
pub fn districts() -> &'static [Bundled] {
    &DISTRICTS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_judged_against_the_hour_as_imported() {
        let mut game = Game::default();
        game.begin(Bundled::find("kolde-ring").unwrap());
        game.finish_trials();
        assert!(game.imported.is_some() && game.now.is_some() && game.before.is_none());
        let size = Vec2::new(1280.0, 720.0);
        game.camera.settle(10.0);
        // A click on the first signals in sight chooses them.
        let session = game.session.as_ref().unwrap();
        let all = greenwave_sim::engineer::signals(&session.world.district, &Plan::default());
        let (junction, at) = all
            .iter()
            .find_map(|(junction, _)| Some((*junction, game.seen(*junction, size)?)))
            .unwrap();
        let click = Pointer {
            at,
            click: true,
            ..Pointer::default()
        };
        game.point(&click, size, false);
        assert_eq!(game.chosen, Chosen::Junction(junction));
        game.lengthen(0, 10);
        assert!(game.is_trying() && game.cost() > 0);
        game.finish_trials();
        let lost = |judged: &Option<Judged>| judged.as_ref().unwrap().verdict.report.all().lost();
        assert!(lost(&game.before) != lost(&game.now));
        assert_eq!(lost(&game.before), lost(&game.imported));
        // As found again: nothing to pay, and the old figures.
        game.set(junction, None);
        game.finish_trials();
        assert_eq!(game.cost(), 0);
        assert_eq!(lost(&game.now), lost(&game.imported));
    }
}
