//! How a road's width is shared out among lanes: what fits, and the markings an engineer knows.
//! A road is only so wide, so whatever one gets another gives.

use serde::{Deserialize, Serialize};

use crate::network::{Arrows, CYCLE_LANE, LANE, Lane, Link, LinkId, Network, Use};

/// No lane for cars is narrower. Interim, as all widths here: Q25 in the decision atlas.
pub const NARROWEST: f64 = 2.75;
/// In lanes narrower than this people slow down.
pub const EASY: f64 = 3.0;
/// The speed they slow down to, in metres a second: 40 km/h.
pub const SLOWED: f64 = 40.0 / 3.6;
/// The narrowest lane for bicycles.
pub const SLENDER: f64 = 1.5;
/// Metres of a short lane, where the road is long enough.
pub const SHORT: f64 = 45.0;
/// The shortest there is: two cars.
pub const SHORTEST: f64 = 14.0;

/// How the lanes of both directions of a road fit into it.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    /// The lanes of the link asked about and of the other direction, with their widths.
    pub lanes: [Vec<Lane>; 2],
    /// How wide each lane for cars is.
    pub each: f64,
    /// Metres of the road before the junctions where no car can be parked any more.
    pub unparked: f64,
}

/// How wide a lane for cars is where these share out what the road has.
fn share(room: f64, lanes: &[&Lane], bicycles: f64) -> f64 {
    let on_it = lanes.iter().filter(|lane| !lane.apart);
    let cars = on_it.clone().filter(|lane| lane.of != Use::Bicycles);
    let taken = on_it.filter(|lane| lane.of == Use::Bicycles).count() as f64 * bicycles;
    (room - taken) / cars.count().max(1) as f64
}

/// How wide each lane for cars is as the road was found.
#[must_use]
pub fn found_width(link: &Link, back: Option<&Link>) -> f64 {
    let lanes: Vec<&Lane> = [Some(link), back]
        .into_iter()
        .flatten()
        .flat_map(|link| &link.lanes)
        .collect();
    let on_it = share(link.room.wide - link.room.parked, &lanes, CYCLE_LANE);
    on_it.clamp(0.0, LANE)
}

/// Gives the lanes of a road their widths.
///
/// # Errors
///
/// Why they do not fit, in words for the player.
pub fn fit(link: &Link, back: Option<&Link>, wanted: [&[Lane]; 2]) -> Result<Fit, String> {
    let long = link.length;
    for lanes in wanted {
        if lanes.len() > 8 {
            return Err("no road has that many lanes".into());
        }
        for (index, lane) in lanes.iter().enumerate() {
            let Some(short) = lane.short else { continue };
            let last = index + 1 == lanes.len();
            if !last || index == 0 || lanes[index - 1].of != Use::Traffic || lane.of != Use::Traffic
            {
                return Err("a short lane lies at the left of one for cars".into());
            }
            if !(SHORTEST..=0.75 * long).contains(&short) {
                return Err("the road is too short for that lane".into());
            }
        }
    }
    let open = link.room.wide - link.room.parked;
    let found = found_width(link, back);
    let full: Vec<&Lane> = wanted
        .into_iter()
        .flatten()
        .filter(|lane| lane.short.is_none())
        .collect();
    let has_bicycles = full
        .iter()
        .any(|lane| lane.of == Use::Bicycles && !lane.apart);
    // Bicycles have a lane they can overtake in, unless cars would have to slow down for it.
    let mut bicycles = CYCLE_LANE;
    let mut each = share(open, &full, bicycles);
    if has_bicycles && each < EASY {
        bicycles = SLENDER;
        each = share(open, &full, bicycles).min(EASY);
    }
    let least = NARROWEST.min(found);
    let has_cars = full.iter().any(|lane| lane.of != Use::Bicycles);
    if has_cars && each < least - 1e-6 {
        return Err(format!(
            "the road is too narrow: {:.1} m are missing",
            (least - each) * full.iter().filter(|lane| lane.of != Use::Bicycles).count() as f64
        ));
    }
    // Before a junction a short lane takes the room of parked cars.
    let short = |lanes: &[Lane]| lanes.last().and_then(|lane| lane.short).unwrap_or(0.0);
    let shorts = wanted.map(short);
    let mut unparked = 0.0;
    for (index, lanes) in wanted.iter().enumerate() {
        if shorts[index] == 0.0 {
            continue;
        }
        let other = &wanted[1 - index];
        let meets = shorts[0] + shorts[1] > long;
        let here: Vec<&Lane> = lanes
            .iter()
            .chain(other.iter().filter(|lane| meets || lane.short.is_none()))
            .collect();
        if share(open, &here, SLENDER) >= NARROWEST - 1e-6 {
            continue;
        }
        let each = share(link.room.wide, &here, SLENDER);
        if each < NARROWEST - 1e-6 {
            let cars = here.iter().filter(|lane| lane.of != Use::Bicycles);
            return Err(format!(
                "the road is too narrow for one more lane: {:.1} m are missing",
                (NARROWEST - each) * cars.count() as f64
            ));
        }
        unparked += shorts[index];
    }
    let each = each.clamp(least.min(LANE), LANE);
    let lanes = wanted.map(|lanes| {
        let wide = |lane: &Lane| Lane {
            wide: match lane {
                Lane { apart: true, .. } => lane.wide,
                Lane { short: Some(_), .. } => NARROWEST,
                _ if lane.of == Use::Bicycles => bicycles,
                _ => each,
            },
            ..*lane
        };
        lanes.iter().map(wide).collect()
    });
    Ok(Fit {
        lanes,
        each,
        unparked,
    })
}

