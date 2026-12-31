//! What the game explains, in one place: the lessons, and a sentence for each way of running
//! traffic.

use greenwave_sim::foot::{Guard, Help};
use greenwave_sim::network::Control;
use greenwave_sim::plan::Shut;
use greenwave_sim::section::Tool;
use greenwave_sim::signal::Runs;

/// What a lesson says: before, what is wrong and what one can do about it; after, why it worked
/// and where the same is found in a real place.
pub struct Taught {
    pub id: &'static str,
    pub name: &'static str,
    pub before: &'static str,
    pub after: &'static str,
    /// Where a district of the game has a place for it, or that none has: only what held on forty days
    /// on which it was not picked (`--example tools -- … --at`).
    pub found: &'static str,
}

pub const LESSONS: [Taught; 14] = [
    Taught {
        id: "stop",
        name: "What a stop costs",
        before: "Mill Road has most of the traffic and as much green as Weir Lane. Whoever stops needs \
                 many seconds to be at speed again, a lorry most of all: click the signals and let \
                 Mill Road stop less often.",
        after: "The first cars of a green are slow, those behind them flow, one every two seconds. \
                Long greens on a busy road waste fewer starts.",
        found: "Try it in a district: Hammer Straße in the evening, Weseler Straße at Geiststraße: ten seconds more for Weseler Straße.",
    },
    Taught {
        id: "bend",
        name: "What a bend costs",
        before: "As many come along Quay Road as down Station Road, and both have the same green. But \
                 from Quay Road everybody has to turn. Click a car there to see what holds it, then \
                 share the green out again.",
        after: "A turn is a tight bend: whoever takes it is slow, and so are all behind. A road that \
                turns needs more green than one that goes straight on.",
        found: "Try it in a district: Kolde-Ring in the morning, Sperlichstraße into Weseler Straße. At midday and in the evening the same green is missing elsewhere.",
    },
    Taught {
        id: "first",
        name: "Who goes first",
        before: "Nobody has right of way here, so everybody slows down, though nearly all are on \
                 Orchard Road. Click the crossing and put up signs.",
        after: "A priority road keeps its speed, and the few from the side find their gaps. Where all \
                roads are as busy, right before left is fairer; where the main road has no gaps left, \
                it takes signals.",
        found: "The three districts have no place for it: tried at all their crossings, on many days, a priority road helped nowhere for sure.",
    },
    Taught {
        id: "count",
        name: "Count, then set",
        before: "Two crossings, and at each the long green is for the road where few come at this hour. Click \
                 each and press Work out: it counts who came from where and shares the green out by that.",
        after: "The cycle follows from how full the crossing is, the greens from who comes. Another \
                hour has other people: times that are right in the morning are wrong in the evening.",
        found: "Try it in a district: Eberstadt in the morning, Pfungstädter Straße at B 426: one signal, and the whole district gains. Or Hammer Straße in the evening, every signal.",
    },
    Taught {
        id: "wave",
        name: "The green wave",
        before: "In the morning all drive east along Bridge Road, and every signal stops them. Click \
                 the last signals in the east and press Wave beside those from the west.",
        after: "Each signal now turns green as those from the one before arrive. Those who come the \
                other way pay for it: a wave is worth it where one direction has most of the traffic.",
        found: "Try it in a district: Hammer Straße at midday, Hafenstraße from Friedrich-Ebert-Straße to Von-Steuben-Straße. Along Hammer Straße itself others pay what those in the wave gain.",
    },
    Taught {
        id: "night",
        name: "Signals that see",
        before: "A big crossing late in the day: a long round by the clock, and hardly anybody there. \
                 Click it and let the signals see who comes.",
        after: "Actuated signals skip whoever is not there and stay green while somebody comes. When \
                every road is full there is nothing to skip, and they are no better than good times.",
        found: "Try it in a district: every one of them at midday, most of all Kolde-Ring: Weseler Straße at Sperlichstraße.",
    },
    Taught {
        id: "full",
        name: "Room behind the line",
        before: "Two crossings with a short road between them. When it is full, green before it is \
                 worth nothing. Click the crossings and let the queues decide: Pressure.",
        after: "Max pressure gives green to whoever has most behind him and room before him, so the \
                short road does not fill up. Where roads are long it changes too often.",
        found: "Try it in a district: Kolde-Ring in the morning, Weseler Straße at Sperlichstraße. Actuated signals do nearly as well there, for less.",
    },
    Taught {
        id: "turn",
        name: "Room to wait",
        before: "Some turn left into Harbour Lane and wait for a gap, and all behind them wait along. \
                 Click Long Road west of the junction: it is wide enough for a short lane beside.",
        after: "Whoever has to wait now waits beside the others. Here the road had room for that; elsewhere \
                it takes parked cars' places, or there is none. Where few turn left it is wasted money.",
        found: "The three districts have no place for it: such a lane fits at few of their roads, and on many days it helped at none of them for sure.",
    },
    Taught {
        id: "cycle",
        name: "Who pays for a cycle lane",
        before: "Cars crawl behind the bicycles on their way up to the school. School Road has a second \
                 lane into town that could be theirs. Click its stretches: not everywhere is it to spare.",
        after: "On the long stretch the second lane was only comfort, and cars and bicycles gain. Before \
                the signals both lanes are full: taken there, the queue pays for the whole street.",
        found: "Try it in a district: Eberstadt at midday, B 426, the whole street: cars and bicycles gain. In the evening the second lane of Karlsruher Straße is not to spare.",
    },
    Taught {
        id: "shut",
        name: "Where does it go?",
        before: "Cars cut through Linden Street to pass the signals, and stand where the pupils cross. \
                 Close it to cars, and see where they are then. Closing alone will not do.",
        after: "The cars did not vanish: they came to the signals, which had green for fewer. A closed \
                street moves its traffic, and whoever closes it has to make room on the other road.",
        found: "Try it in a district: Eberstadt in the morning, Pfungstädter Straße before B 426, closed to lorries. Close Ostendstraße to cars in the evening, and those in the buses pay for it.",
    },
    Taught {
        id: "bus",
        name: "Forty at a red light",
        before: "Few drive along Hospital Road, so it has little green. But every three minutes a bus comes each way \
                 with some fifty people in it, and all of them wait at both crossings. Click the signals \
                 and let them know of the buses.",
        after: "The green waits a few seconds for a bus or comes early, and the cross street gets them \
                back afterwards. One signal alone sends the bus to the next red light. Where the \
                cross street is full, those seconds are missing there.",
        found: "Try it in a district: Hammer Straße in the evening, Weseler Straße at Geiststraße. In Kolde-Ring in the morning, Weseler Straße at Sperlichstraße, it is a mistake.",
    },
    Taught {
        id: "lane",
        name: "Past the queue",
        before: "Before the crossing Station Road has one lane, so on the stretch before that the queue \
                 stands on two, and the buses stand in it. Give them the lane at the kerb there. \
                 Then look at the times of the signals: who is still waiting?",
        after: "The same cars go through the signals as before, so their second lane was only room to \
                stand in. A bus lane pays where the queue is, not further out, and never where the \
                signals need every lane: there it takes green from all.",
        found: "Try it in a district: Eberstadt in the morning, Pfungstädter Straße from Görresstraße to Karlsruher Straße: it is those in the buses who gain. Hammer Straße in the evening, Weseler Straße before Geiststraße, is the mistake.",
    },
    Taught {
        id: "zebra",
        name: "Who stops for whom",
        before: "People on foot want to get over Church Street at three places, and there is money for one zebra \
                 crossing. Click the road, then *On foot*: it says how many cross and how long each of them \
                 waits for a gap.",
        after: "A gap over the whole road comes seldom when a car passes every four seconds. At a zebra \
                whoever drives stops instead, and loses a few seconds. It is worth its price where many cross; \
                in the quiet places the same money helps a handful.",
        found: "In the districts it helps only those on foot, by a second or less: Hammer Straße in the evening, Geiststraße before Goebenstraße, in the middle. Where Antoniusstraße comes in, drivers pay many times more.",
    },
    Taught {
        id: "island",
        name: "Half a road at a time",
        before: "From the stop to the school three hundred people an hour cross School Road each way, and a car comes \
                 every three seconds. A zebra crossing would let them over, but then the cars hardly ever \
                 go. The road is wide. Click it, then *On foot*.",
        after: "With an island one waits for two short gaps and not for one long one, and nobody has to \
                stop. A zebra crossing takes from those who drive, and the more so the more people come. An island \
                takes only room, two metres of it, which most roads do not have.",
        found: "In the districts it helps only those on foot, by half a second at most: Eberstadt at midday, Pfungstädter Straße before Marienburgstraße.",
    },
];

