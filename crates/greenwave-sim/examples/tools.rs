//! Every marking, every closure and every help for people on foot on every road where it can be, each alone, against the hour as found:
//! `tools FIRST_SEED LAST_SEED THREADS [DISTRICT|FILE.osm|LESSON.json…] [--hours morning] [--only buses]`. For each tool the
//! places where it helps most and where it does most harm.
use std::sync::{Arc, Mutex};

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::foot::{Crossing, CrossingId, Guard, Help};
use greenwave_sim::import;
use greenwave_sim::lesson::Lesson;
use greenwave_sim::measure::Report;
use greenwave_sim::network::{Control, JunctionId, LinkId, Use};
use greenwave_sim::plan::{Command, District, Plan, Shut};
use greenwave_sim::scenario::{Bundled, DISTRICTS};
use greenwave_sim::section::Tool;
use greenwave_sim::signal::Runs;
use greenwave_sim::trial::run;

/// One thing to do to a road, or to the whole street it belongs to.
#[derive(Clone, Copy, PartialEq)]
enum What {
    Mark(Tool, bool),
    Shut(Shut, bool),
    /// Signals run so, and whether they know of buses.
    Runs(Runs, bool),
    /// People on foot have green at once, and nobody drives.
    WalkApart,
    /// Help at a crossing, and whether an island is added.
    Help(Guard, bool),
}

impl What {
    fn all() -> Vec<Self> {
        let marks = Tool::all().flat_map(|tool| {
            let street = tool.is_for_streets().then_some(Self::Mark(tool, true));
            [Some(Self::Mark(tool, false)), street]
        });
        let shut = Shut::ALL
            .into_iter()
            .flat_map(|shut| [false, true].map(|whole| Self::Shut(shut, whole)));
        let runs = Runs::ALL
            .into_iter()
            .flat_map(|runs| [false, true].map(|buses| Self::Runs(runs, buses)))
            .filter(|what| *what != Self::Runs(Runs::Fixed, false));
        let foot = [
            Self::Help(Guard::Zebra, false),
            Self::Help(Guard::Zebra, true),
            Self::Help(Guard::Gap, true),
            Self::Help(Guard::Button, false),
            Self::WalkApart,
        ];
        marks
            .flatten()
            .chain(shut)
            .chain(runs)
            .chain(foot)
            .collect()
    }

    fn name(self) -> String {
        let (name, whole) = match self {
            Self::Mark(tool, whole) => (tool.name(), whole),
            Self::WalkApart => ("On foot: green for all at once", false),
            Self::Help(Guard::Zebra, false) => ("On foot: a zebra crossing", false),
            Self::Help(Guard::Zebra, true) => ("On foot: a zebra crossing with an island", false),
            Self::Help(Guard::Gap, _) => ("On foot: an island", false),
            Self::Help(Guard::Button, _) => ("On foot: a signal with a button", false),
            Self::Shut(Shut::Lorries, whole) => ("Closed to lorries", whole),
            Self::Shut(Shut::Motors, whole) => ("Closed to cars and lorries", whole),
            Self::Shut(Shut::All, whole) => ("Closed to all", whole),
            Self::Runs(runs, buses) => {
                let buses = if buses { ", buses first" } else { "" };
                return format!("Signals: {runs:?}{buses}");
            }
        };
        format!("{name}{}", if whole { ", the street" } else { "" })
    }

    /// The plan with it done at `link`; nothing where another link stands for the same.
    fn plan(self, district: &Arc<District>, link: LinkId) -> Option<Result<Plan, String>> {
        let network = &district.network;
        let road = network.link(link);
        let is_first = road
            .opposite
            .is_none_or(|back| link < back || !network.link(back).is_open());
        let plan = Plan::default();
        match self {
            Self::Mark(tool, whole) => {
                if !tool.is_one_sided() && tool.is_for_streets() && !is_first {
                    return None;
                }
                let course = network.course(link);
                if whole && (course.len() < 2 || course[0] != link) {
                    return None;
                }
                tool.marks(network, link)?;
                let offer = plan.offer(district, tool, link, whole);
                Some(offer.and_then(|offer| {
                    let lanes = offer.lanes;
                    plan.with(district, &Command::SetLanes { lanes })
                }))
            }
            Self::Shut(shut, whole) => {
                let links = if whole {
                    network.street(link)
                } else {
                    [Some(link), road.opposite].into_iter().flatten().collect()
                };
                if !road.for_cars() || !is_first || (whole && (links.len() < 3 || links[0] != link))
                {
                    return None;
                }
                let shut = Some(shut);
                Some(plan.with(district, &Command::SetShut { links, shut }))
            }
            Self::Runs(..) | Self::WalkApart | Self::Help(..) => None,
        }
    }