/// Whether two lists of lanes are used alike, however wide the lanes are.
#[must_use]
pub fn is_same(a: &[Lane], b: &[Lane]) -> bool {
    let use_of = |lane: &Lane| (lane.of, lane.arrows, lane.apart, lane.short);
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| use_of(a) == use_of(b))
}

/// A marking: the lanes that some links get.
pub type Marks = Vec<(LinkId, Vec<Lane>)>;

/// The arrows the lanes for cars of a link have, painted or not.
fn painted(network: &Network, link: LinkId) -> Vec<Lane> {
    let lanes = network.link(link).lanes.iter().enumerate();
    lanes
        .map(|(index, lane)| Lane {
            arrows: (lane.of == Use::Traffic).then(|| network.arrows(link, index)),
            ..*lane
        })
        .collect()
}

/// Whether those who turn left leave a link by a lane nobody else is in.
#[must_use]
pub fn has_left(network: &Network, link: LinkId) -> bool {
    let only = Arrows {
        left: true,
        ..Arrows::default()
    };
    let mut lanes = network.link(link).car_lanes();
    lanes.any(|lane| network.arrows(link, lane) == only)
}

/// The link's leftmost lane for those who turn left alone, the others for all who do not.
#[must_use]
pub fn left_lane(network: &Network, link: LinkId) -> Option<Marks> {
    let ways = network.ways(link);
    let road = network.link(link);
    let full: Vec<usize> = road.full_lanes().collect();
    if full.len() < 2 || !ways.left || !(ways.through || ways.right) || has_left(network, link) {
        return None;
    }
    let mut lanes = painted(network, link);
    let last = full[full.len() - 1];
    for lane in &full {
        let arrows = lanes[*lane].arrows.get_or_insert_default();
        arrows.left = *lane == last;
        if *lane == last {
            (arrows.through, arrows.right) = (false, false);
        }
    }
    // Who loses his lane goes from the next one.
    let before = lanes[full[full.len() - 2]].arrows.get_or_insert_default();
    before.through |= ways.through;
    before.right |= ways.right && !ways.through;
    if full.len() == 2 {
        before.right |= ways.right;
    }
    Some(vec![(link, lanes)])
}

/// A short lane for those who turn left, beside the lanes there are.
#[must_use]
pub fn short_left(network: &Network, link: LinkId) -> Option<Marks> {
    let ways = network.ways(link);
    if !ways.left || !(ways.through || ways.right) || has_left(network, link) {
        return None;
    }
    let mut lanes = painted(network, link);
    let last = network.link(link).full_lanes().next_back()?;
    if last + 1 != lanes.len() {
        return None;
    }
    for lane in lanes.iter_mut().filter(|lane| lane.of == Use::Traffic) {
        let arrows = lane.arrows.get_or_insert_default();
        arrows.left = false;
    }
    let arrows = lanes[last].arrows.get_or_insert_default();
    if !arrows.through && !arrows.right {
        (arrows.through, arrows.right) = (ways.through, !ways.through && ways.right);
    }
    let long = network.link(link).length;
    lanes.push(Lane {
        arrows: Some(Arrows {
            left: true,
            ..Arrows::default()
        }),
        short: Some(SHORT.min((0.6 * long).floor())),
        ..Lane::plain(Use::Traffic)
    });
    Some(vec![(link, lanes)])
}