/// The words of a lesson.
#[must_use]
pub fn taught(id: &str) -> Option<(usize, &'static Taught)> {
    LESSONS.iter().enumerate().find(|(_, one)| one.id == id)
}

/// The button a way of running signals has.
#[must_use]
pub fn name(runs: Runs) -> &'static str {
    match runs {
        Runs::Fixed => "Fixed",
        Runs::Answers => "Actuated",
        Runs::Pressure => "Pressure",
    }
}

/// What a way of running signals does, and when it is good.
#[must_use]
pub fn runs(runs: Runs) -> &'static str {
    match runs {
        Runs::Fixed => {
            "Fixed times: every phase in its turn by the clock. Cheap, and the only way \
             neighbours can be timed to each other."
        }
        Runs::Answers => {
            "Traffic actuated: loops see who comes. A green stays while they do, up to its \
             time; phases nobody waits for are left out."
        }
        Runs::Pressure => {
            "Max pressure: the phase with most waiting before it and least room taken behind \
             it goes next."
        }
    }
}

/// The button that works times out, and what it does.
pub const WORK_OUT: &str = "Work out";
pub const WORKED_OUT: &str = "Works cycle and greens out from those who came in the hour as last \
     played (Webster's rule): right for that hour, not for a busier one.";

/// What signals do that know of the buses.
pub const BUSES_FIRST: &str = "A bus says that it comes, and its green waits for it or comes early, \
     once a cycle at most. Under Pressure it counts as many as ride in it. The cross street gives \
     the time.";

