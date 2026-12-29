//! What the game explains, in one place: a sentence for each way of running traffic.

use greenwave_sim::network::Control;
use greenwave_sim::signal::Runs;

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
