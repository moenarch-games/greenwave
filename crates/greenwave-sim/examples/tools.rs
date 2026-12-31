//! Every tool on every road, crossing or signal where it can be, each alone, against the hour as found:
//! `tools FIRST LAST THREADS [DISTRICT|FILE.osm|LESSON.json…] [--hours morning] [--only buses] [--keep 4] [--report 24]
//! [--at LINK|PLACE,…]`.
//!
//! The best of hundreds of places is mostly luck. So the days FIRST to LAST only pick: for each tool the places where it
//! helps most and where it does most harm. What is told of them comes from as many other days as `--report` says, those right
//! after LAST. `--at` picks nothing: it tries the places given, by the number of a link or part of what the table calls a
//! place (`hammer straße before+jägerstraße` for two parts), on the days FIRST to LAST and tells all of them. Behind each figure stands its standard error; only what is more
//! than three of them from nothing `holds`, for all together or for those it is said for.
use std::sync::{Arc, Mutex};

use greenwave_sim::demand::{Demand, Hour};
use greenwave_sim::engineer::signals;
use greenwave_sim::foot::{Crossing, CrossingId, Guard, Help};
use greenwave_sim::import;
use greenwave_sim::lesson::Lesson;
use greenwave_sim::measure::Report;
use greenwave_sim::network::{Control, JunctionId, LinkId, Use};
use greenwave_sim::plan::{Command, District, Plan, Shut, main_road};
use greenwave_sim::scenario::{Bundled, DISTRICTS};
use greenwave_sim::section::Tool;
use greenwave_sim::signal::{Programme, Runs};
use greenwave_sim::trial::run;
use greenwave_sim::wave::{along, approaches, road};

/// One thing to do to a road, or to the whole street it belongs to.
#[derive(Clone, Copy, PartialEq)]
enum What {
    Mark(Tool, bool),
    Shut(Shut, bool),
    /// Signals run so, and whether they know of buses.
    Runs(Runs, bool),
    /// Help at a crossing, and whether an island is added.
    Help(Guard, bool),
    /// Times worked out from those who came on the first day, at one signal or at all.
    WorkedOut(bool),
    /// So many seconds more green for one phase.
    Green(u32),
    /// A cycle as long as this.
    Cycle(u32),
    /// The larger road goes first, where nobody did or where there were signals.
    Signed,
    Unlit,
    /// A green wave along a whole road, one way.
    Wave,
    /// This limit for a whole street.
    Limit(u32),
}

