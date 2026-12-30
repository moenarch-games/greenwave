//! What the game explains, in one place: the lessons, and a sentence for each way of running
//! traffic.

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
    /// Where a district of the game has a place for it (`--example places`).
    pub found: &'static str,
}

pub const LESSONS: [Taught; 10] = [
    Taught {
        id: "stop",
        name: "What a stop costs",
        before: "Mill Road has most of the traffic and as much green as Weir Lane. Whoever stops needs \
                 many seconds to be at speed again, a lorry most of all: click the signals and let \
                 Mill Road stop less often.",
        after: "The first cars of a green are slow, those behind them flow, one every two seconds. \
                Long greens on a busy road waste fewer starts.",
        found: "Try it in a district: in Hammer Straße in the evening: Weseler Straße at Geiststraße.",
    },
    Taught {
        id: "bend",
        name: "What a bend costs",
        before: "As many come along Quay Road as down Station Road, and both have the same green. But \
                 from Quay Road everybody has to turn. Click a car there to see what holds it, then \
                 share the green out again.",
        after: "A turn is a tight bend: whoever takes it is slow, and so are all behind. A road that \
                turns needs more green than one that goes straight on.",
        found: "Try it in a district: in Kolde-Ring: from Sperlichstraße into Weseler Straße.",
    },
    Taught {
        id: "first",
        name: "Who goes first",
        before: "Nobody has right of way here, so everybody slows down, though nearly all are on \
                 Orchard Road. Click the crossing and put up signs.",
        after: "A priority road keeps its speed, and the few from the side find their gaps. Where all \
                roads are as busy, right before left is fairer; where the main road has no gaps left, \
                it takes signals.",
        found: "Try it in a district: in Kolde-Ring, a little: Sperlichstraße at Dunantstraße.",
    },
    Taught {
        id: "count",
        name: "Count, then set",
        before: "Two crossings with the same times and very different traffic. Click each and press \
                 Work out: it counts who came from where and shares the green out by that.",
        after: "The cycle follows from how full the crossing is, the greens from who comes. Another \
                hour has other people: times that are right in the morning are wrong in the evening.",
        found: "Try it in a district: in Hammer Straße: every signal, most of all in the evening.",
    },
    Taught {
        id: "wave",
        name: "The green wave",
        before: "In the morning all drive east along Bridge Road, and every signal stops them. Click \
                 the last signals in the east and press Wave beside those from the west.",
        after: "Each signal now turns green as those from the one before arrive. Those who come the \
                other way pay for it: a wave is worth it where one direction has most of the traffic.",
        found: "Try it in a district: in Hammer Straße: from Goebenstraße to Geiststraße.",
    },
    Taught {
        id: "night",
        name: "Signals that see",
        before: "A big crossing late in the day: a long round by the clock, and hardly anybody there. \
                 Click it and let the signals see who comes.",
        after: "Actuated signals skip whoever is not there and stay green while somebody comes. When \
                every road is full there is nothing to skip, and they are no better than good times.",
        found: "Try it in a district: in every district at midday; try Weseler Straße at Sperlichstraße.",
    },
    Taught {
        id: "full",
        name: "Room behind the line",
        before: "Two crossings with a short road between them. When it is full, green before it is \
                 worth nothing. Click the crossings and let the queues decide: Pressure.",
        after: "Max pressure gives green to whoever has most behind him and room before him, so the \
                short road does not fill up. Where roads are long it changes too often.",
        found: "Try it in a district: in Kolde-Ring in the morning: Weseler Straße at Sperlichstraße.",
    },
    Taught {
        id: "turn",
        name: "Room to wait",
        before: "Some turn left into Harbour Lane and wait for a gap, and all behind them wait along. \
                 Click Long Road west of the junction: it is wide enough for a short lane beside.",
        after: "Whoever has to wait now waits beside the others. Here the road had room for that; elsewhere \
                it takes parked cars' places, or there is none. Where few turn left it is wasted money.",
        found: "Try it in a district: in Hammer Straße in the morning: Hammer Straße before Jägerstraße.",
    },
    Taught {
        id: "cycle",
        name: "Who pays for a cycle lane",
        before: "Cars crawl behind the bicycles on their way up to the school. School Road has a second \
                 lane into town that could be theirs. Click its stretches: not everywhere is it to spare.",
        after: "On the long stretch the second lane was only comfort, and cars and bicycles gain. Before \
                the signals both lanes are full: taken there, the queue pays for the whole street.",
        found: "Try it in a district: in Eberstadt in the evening: Ostendstraße, then Karlsruher Straße.",
    },
    Taught {
        id: "shut",
        name: "Where does it go?",
        before: "Cars cut through Linden Street to pass the signals, and stand where the pupils cross. \
                 Close it to cars, and see where they are then. Closing alone will not do.",
        after: "The cars did not vanish: they came to the signals, which had green for fewer. A closed \
                street moves its traffic, and whoever closes it has to make room on the other road.",
        found: "Try it in a district: in Eberstadt in the evening: Ostendstraße before Eberstädter Straße.",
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