    /// The plan with it done at a crossing.
    fn plan_over(
        self,
        district: &Arc<District>,
        id: CrossingId,
        found: &Crossing,
    ) -> Option<Result<Plan, String>> {
        let Self::Help(guard, island) = self else {
            return None;
        };
        let help = Help { guard, island };
        if (found.guard > guard && guard != Guard::Gap)
            || (found.guard, found.island) == (guard, island)
            || found.is_free
        {
            return None;
        }
        let guard = if guard == Guard::Gap {
            found.guard
        } else {
            guard
        };
        let help = Some(Help { guard, ..help });
        let command = Command::SetHelp { crossing: id, help };
        Some(Plan::default().with(district, &command))
    }

    /// The plan with it done at `junction`, if a bus comes there or it is for people on foot.
    fn plan_at(self, district: &Arc<District>, junction: JunctionId) -> Option<Plan> {
        if self == Self::WalkApart {
            let Control::Signals(old) = &district.controls[junction] else {
                return None;
            };
            let new = old.with_walk(&district.network, junction, true);
            let control = Some(Control::Signals(new));
            let command = Command::SetControl { junction, control };
            return Plan::default().with(district, &command).ok();
        }
        let (Self::Runs(runs, buses), Control::Signals(old)) = (self, &district.controls[junction])
        else {
            return None;
        };
        let network = &district.network;
        let arriving = &network.junctions[junction].arriving;
        if arriving
            .iter()
            .all(|link| network.lines_on(*link).is_empty())
        {
            return None;
        }
        let mut new = old.clone();
        (new.runs, new.buses) = (runs, buses);
        let control = Some(Control::Signals(new));
        let command = Command::SetControl { junction, control };
        Plan::default().with(district, &command).ok()
    }
}

struct Try {
    what: usize,
    link: LinkId,
    /// Where along it, if at a crossing.
    at: Option<f64>,
    plan: Plan,
    cost: u32,
    /// Seconds lost by each of all, of those who drive, cycle, go by bus and walk, more than before.
    more: [f64; 5],
}