/// A plan with one thing in it, and where that is.
struct Spot {
    link: LinkId,
    place: String,
    plan: Plan,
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
        ];
        let signals = [
            Self::WorkedOut(false),
            Self::WorkedOut(true),
            Self::Green(10),
            Self::Cycle(120),
            Self::Wave,
            Self::Unlit,
            Self::Signed,
            Self::Limit(30),
        ];
        marks
            .flatten()
            .chain(shut)
            .chain(runs)
            .chain(foot)
            .chain(signals)
            .collect()
    }

    fn name(self) -> String {
        let (name, whole) = match self {
            Self::Mark(tool, whole) => (tool.name(), whole),
            Self::Help(Guard::Zebra, false) => ("On foot: a zebra crossing", false),
            Self::Help(Guard::Zebra, true) => ("On foot: a zebra crossing with an island", false),
            Self::Help(..) => ("On foot: an island", false),
            Self::Shut(Shut::Lorries, whole) => ("Closed to lorries", whole),
            Self::Shut(Shut::Motors, whole) => ("Closed to cars and lorries", whole),
            Self::Shut(Shut::All, whole) => ("Closed to all", whole),
            Self::Runs(runs, buses) => {
                let buses = if buses { ", buses first" } else { "" };
                return format!("Signals: {runs:?}{buses}");
            }
            Self::WorkedOut(false) => ("Signals: times worked out", false),
            Self::WorkedOut(true) => ("Signals: times worked out at all of them", false),
            Self::Green(more) => return format!("Signals: {more} s more green for one phase"),
            Self::Cycle(cycle) => return format!("Signals: a cycle of {cycle} s"),
            Self::Wave => ("Signals: a green wave", false),
            Self::Unlit => ("Signals: off, the larger road first", false),
            Self::Signed => ("A priority road", false),
            Self::Limit(limit) => return format!("Limit: {limit} km/h, the street"),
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
            Self::Limit(limit) => {
                let links = network.street(link);
                let first = links.iter().min() == Some(&link);
                if !first || !road.for_cars() || district.limit(link) <= limit {
                    return None;
                }
                Some(plan.with(district, &Command::SetLimit { links, limit }))
            }
            _ => None,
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

    /// The plans with it done at `junction`. `came` is who came on the first day, in `span` seconds.
    fn plans_at(
        self,
        district: &Arc<District>,
        junction: JunctionId,
        (came, span): (&[u32], u64),
    ) -> Vec<Spot> {
        let network = &district.network;
        let arriving = &network.junctions[junction].arriving;
        let Some(link) = arriving.first().copied() else {
            return Vec::new();
        };
        let name = network.name(junction);
        let give = |control: Control, place: String| {
            let control = Some(control);
            let command = Command::SetControl { junction, control };
            let plan = Plan::default().with(district, &command).ok();
            let plan = plan.filter(|plan| *plan != Plan::default());
            plan.map(|plan| Spot { link, place, plan })
        };
        let first = Control::Priority {
            major: main_road(network, junction),
            halt: false,
        };
        let old = match (&district.controls[junction], self) {
            (Control::Signals(_), Self::Unlit) | (Control::RightFirst, Self::Signed) => {
                return give(first, name).into_iter().collect();
            }
            (Control::Signals(old), _) => old,
            _ => return Vec::new(),
        };
        let new = match self {
            Self::Runs(runs, buses) => {
                let goes = |link: &LinkId| !network.lines_on(*link).is_empty();
                if buses && !arriving.iter().any(goes) {
                    return Vec::new();
                }
                Programme {
                    runs,
                    buses,
                    ..old.clone()
                }
            }
            Self::WorkedOut(false) => district.worked_out(junction, old, came, span),
            Self::Cycle(cycle) => old.stretched(network, junction, cycle),
            Self::Green(more) => {
                let longer = (0..old.phases.len()).filter_map(|phase| {
                    let mut new = old.clone();
                    new.phases[phase].seconds += more;
                    let movements = network.junctions[junction].movements.iter().enumerate();
                    let mut from: Vec<String> = movements
                        .filter(|(index, _)| new.phases[phase].green & (1 << index) != 0)
                        .map(|(_, one)| {
                            let left = if one.left { " to the left" } else { "" };
                            format!("{}{left} ({})", network.link(one.from).name, one.from)
                        })
                        .collect();
                    from.dedup();
                    let from = from.join(", ");
                    give(Control::Signals(new), format!("{name}, for {from}"))
                });
                return longer.collect();
            }
            _ => return Vec::new(),
        };
        give(Control::Signals(new), name).into_iter().collect()
    }

    /// The one plan that touches every signal.
    fn everywhere(self, district: &Arc<District>, (came, span): (&[u32], u64)) -> Option<Spot> {
        if self != Self::WorkedOut(true) {
            return None;
        }
        let all = signals(district, &Plan::default());
        let mut plan = Plan::default();
        for (junction, old) in all {
            let new = district.worked_out(junction, &old, came, span);
            let control = Some(Control::Signals(new));
            let command = Command::SetControl { junction, control };
            plan = plan.with(district, &command).unwrap_or(plan);
        }
        let place = "every signal".into();
        (plan != Plan::default()).then_some(Spot {
            link: 0,
            place,
            plan,
        })
    }

    /// The green waves there can be, one for each direction of each road.
    fn waves(self, district: &Arc<District>) -> Vec<Spot> {
        let (mut spots, start) = (Vec::<Spot>::new(), Plan::default());
        if self != Self::Wave {
            return spots;
        }
        for (junction, _) in signals(district, &start) {
            for approach in approaches(district, &start, junction) {
                let road = road(district, &start, &approach);
                let plan = along(district, &start, &road)
                    .iter()
                    .fold(start.clone(), |plan, command| {
                        plan.with(district, command).unwrap_or(plan)
                    });
                let ends = [road[0].from, road[road.len() - 1].to];
                let [from, to] = ends.map(|end| district.network.name(end));
                let place = format!("{from} … {to}, {} signals", road.len() + 1);
                let link = road[0].links[0];
                if plan != start && spots.iter().all(|spot| spot.plan != plan) {
                    spots.push(Spot { link, place, plan });
                }
            }
        }
        spots
    }
}

struct Try {
    what: usize,
    spot: Spot,
    cost: u32,
    /// Seconds lost by each of all, of those who drive, cycle, go by bus and walk, more than before: on
    /// the days that pick, and on each of those that are told.
    picked: [f64; 5],
    told: Vec<[f64; 5]>,
}

impl Try {
    /// The mean on the days that are told, and its standard error.
    fn figure(&self, kind: usize) -> [f64; 2] {
        let days = self.told.len() as f64;
        let mean = self.told.iter().map(|day| day[kind]).sum::<f64>() / days;
        let off = self.told.iter().map(|day| (day[kind] - mean).powi(2));
        let error = (off.sum::<f64>() / (days - 1.0).max(1.0) / days).sqrt();
        [mean, error]
    }

    fn row(&self, has_picked: bool) -> String {
        let figures: Vec<[f64; 2]> = (0..5).map(|kind| self.figure(kind)).collect();
        let cells = figures
            .iter()
            .map(|[mean, error]| format!("{mean:+.1} ± {error:.1}"));
        let cells: Vec<String> = cells.collect();
        let better = self.told.iter().filter(|day| day[0] < 0.0).count();
        let holds = |[mean, error]: [f64; 2]| mean.abs() > 3.0 * error;
        let mut verdict = match (holds(figures[0]), figures[0][0] < 0.0) {
            (true, true) => "holds".to_owned(),
            (true, false) => "holds, a mistake".into(),
            (false, _) => "may be chance".into(),
        };
        // It may give to some what it takes from others.
        for (sign, word) in [(-1.0, "for"), (1.0, "against")] {
            let whom = ["cars", "bicycles", "riders", "people on foot"].into_iter();
            let whom = whom.zip(&figures[1..]);
            let whom = whom.filter(|(_, figure)| holds(**figure) && figure[0] * sign > 0.0);
            let whom: Vec<&str> = whom.map(|(name, _)| name).collect();
            if !whom.is_empty() {
                verdict += &format!("; {word} {}", whom.join(", "));
            }
        }
        let picked = if has_picked {
            format!("{:+.1}", self.picked[0])
        } else {
            "".into()
        };
        format!(
            "| | {} (link {}) | € {} | {picked} | {} | {better} of {} | {verdict} |",
            self.spot.place,
            self.spot.link,
            self.cost,
            cells.join(" | "),
            self.told.len()
        )
    }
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

/// Does `work` for each of `all` on so many threads.
fn each<T: Send>(all: Vec<T>, threads: u64, work: impl Fn(&mut T) + Sync) -> Vec<T> {
    let (all, done) = (Mutex::new(all), Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let Some(mut one) = all.lock().unwrap().pop() else {
                        return;
                    };
                    work(&mut one);
                    done.lock().unwrap().push(one);
                }
            });
        }
    });
    done.into_inner().unwrap()
}