/// What helps people over a road, and whom it costs time.
#[must_use]
pub fn help(help: Help) -> &'static str {
    match (help.guard, help.island) {
        (Guard::Gap, false) => {
            "People wait for a gap over the whole road. One in five goes round rather than cross more \
             than a lane each way, or a fast road."
        }
        (Guard::Gap, true) => {
            "People cross in two parts and wait in the middle: two short gaps come sooner than one \
             long one. It takes two metres of the road."
        }
        (Guard::Zebra, false) => {
            "Whoever drives has to stop for those who want to cross. Nobody on foot waits, and where \
             many cross the queue grows."
        }
        (Guard::Zebra, true) => "Whoever drives has to stop, for one half of the road at a time.",
        (Guard::Button, _) => {
            "A signal of its own, which is red for the road after somebody pressed its button."
        }
    }
}

/// What the button does that sets a whole road.
pub const WAVE: &str = "A green wave: one cycle for all signals on this road, each turning green \
     as those from the one before arrive. The other direction pays.";

/// What a marking does, for whom, and who gives for it.
#[must_use]
pub fn tool(tool: Tool) -> &'static str {
    match tool {
        Tool::LeftLane => {
            "Those who turn left have the left lane for themselves, and nobody waits behind them. \
             All others share the lanes that are left."
        }
        Tool::ShortLeft => {
            "Before the junction a short lane for turning left, cut out of the width the road has. \
             It holds some seven cars: a longer queue still blocks the lane beside it."
        }
        Tool::CycleLanes => {
            "Bicycles get a lane at each kerb: nobody drives behind them any more, and they ride past \
             the queue. Where the road is narrow the cars' lanes shrink, and all drive slower."
        }
        Tool::CycleForCars => {
            "The lane at each kerb becomes one for bicycles. Where the other lanes cannot take the \
             cars, their queue grows."
        }
        Tool::BusLane => {
            "Buses get a lane in this direction and drive past the queue; whoever stands at a stop \
             stands in nobody's way. Bicycles without a lane of their own ride there too."
        }
        Tool::BusForCars => {
            "The lane at the kerb becomes one for buses. Worth it where a bus with forty people \
             stands in the queue of the cars; where few buses come, the queue only grows."
        }
        Tool::OneWayBicycles => {
            "Cars keep this direction only. What the others leave goes to bicycles, a lane at each \
             kerb and both ways. Whoever drove the other way takes another road."
        }
        Tool::OneWayCars => {
            "Cars keep this direction only and get the lanes of the other: more fit before the \
             signals. Whoever came the other way takes another road, and so do bicycles."
        }
        Tool::OneWay => {
            "Cars keep this direction only, on the lanes it had. Nobody gets the room, but the \
             signals have one road less to serve."
        }
        Tool::Turned => "The street goes the other way, for everybody who came this way before.",
        Tool::TwoWay => {
            "Both directions on the room there is. New ways open, and the signals have one road \
             more to serve."
        }
    }
}

/// What a closure does. It never keeps those out who have to get there.
#[must_use]
pub fn shut(shut: Option<Shut>) -> &'static str {
    match shut {
        None => "Everybody may come through.",
        Some(Shut::Lorries) => {
            "Lorries come through no more. They go by other roads, which have them from then on."
        }
        Some(Shut::Motors) => {
            "No car or lorry comes through. They do not vanish: look where they queue now. \
             Bicycles have it quiet."
        }
        Some(Shut::All) => "Nobody comes through, on a bicycle neither.",
    }
}

/// Who goes first where there are no signals.
#[must_use]
pub fn signs(control: &Control) -> &'static str {
    match control {
        Control::RightFirst => {
            "Right before left: all slow down and let whoever comes from the right go. Good \
             where few come from everywhere."
        }
        Control::Priority { halt: false, .. } => {
            "A priority road: it flows, and the others wait for a gap. Good where one road has \
             most of the traffic."
        }
        Control::Priority { halt: true, .. } => {
            "A priority road with stop signs: the others halt first, even if nobody comes."
        }
        Control::Signals(_) => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_lesson_has_its_words_in_the_order_they_are_taught() {
        let words: Vec<&str> = LESSONS.iter().map(|one| one.id).collect();
        let lessons = greenwave_sim::lesson::LESSONS.map(|lesson| lesson.id);
        assert_eq!(words, lessons);
    }
}