fn lost(report: &Report) -> [f64; 5] {
    [
        report.all().lost(),
        report.motors().lost(),
        report.kinds[2].lost(),
        report.kinds[3].lost(),
        report.on_foot.lost(),
    ]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |at: usize| args[at].parse::<u64>().expect("FIRST LAST THREADS");
    let (first, last, threads) = (number(0), number(1), number(2));
    let mut hours = Hour::ALL.to_vec();
    let mut places: Vec<String> = Vec::new();
    let mut only = String::new();
    let mut rest = args[3..].iter();
    while let Some(word) = rest.next() {
        if word == "--hours" {
            let wanted = rest.next().expect("hours");
            hours.retain(|hour| wanted.contains(&hour.name().to_lowercase()));
        } else if word == "--only" {
            only = rest.next().expect("part of a tool's name").to_lowercase();
        } else {
            places.push(word.clone());
        }
    }
    if places.is_empty() {
        places = DISTRICTS.iter().map(|one| one.id.to_owned()).collect();
    }
    let mut tools = What::all();
    tools.retain(|what| what.name().to_lowercase().contains(&only));
    for place in places {
        // A lesson, or a draft of one, is a place with an hour of its own.
        let lesson = place.ends_with(".json").then(|| {
            let text = std::fs::read_to_string(&place).expect("a file");
            Lesson::draft(place.clone().leak(), text.leak())
        });
        let district = match (Bundled::find(&place), lesson) {
            (Some(bundled), _) => bundled.open(),
            (_, Some(lesson)) => lesson.open(),
            _ => {
                let bytes = std::fs::read(&place).expect("a district or a file");
                Arc::new(District::new(
                    import::read(&place, &bytes).expect("a district"),
                ))
            }
        };
        let hours = lesson.map_or(hours.clone(), |lesson| vec![lesson.book().hour]);
        let network = &district.network;
        for hour in &hours {
            let demands: Vec<Arc<Demand>> = (first..=last)
                .map(|seed| match lesson {
                    Some(lesson) => lesson.demand(&district, seed),
                    None => Arc::new(Demand::new(&district, *hour, seed, 1.0)),
                })
                .collect();
            let mean = |plan: &Plan| {
                let mut sum = [0.0; 5];
                for demand in &demands {
                    let one = lost(&run(&district, demand, plan.clone()).report);
                    sum = std::array::from_fn(|index| sum[index] + one[index]);
                }
                sum.map(|sum| sum / demands.len() as f64)
            };
            let before = mean(&Plan::default());
            let mut refused = vec![0; tools.len()];
            let mut work: Vec<Try> = Vec::new();
            for (index, what) in tools.iter().enumerate() {
                for link in 0..network.links().len() {
                    match what.plan(&district, link) {
                        Some(Ok(plan)) => work.push(Try {
                            what: index,
                            link,
                            cost: plan.cost(&district),
                            plan,
                            at: None,
                            more: [0.0; 5],
                        }),
                        Some(Err(_)) => refused[index] += 1,
                        None => {}
                    }
                }
                for (id, crossing) in network.paths.crossings.iter().enumerate() {
                    match what.plan_over(&district, id, crossing) {
                        Some(Ok(plan)) => work.push(Try {
                            what: index,
                            link: crossing.halves[0].link,
                            at: Some(crossing.halves[0].at),
                            cost: plan.cost(&district),
                            plan,
                            more: [0.0; 5],
                        }),
                        Some(Err(_)) => refused[index] += 1,
                        None => {}
                    }
                }
                for (junction, at) in network.junctions.iter().enumerate() {
                    if let Some(plan) = what.plan_at(&district, junction) {
                        work.push(Try {
                            what: index,
                            link: at.arriving[0],
                            cost: plan.cost(&district),
                            plan,
                            at: None,
                            more: [0.0; 5],
                        });
                    }
                }
            }
            let (work, done) = (Mutex::new(work), Mutex::new(Vec::new()));
            std::thread::scope(|scope| {
                for _ in 0..threads {
                    scope.spawn(|| {
                        loop {
                            let Some(mut one) = work.lock().unwrap().pop() else {
                                return;
                            };
                            let after = mean(&one.plan);
                            one.more = std::array::from_fn(|index| after[index] - before[index]);
                            done.lock().unwrap().push(one);
                        }
                    });
                }
            });
            let mut done = done.into_inner().unwrap();
            done.sort_by(|a, b| a.more[0].total_cmp(&b.more[0]).then(a.link.cmp(&b.link)));
            println!(
                "\n## {place}, {}, seeds {first} to {last}: lost {:.0} s each, cars {:.0} s, bicycles {:.0} s, riders {:.0} s, on foot {:.0} s\n",
                hour.name(),
                before[0],
                before[1],
                before[2],
                before[3],
                before[4]
            );
            println!("| Tool | place | cost | all | cars | bicycles | riders | on foot |");
            println!("| --- | --- | --- | --- | --- | --- | --- | --- |");
            for (index, what) in tools.iter().enumerate() {
                let of: Vec<&Try> = done.iter().filter(|one| one.what == index).collect();
                let mean: [f64; 5] = std::array::from_fn(|kind| {
                    let sum: f64 = of.iter().map(|one| one.more[kind]).sum();
                    sum / of.len().max(1) as f64
                });
                println!(
                    "| **{}** | fits {} times, not {} times; better {} times, for riders {}, on foot {} | on average | {:+.1} s | {:+.1} s | {:+.1} s | {:+.1} s | {:+.1} s |",
                    what.name(),
                    of.len(),
                    refused[index],
                    of.iter().filter(|one| one.more[0] < -0.2).count(),
                    of.iter().filter(|one| one.more[3] < -1.0).count(),
                    of.iter().filter(|one| one.more[4] < -0.2).count(),
                    mean[0],
                    mean[1],
                    mean[2],
                    mean[3],
                    mean[4]
                );
                let worst = of.len().saturating_sub(2).max(4);
                for one in of.iter().take(4).chain(of.get(worst..).unwrap_or(&[])) {
                    let road = network.link(one.link);
                    let own = road
                        .lanes
                        .iter()
                        .filter(|lane| lane.of == Use::Traffic)
                        .count();
                    println!(
                        "| | link {}{}: {} of {:.0} m to {}, {own} lanes, {:.1} m wide | € {} | {:+.1} s | {:+.1} s | {:+.1} s | {:+.1} s | {:+.1} s |",
                        one.link,
                        one.at.map_or(String::new(), |at| format!(" at {at:.0} m")),
                        road.name,
                        road.length,
                        network.name(road.to),
                        road.room.wide,
                        one.cost,
                        one.more[0],
                        one.more[1],
                        one.more[2],
                        one.more[3],
                        one.more[4]
                    );
                }
            }
        }
    }
}