/// A lane for bicycles at the kerb of a link, beside the lanes for cars.
#[must_use]
pub fn cycle_lane(network: &Network, link: LinkId) -> Option<Marks> {
    let road = network.link(link);
    let has_own = road.lanes.iter().any(|lane| lane.of == Use::Bicycles);
    if !road.cycling || has_own || !road.for_cars() {
        return None;
    }
    let mut lanes = road.lanes.clone();
    lanes.insert(0, Lane::plain(Use::Bicycles));
    Some(vec![(link, lanes)])
}

/// The same, in place of the cars' lane at the kerb.
#[must_use]
pub fn cycle_lane_for_cars(network: &Network, link: LinkId) -> Option<Marks> {
    let road = network.link(link);
    let full: Vec<usize> = road.full_lanes().collect();
    if full.len() < 2 {
        return None;
    }
    let mut marks = cycle_lane(network, link)?;
    let lanes = &mut marks[0].1;
    // What the lost lane was for, the next one is for as well.
    let gone = lanes.remove(1 + full[0]);
    if let (Some(gone), Some(arrows)) = (gone.arrows, &mut lanes[1 + full[0]].arrows) {
        arrows.right |= gone.right;
        arrows.through |= gone.through;
        arrows.left |= gone.left;
    }
    Some(marks)
}

/// The first of these markings that fits on both directions of a road at once, or on `link` alone
/// where the other direction has no need of it.
#[must_use]
pub fn both_ways(
    network: &Network,
    link: LinkId,
    marking: fn(&Network, LinkId) -> Option<Marks>,
) -> Option<Marks> {
    let back = network.link(link).opposite;
    let mut marks = marking(network, link).unwrap_or_default();
    marks.extend(
        back.and_then(|back| marking(network, back))
            .into_iter()
            .flatten(),
    );
    (!marks.is_empty()).then_some(marks)
}

/// The markings a road can be given, each by its name in the panels and tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tool {
    /// The leftmost lane for turning left alone.
    LeftLane,
    /// A short lane for turning left before the junction.
    ShortLeft,
    /// Lanes for bicycles on both sides, beside the lanes for cars.
    CycleLanes,
    /// The same, each in place of a lane for cars.
    CycleForCars,
}

impl Tool {
    pub const ALL: [Self; 4] = [
        Self::LeftLane,
        Self::ShortLeft,
        Self::CycleLanes,
        Self::CycleForCars,
    ];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::LeftLane => "Left lane for turning left only",
            Self::ShortLeft => "A short lane for turning left",
            Self::CycleLanes => "Cycle lanes",
            Self::CycleForCars => "Cycle lanes for a car lane",
        }
    }

    /// Whether it marks both directions of a road, so that a whole street can have it.
    #[must_use]
    pub fn is_for_streets(self) -> bool {
        matches!(self, Self::CycleLanes | Self::CycleForCars)
    }

    /// The lanes a road gets by it, if there is anything for it to do.
    #[must_use]
    pub fn marks(self, network: &Network, link: LinkId) -> Option<Marks> {
        match self {
            Self::LeftLane => left_lane(network, link),
            Self::ShortLeft => short_left(network, link),
            Self::CycleLanes => both_ways(network, link, cycle_lane),
            Self::CycleForCars => both_ways(network, link, cycle_lane_for_cars),
        }
    }
}

/// What a road's new lanes took from those who used it before, each in a few words.
#[must_use]
pub fn taken(found: &Link, now: &Link) -> Vec<String> {
    let mut taken = Vec::new();
    let count = |link: &Link, of: Use| {
        let full = link.lanes.iter().filter(|lane| lane.short.is_none());
        full.filter(|lane| lane.of == of).count()
    };
    let (cars, left) = (count(found, Use::Traffic), count(now, Use::Traffic));
    if left < cars {
        let lanes = if cars - left == 1 { "lane" } else { "lanes" };
        taken.push(format!("cars lose {} {lanes} of {cars}", cars - left));
    }
    if now.narrowed {
        let wide = now.full_lanes().map(|lane| now.lanes[lane].wide);
        let wide = wide.fold(f64::MAX, f64::min);
        taken.push(format!("lanes of {wide:.2} m: nobody drives over 40 km/h"));
    }
    if now.pinched[1].is_some() && found.room.parked > 0.0 {
        taken.push("nobody parks beside the short lane".into());
    }
    if count(now, Use::Bicycles) < count(found, Use::Bicycles) {
        taken.push("bicycles lose their lane".into());
    }
    taken
}