/// Every plan there is with one of these tools in it, and how often each did not fit.
fn all_tries(
    district: &Arc<District>,
    tools: &[What],
    came: (&[u32], u64),
) -> (Vec<Try>, Vec<usize>) {
    let network = &district.network;
    let mut refused = vec![0; tools.len()];
    let mut work: Vec<Try> = Vec::new();
    for (index, what) in tools.iter().enumerate() {
        let mut spots: Vec<Spot> = Vec::new();
        let mut take = |link: LinkId, at: Option<f64>, plan: Option<Result<Plan, String>>| {
            let road = network.link(link);
            let own = road.lanes.iter().filter(|lane| lane.of == Use::Traffic);
            let place = format!(
                "{} before {}{}, {:.0} m, {} lanes",
                road.name,
                network.name(road.to),
                at.map_or(String::new(), |at| format!(", at {at:.0} m")),
                road.length,
                own.count()
            );
            match plan {
                Some(Ok(plan)) => spots.push(Spot { link, place, plan }),
                Some(Err(_)) => refused[index] += 1,
                None => {}
            }
        };
        for link in 0..network.links().len() {
            take(link, None, what.plan(district, link));
        }
        for (id, crossing) in network.paths.crossings.iter().enumerate() {
            let half = &crossing.halves[0];
            take(
                half.link,
                Some(half.at),
                what.plan_over(district, id, crossing),
            );
        }
        for junction in 0..network.junctions.len() {
            spots.extend(what.plans_at(district, junction, came));
        }
        spots.extend(what.waves(district));
        spots.extend(what.everywhere(district, came));
        work.extend(spots.into_iter().map(|spot| Try {
            what: index,
            cost: spot.plan.cost(district),
            spot,
            picked: [0.0; 5],
            told: Vec::new(),
        }));
    }
    (work, refused)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |at: usize| args[at].parse::<u64>().expect("FIRST LAST THREADS");
    let (first, last, threads) = (number(0), number(1), number(2));
    let mut hours = Hour::ALL.to_vec();
    let mut places: Vec<String> = Vec::new();
    let mut only: Vec<String> = Vec::new();
    let mut at: Vec<String> = Vec::new();
    let (mut keep, mut report) = (4, 24);
    let mut rest = args[3..].iter();
    while let Some(word) = rest.next() {
        let mut next = || rest.next().expect("a value").to_lowercase();
        match word.as_str() {
            "--hours" => {
                let wanted = next();
                hours.retain(|hour| wanted.contains(&hour.name().to_lowercase()));
            }
            "--only" => only = next().split(',').map(str::to_owned).collect(),
            "--at" => at = next().split(',').map(|one| one.trim().to_owned()).collect(),
            "--keep" => keep = next().parse().expect("how many places"),
            "--report" => report = next().parse().expect("how many days"),
            _ => places.push(word.clone()),
        }
    }
    if places.is_empty() {
        places = DISTRICTS.iter().map(|one| one.id.to_owned()).collect();
    }
    let picks = at.is_empty();
    // Days that pick are never among those that are told.
    let (picking, telling) = if picks {
        assert!(report > 1, "at least two days have to be told");
        (first..=last, last + 1..=last + report)
    } else {
        (first..=first, first..=last)
    };
    let mut tools = What::all();
    tools.retain(|what| {
        let name = what.name().to_lowercase();
        only.is_empty() || only.iter().any(|part| name.contains(part))
    });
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
        for hour in &hours {
            let demand = |seed| match lesson {
                Some(lesson) => lesson.demand(&district, seed),
                None => Arc::new(Demand::new(&district, *hour, seed, 1.0)),
            };
            // What is worked out is worked out from the day a player has.
            let day = demand(1);
            let came = run(&district, &day, Plan::default()).strain.came;
            let days = |seeds: std::ops::RangeInclusive<u64>| {
                let days = seeds.map(|seed| (demand(seed), [0.0; 5])).collect();
                let mut days = each(days, threads, |(demand, before)| {
                    *before = lost(&run(&district, demand, Plan::default()).report);
                });
                days.sort_by_key(|(demand, _)| demand.seed);
                days
            };
            let more = |(demand, before): &(Arc<Demand>, [f64; 5]), plan: &Plan| {
                let after = lost(&run(&district, demand, plan.clone()).report);
                std::array::from_fn::<f64, 5, _>(|kind| after[kind] - before[kind])
            };
            let (picking, telling) = (days(picking.clone()), days(telling.clone()));
            let (mut work, refused) = all_tries(&district, &tools, (&came, day.span));
            if !picks {
                work.retain(|one| {
                    let place = one.spot.place.to_lowercase();
                    let is_it = |at: &String| {
                        at.parse() == Ok(one.spot.link)
                            || at.split('+').all(|part| place.contains(part))
                    };
                    at.iter().any(is_it)
                });
            }
            let mut done = if picks {
                each(work, threads, |one| {
                    for day in &picking {
                        let more = more(day, &one.spot.plan);
                        for (sum, more) in one.picked.iter_mut().zip(more) {
                            *sum += more / picking.len() as f64;
                        }
                    }
                })
            } else {
                work
            };
            let by = |one: &Try| (one.what, one.spot.link, one.spot.place.clone());
            done.sort_by(|a, b| {
                let first = a
                    .what
                    .cmp(&b.what)
                    .then(a.picked[0].total_cmp(&b.picked[0]));
                first.then_with(|| by(a).cmp(&by(b)))
            });
            println!(
                "\n## {place}, {}, days {} to {}{}\n",
                hour.name(),
                telling[0].0.seed,
                telling[telling.len() - 1].0.seed,
                if picks {
                    format!(", picked on {first} to {last}")
                } else {
                    String::new()
                }
            );
            let mean = |kind: usize| {
                telling.iter().map(|day| day.1[kind]).sum::<f64>() / telling.len() as f64
            };
            println!(
                "As found: lost {:.0} s each, cars {:.0} s, bicycles {:.0} s, riders {:.0} s, on foot {:.0} s\n",
                mean(0),
                mean(1),
                mean(2),
                mean(3),
                mean(4)
            );
            println!(
                "| Tool | place | cost | where picked | all | cars | bicycles | riders | on foot | days better | for all; for whom |"
            );
            println!("| {} |", ["---"; 11].join(" | "));
            let mut kept: Vec<Try> = Vec::new();
            let mut lines: Vec<String> = Vec::new();
            for (index, what) in tools.iter().enumerate() {
                let mut of: Vec<Try> = done.extract_if(.., |one| one.what == index).collect();
                if of.is_empty() {
                    continue;
                }
                let mean = |kind: usize| {
                    of.iter().map(|one| one.picked[kind]).sum::<f64>() / of.len() as f64
                };
                let means: Vec<String> = (0..5).map(|kind| format!("{:+.1}", mean(kind))).collect();
                let better = of.iter().filter(|one| one.picked[0] < -0.2).count();
                lines.push(if picks {
                    format!(
                        "| **{}** | fits {} times, not {} times; better {better} times | where picked, on average | | {} | | |",
                        what.name(),
                        of.len(),
                        refused[index],
                        means.join(" | ")
                    )
                } else {
                    format!("| **{}** | | | | | | | | | | |", what.name())
                });
                if picks && of.len() > keep + 2 {
                    of.drain(keep..of.len() - 2);
                }
                kept.extend(of);
            }
            let mut kept = each(kept, threads, |one| {
                one.told = telling
                    .iter()
                    .map(|day| more(day, &one.spot.plan))
                    .collect();
            });
            kept.sort_by(|a, b| {
                let first = a.what.cmp(&b.what);
                first.then(a.figure(0)[0].total_cmp(&b.figure(0)[0]))
            });
            let mut line = lines.iter();
            let mut last = None;
            for one in &kept {
                if last != Some(one.what) {
                    println!("{}", line.next().expect("a line for each tool"));
                    last = Some(one.what);
                }
                println!("{}", one.row(picks));
            }
        }
    }
}
