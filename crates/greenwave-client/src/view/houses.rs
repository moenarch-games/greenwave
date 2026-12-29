//! Houses from their outlines: walls of storeys, and roofs with a ridge, a hip, a point or a
//! parapet.

use std::collections::BTreeMap;

use glam::{DVec2, Vec2, Vec3};
use greenwave_sim::geometry::{area, side, within};
use greenwave_sim::scenery::{Building, Roof, Style};

use super::mold::{
    Mold, chance, counter_clockwise, doubled, grown, pick, placed, seed, triangles, uneven,
};
use crate::kit::{BAY, BAYS, Kit, ROWS};
use crate::ui::rgb;

/// The houses of a part of the district, one mesh for each material.
#[derive(Default)]
pub struct Block {
    pub walls: Mold,
    pub tiles: Mold,
    pub flat: Mold,
}

/// How far roofs reach over their walls.
const EAVES: f64 = 0.35;
/// How high a parapet stands over a flat roof, and how thick it is.
const PARAPET: f64 = 0.55;
const COPING: f64 = 0.32;

const PLASTER: [u32; 10] = [
    0xf4f1e8, 0xefe6d2, 0xe9dcc0, 0xf2efe9, 0xe6d3b8, 0xdfe0dc, 0xf0dfc2, 0xe8cdb0, 0xd9dfe2,
    0xe9e2cf,
];
const BRICK: [u32; 4] = [0xffffff, 0xf2dccf, 0xe2c8bc, 0xfff0dc];
const TILES: [u32; 10] = [
    0xa8674f, 0x9c5d48, 0xb0745c, 0x935846, 0x855a4a, 0x7a5a4c, 0x676260, 0x5c5f64, 0x716c67,
    0x8b6a58,
];
const BITUMEN: [u32; 5] = [0x8f8f8b, 0xa3a29c, 0x7d7f80, 0xb1aea4, 0x93998f];

struct Page<'a> {
    kit: &'a Kit,
}

/// How high a wall goes: its storeys to the eaves, and the parapet over them.
#[derive(Clone, Copy)]
struct Storeys {
    eaves: f64,
    top: f64,
    floors: u32,
}

/// A wall's look: the rows for its foot, its middle and what has no window.
struct Dress {
    door: &'static str,
    foot: &'static str,
    upper: &'static str,
    top: &'static str,
    blank: &'static str,
    tint: Vec3,
}

fn row(name: &str) -> f32 {
    ROWS.iter().position(|row| *row == name).unwrap_or(0) as f32
}

fn dress(house: &Building, middle: DVec2, floors: u32) -> Dress {
    let own = seed(middle);
    // Neighbours are often of one time and one material.
    let quarter = uneven(middle, 140.0, 11) * 0.7 + chance(own, 1) * 0.3;
    let plaster = |salt| {
        house
            .wall
            .map_or_else(|| pick(&PLASTER, chance(own, salt)), rgb)
    };
    let is_brick = house.wall.is_none() && house.is_brick.unwrap_or(quarter > 0.52);
    let plain = |door, foot, upper, top, blank| Dress {
        door,
        foot,
        upper,
        top,
        blank,
        tint: plaster(2),
    };
    let in_brick = || Dress {
        door: "brick-ground",
        foot: "brick",
        upper: "brick",
        top: "brick",
        blank: "brick-blank",
        tint: pick(&BRICK, chance(own, 3)),
    };
    match house.style {
        Style::House | Style::Flats if is_brick => in_brick(),
        Style::House => plain(
            "plaster-ground",
            "plaster",
            "plaster",
            "plaster",
            "plaster-blank",
        ),
        Style::Flats if floors > 3 && chance(own, 4) > 0.35 => {
            plain("plaster-ground", "slab", "slab", "slab", "plaster-blank")
        }
        Style::Flats => plain(
            "plaster-ground",
            "plaster",
            "plaster",
            "plaster",
            "plaster-blank",
        ),
        Style::Office if chance(own, 5) > 0.6 => plain("shop", "glass", "glass", "glass", "glass"),
        Style::Office => plain("shop", "office", "office", "office", "plaster-blank"),
        Style::Shop => plain("shop", "shop", "office", "office", "plaster-blank"),
        Style::School if is_brick => Dress {
            foot: "school",
            upper: "school",
            top: "school",
            tint: rgb(0xf0dcc8),
            ..in_brick()
        },
        Style::School => plain("school", "school", "school", "school", "plaster-blank"),
        Style::Hall => plain("shed", "shed", "shed", "shed-light", "shed"),
        Style::Church => plain("church", "church", "church", "church", "church"),
        Style::Garage => plain(
            "garage",
            "plaster-blank",
            "plaster-blank",
            "plaster-blank",
            "plaster-blank",
        ),
    }
}

/// An edge whichever way round, to the decimetre.
fn edge(a: DVec2, b: DVec2) -> [i64; 4] {
    let part = |at: DVec2| [(at.x * 10.0).round() as i64, (at.y * 10.0).round() as i64];
    let (a, b) = (part(a), part(b));
    let (low, high) = if a < b { (a, b) } else { (b, a) };
    [low[0], low[1], high[0], high[1]]
}

/// All houses, by squares of `cell` metres.
pub fn build(kit: &Kit, houses: &[Building], cell: f64) -> BTreeMap<(i64, i64), Block> {
    // How high the houses on either side of a wall are.
    let mut shared: BTreeMap<[i64; 4], Vec<f64>> = BTreeMap::new();
    for house in houses {
        let ring = &house.outline;
        for (index, a) in ring.iter().enumerate() {
            let key = edge(*a, ring[(index + 1) % ring.len()]);
            shared.entry(key).or_default().push(house.height);
        }
    }
    let page = Page { kit };
    let mut blocks: BTreeMap<(i64, i64), Block> = BTreeMap::new();
    for house in houses {
        let middle = area(&house.outline).1;
        let key = (middle / cell).floor().as_i64vec2();
        let block = blocks.entry((key.x, key.y)).or_default();
        page.house(block, house, middle, &shared);
    }
    blocks
}

impl Page<'_> {
    fn house(
        &self,
        block: &mut Block,
        house: &Building,
        middle: DVec2,
        shared: &BTreeMap<[i64; 4], Vec<f64>>,
    ) {
        let ring = counter_clockwise(&house.outline);
        let own = seed(middle);
        let floors = (house.height / BAY).round().clamp(1.0, 60.0) as u32;
        let dress = dress(house, middle, floors);
        let next = |index: usize| ring[(index + 1) % ring.len()];
        // The lower of two houses has no wall to be seen where they touch.
        let party: Vec<bool> = (0..ring.len())
            .map(|index| {
                let heights = &shared[&edge(ring[index], next(index))];
                heights.len() > 1
            })
            .collect();
        let hidden = |index: usize| {
            let heights = &shared[&edge(ring[index], next(index))];
            party[index]
                && heights.iter().copied().fold(0.0, f64::max) <= house.height + 0.1
                && heights.iter().copied().fold(f64::MAX, f64::min) >= house.height - 0.1
        };
        let front = (0..ring.len())
            .filter(|index| !party[*index])
            .max_by(|a, b| {
                let long = |index: usize| ring[index].distance(next(index));
                long(*a).total_cmp(&long(*b))
            });
        let is_flat = house.roof == Roof::Flat;
        let is_small = house.style == Style::Garage;
        let top = house.height + if is_flat && !is_small { PARAPET } else { 0.0 };
        let storeys = Storeys {
            eaves: house.height,
            top,
            floors,
        };
        for index in 0..ring.len() {
            if hidden(index) {
                continue;
            }
            let (a, b) = (ring[index], next(index));
            self.wall(block, [a, b], storeys, &dress, own ^ index as u64, {
                if party[index] {
                    Face::Blank
                } else if front == Some(index) {
                    Face::Front
                } else {
                    Face::Side
                }
            });
        }
        for yard in &house.yards {
            let mut yard = counter_clockwise(yard);
            yard.reverse();
            for (index, a) in yard.iter().enumerate() {
                let b = yard[(index + 1) % yard.len()];
                self.wall(
                    block,
                    [*a, b],
                    storeys,
                    &dress,
                    own ^ index as u64,
                    Face::Side,
                );
            }
        }
        let cover = |choices: &[u32]| {
            house.cover.map_or_else(
                || {
                    pick(
                        choices,
                        uneven(middle, 90.0, 12) * 0.5 + chance(own, 6) * 0.5,
                    )
                },
                rgb,
            )
        };
        let is_pitched = house.yards.is_empty() && ring.len() <= 24;
        match house.roof {
            Roof::Pointed if is_pitched => {
                let color = cover(&TILES);
                let wide = area(&ring).0.sqrt();
                let rise = wide
                    * if house.style == Style::Church {
                        1.8
                    } else {
                        0.4
                    };
                self.pointed(block, &ring, house.height, rise, color);
            }
            Roof::Gabled | Roof::Hipped if is_pitched => {
                let along = party_line(&ring, &party);
                let color = cover(&TILES);
                let slope = match house.style {
                    Style::House => 0.80,
                    Style::Church => 1.3,
                    Style::Hall => 0.28,
                    _ => 0.62,
                };
                let parts = parts(&ring, &party, 3);
                let is_whole = parts.len() == 1;
                for (part, sides) in &parts {
                    let hipped = house.roof == Roof::Hipped && !party.contains(&true);
                    self.ridged(
                        block,
                        part,
                        sides,
                        house.height,
                        slope,
                        hipped,
                        along,
                        color,
                        &dress,
                    );
                }
                if is_whole && house.is_home && chance(own, 7) > 0.35 {
                    self.chimney(block, &ring, house.height, slope, own);
                }
            }
            Roof::Leaning if is_pitched => {
                let color = cover(&BITUMEN);
                self.leaning(block, &ring, house.height, color, &dress);
            }
            _ => self.flat(block, house, &ring, own, cover(&BITUMEN), is_small),
        }
    }

    /// A wall from the ground to `top`, whose storeys end at `eaves`.
    fn wall(
        &self,
        block: &mut Block,
        [a, b]: [DVec2; 2],
        Storeys { eaves, top, floors }: Storeys,
        dress: &Dress,
        own: u64,
        face: Face,
    ) {
        let long = a.distance(b);
        if long < 0.05 {
            return;
        }
        let bays = (long / BAY).round().max(1.0);
        let is_blank = face == Face::Blank || long < 1.9;
        // The door stands in the second of four bays.
        let first = match face {
            Face::Front => 1 + BAYS - ((bays as u32).saturating_sub(1) / 2) % 4,
            _ => (chance(own, 8) * BAYS as f32) as u32,
        };
        let us = [
            first as f32,
            first as f32 + if is_blank { long / BAY } else { bays } as f32,
        ]
        .map(|bay| bay / BAYS as f32);
        let high = eaves / f64::from(floors);
        let mut quad = |low: f64, high: f64, name: &str, part: [f32; 2], shade: [f32; 2]| {
            // Half a texel off the neighbouring rows.
            let v = |part: f32| (row(name) + 0.006 + part * 0.988) / ROWS.len() as f32;
            let (low, high) = (low as f32, high as f32);
            block.walls.face(&[
                (
                    placed(a, low),
                    Vec2::new(us[0], v(part[1])),
                    dress.tint * shade[0],
                ),
                (
                    placed(b, low),
                    Vec2::new(us[1], v(part[1])),
                    dress.tint * shade[0],
                ),
                (
                    placed(b, high),
                    Vec2::new(us[1], v(part[0])),
                    dress.tint * shade[1],
                ),
                (
                    placed(a, high),
                    Vec2::new(us[0], v(part[0])),
                    dress.tint * shade[1],
                ),
            ]);
        };
        // Less sky reaches the foot of a wall.
        let shade = |up: f64| 0.72 + 0.28 * (up / 7.0).min(1.0) as f32;
        for floor in 0..floors {
            let name = match (is_blank, floor, face) {
                (true, ..) => dress.blank,
                (_, 0, Face::Front) => dress.door,
                (_, 0, _) => dress.foot,
                _ if floor + 1 == floors => dress.top,
                _ => dress.upper,
            };
            let low = f64::from(floor) * high;
            quad(
                low,
                low + high,
                name,
                [0.0, 1.0],
                [shade(low), shade(low + high)],
            );
        }
        if top > eaves {
            quad(eaves, top, dress.blank, [0.1, 0.3], [0.96, 1.0]);
        }
    }

    fn slope(&self, up: DVec2, across: f64, steep: f64) -> Vec2 {
        // Courses run level: down the slope the texture goes down.
        let repeat = self.kit.tiles.repeat;
        Vec2::new(
            (up.x / repeat) as f32,
            (across * (1.0 + steep * steep).sqrt() / repeat) as f32,
        )
    }

    /// A roof with a ridge over the middle of `ring`, the way it is longest or, between neighbours,
    /// from one to the other. `free` says which of its edges have nothing behind them.
    #[allow(clippy::too_many_arguments)]
    fn ridged(
        &self,
        block: &mut Block,
        ring: &[DVec2],
        free: &[bool],
        eaves: f64,
        slope: f64,
        is_hipped: bool,
        along: Option<DVec2>,
        color: Vec3,
        dress: &Dress,
    ) {
        let (ahead, center, half) = frame(ring, along);
        let out = side(ahead);
        let slope = slope.min(6.0 / half.y.max(0.1));
        let rise = |at: DVec2| {
            let from = at - center;
            let across = slope * (half.y - from.dot(out).abs());
            if is_hipped {
                across.min(slope * 1.15 * (half.x - from.dot(ahead).abs()))
            } else {
                across
            }
        };
        let wide = grown(ring, |edge| if free[edge] { EAVES } else { 0.0 });
        let mut plane = |cuts: &[(DVec2, f64)], down: DVec2| {
            let mut part = wide.clone();
            for (normal, limit) in cuts {
                part = clipped(&part, center, *normal, *limit);
            }
            if part.len() < 3 || doubled(&part) < 0.05 {
                return;
            }
            for corner in triangles(&part, &[]) {
                block.tiles.face(&corner.map(|index| {
                    let at = part[index];
                    let from = at - center;
                    let uv =
                        self.slope(DVec2::new(from.dot(side(down)), 0.0), from.dot(down), slope);
                    (placed(at, (eaves + rise(at)) as f32), uv, color)
                }));
            }
        };
        if is_hipped {
            // Four planes meet on lines on which a corner is as far from one side as from the other.
            let steep = 1.15;
            let ends = half.x * steep - half.y;
            for hand in [out, -out] {
                plane(
                    &[
                        (-hand, 0.0),
                        (ahead * steep - hand, ends),
                        (-ahead * steep - hand, ends),
                    ],
                    hand,
                );
            }
            for end in [ahead, -ahead] {
                plane(
                    &[
                        (-end, 0.0),
                        (out - end * steep, -ends),
                        (-out - end * steep, -ends),
                    ],
                    end,
                );
            }
        } else {
            plane(&[(-out, 0.0)], out);
            plane(&[(out, 0.0)], -out);
            // The walls below the two ends.
            let v = |part: f32| (row(dress.blank) + 0.1 + part * 0.8) / ROWS.len() as f32;
            for (index, a) in ring.iter().enumerate() {
                let b = ring[(index + 1) % ring.len()];
                let (from, to) = ((*a - center).dot(out), (b - center).dot(out));
                let mut points = vec![(*a, rise(*a)), (b, rise(b))];
                if from * to < 0.0 {
                    let ridge = a.lerp(b, from / (from - to));
                    points.push((ridge, rise(ridge)));
                }
                if points.iter().all(|(_, up)| *up < 0.15) {
                    continue;
                }
                let mut corners = vec![(*a, 0.0), (b, 0.0)];
                corners.extend([points[1]]);
                corners.extend(points.get(2));
                corners.extend([points[0]]);
                corners.dedup_by(|a, b| a.0.distance(b.0) < 0.01 && (a.1 - b.1).abs() < 0.01);
                if corners.len() < 3 {
                    continue;
                }
                let most = slope * half.y;
                let corners: Vec<_> = corners
                    .into_iter()
                    .map(|(at, up)| {
                        let u = (at.distance(*a) / BAY) as f32 / BAYS as f32;
                        let share = 1.0 - (up / most.max(3.0)) as f32;
                        (
                            placed(at, (eaves + up.max(0.0)) as f32),
                            Vec2::new(u, v(share)),
                            dress.tint,
                        )
                    })
                    .collect();
                block.walls.face(&corners);
            }
        }
    }

    fn pointed(&self, block: &mut Block, ring: &[DVec2], eaves: f64, rise: f64, color: Vec3) {
        let ring = grown(ring, |_| EAVES * 0.7);
        let peak = area(&ring).1;
        for (index, a) in ring.iter().enumerate() {
            let b = ring[(index + 1) % ring.len()];
            let way = (b - *a).normalize_or(DVec2::X);
            let far = (peak - *a).dot(-side(way)).max(0.1);
            let steep = rise / far;
            let up =
                |at: DVec2, down: f64| self.slope(DVec2::new((at - *a).dot(way), 0.0), down, steep);
            block.tiles.face(&[
                (placed(*a, eaves as f32), up(*a, far), color),
                (placed(b, eaves as f32), up(b, far), color),
                (placed(peak, (eaves + rise) as f32), up(peak, 0.0), color),
            ]);
        }
    }

    fn leaning(&self, block: &mut Block, ring: &[DVec2], eaves: f64, color: Vec3, dress: &Dress) {
        let (ahead, center, half) = frame(ring, None);
        let out = side(ahead);
        let up = |at: DVec2| eaves + 0.14 * ((at - center).dot(out) + half.y);
        let repeat = self.kit.flat.repeat as f32;
        for corner in triangles(ring, &[]) {
            block.flat.face(&corner.map(|index| {
                let at = placed(ring[index], up(ring[index]) as f32);
                (at, Vec2::new(at.x, at.z) / repeat, color)
            }));
        }
        let v = (row(dress.blank) + 0.5) / ROWS.len() as f32;
        for (index, a) in ring.iter().enumerate() {
            let b = ring[(index + 1) % ring.len()];
            let corner =
                |at: DVec2, up: f64| (placed(at, up as f32), Vec2::new(0.1, v), dress.tint);
            if up(*a).max(up(b)) > eaves + 0.05 {
                block.walls.face(&[
                    corner(*a, eaves),
                    corner(b, eaves),
                    corner(b, up(b)),
                    corner(*a, up(*a)),
                ]);
            }
        }
    }

    /// Gravel behind a parapet, with what stands on large roofs.
    fn flat(
        &self,
        block: &mut Block,
        house: &Building,
        ring: &[DVec2],
        own: u64,
        color: Vec3,
        is_small: bool,
    ) {
        let up = house.height as f32;
        let repeat = self.kit.flat.repeat;
        let whole = doubled(ring) / 2.0;
        let inner = grown(ring, |_| -COPING);
        let is_sound = !is_small
            && doubled(&inner) / 2.0 > whole * 0.5
            && doubled(&inner) / 2.0 < whole
            && inner.iter().all(|at| within(ring, *at));
        if !is_sound {
            let up = up + if is_small { 0.0 } else { PARAPET as f32 };
            block.flat.sheet(ring, &house.yards, up, repeat, |_| color);
            return;
        }
        let top = up + PARAPET as f32;
        let coping = rgb(0xc3c2bd);
        for index in 0..ring.len() {
            let next = (index + 1) % ring.len();
            let laid = |at: DVec2| Vec2::new((at.x / repeat) as f32, (at.y / repeat) as f32);
            let corner = |at: DVec2, up: f32, color: Vec3| (placed(at, up), laid(at), color);
            block.flat.face(&[
                corner(ring[index], top, coping),
                corner(ring[next], top, coping),
                corner(inner[next], top, coping),
                corner(inner[index], top, coping),
            ]);
            block.flat.face(&[
                corner(inner[next], up, color * 0.55),
                corner(inner[index], up, color * 0.55),
                corner(inner[index], top, coping * 0.8),
                corner(inner[next], top, coping * 0.8),
            ]);
        }
        block
            .flat
            .sheet(&inner, &house.yards, up, repeat, |_| color);
        if whole < 260.0 {
            return;
        }
        // Lifts, vents and machines.
        let (ahead, center, half) = frame(ring, None);
        let count = ((whole / 350.0) as u64).clamp(1, 14);
        for index in 0..count {
            let part = |salt| f64::from(chance(own ^ (index << 8), salt)) * 1.5 - 0.75;
            let at = center + ahead * half.x * part(20) + side(ahead) * half.y * part(21);
            let (long, wide) = if index == 0 {
                (4.2, 3.0)
            } else {
                (2.2 + part(22), 1.5)
            };
            let reach = [ahead, -ahead, side(ahead), side(-ahead)].map(|way| at + way * 3.2);
            if reach
                .iter()
                .all(|at| within(ring, *at) && house.yards.iter().all(|yard| !within(yard, *at)))
            {
                let high = if index == 0 { 2.4 } else { 1.1 };
                block
                    .flat
                    .block(at, ahead, long, wide, [up, up + high], rgb(0xb9bbba));
            }
        }
    }

    fn chimney(&self, block: &mut Block, ring: &[DVec2], eaves: f64, slope: f64, own: u64) {
        let (ahead, center, half) = frame(ring, None);
        let part = f64::from(chance(own, 9)) - 0.5;
        let at = center + ahead * half.x * part + side(ahead) * half.y * 0.22;
        if within(ring, at) {
            let ridge = eaves + slope.min(6.0 / half.y.max(0.1)) * half.y;
            let up = [eaves as f32, ridge as f32 + 0.6];
            block.flat.block(at, ahead, 0.7, 0.55, up, rgb(0xa06a55));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Face {
    /// With the door.
    Front,
    Side,
    /// Against a neighbour.
    Blank,
}

/// The box around a ring that lies along one of its edges and is the smallest, or lies along `along`:
/// its long way, its middle and half its extent.
fn frame(ring: &[DVec2], along: Option<DVec2>) -> (DVec2, DVec2, DVec2) {
    let extent = |ahead: DVec2| {
        let out = side(ahead);
        let (low, high) = ring
            .iter()
            .fold((DVec2::MAX, DVec2::MIN), |(low, high), at| {
                let at = DVec2::new(at.dot(ahead), at.dot(out));
                (low.min(at), high.max(at))
            });
        let middle = (low + high) / 2.0;
        (ahead, ahead * middle.x + out * middle.y, (high - low) / 2.0)
    };
    if let Some(along) = along {
        return extent(along);
    }
    let edges = (0..ring.len()).map(|index| ring[(index + 1) % ring.len()] - ring[index]);
    let best = edges
        .filter(|edge| edge.length() > 0.5)
        .map(|edge| extent(edge.normalize()))
        .min_by(|a, b| (a.2.x * a.2.y).total_cmp(&(b.2.x * b.2.y)));
    let (ahead, middle, half) = best.unwrap_or_else(|| extent(DVec2::X));
    if half.x >= half.y {
        (ahead, middle, half)
    } else {
        (side(ahead), middle, DVec2::new(half.y, half.x))
    }
}

/// The way from one neighbour to the other, if there is one.
fn party_line(ring: &[DVec2], party: &[bool]) -> Option<DVec2> {
    let edges = (0..ring.len()).filter(|index| party[*index]);
    let longest = edges
        .map(|index| ring[(index + 1) % ring.len()] - ring[index])
        .max_by(|a, b| a.length().total_cmp(&b.length()))?;
    (longest.length() > 5.0).then(|| side(longest.normalize()))
}

/// The part of a ring for which `normal` times the way from `center` is at most `limit`.
fn clipped(ring: &[DVec2], center: DVec2, normal: DVec2, limit: f64) -> Vec<DVec2> {
    let over = |at: DVec2| (at - center).dot(normal) - limit;
    let mut kept = Vec::new();
    for (index, a) in ring.iter().enumerate() {
        let b = ring[(index + 1) % ring.len()];
        let (here, there) = (over(*a), over(b));
        if here <= 0.0 {
            kept.push(*a);
        }
        if (here < 0.0 && there > 0.0) || (here > 0.0 && there < 0.0) {
            kept.push(a.lerp(b, here / (here - there)));
        }
    }
    kept
}

type Part = (Vec<DVec2>, Vec<bool>);

/// A bent outline cut into parts that are nearly boxes, each with which of its edges are free.
fn parts(ring: &[DVec2], party: &[bool], depth: u32) -> Vec<Part> {
    let free: Vec<bool> = party.iter().map(|party| !party).collect();
    split(ring.to_vec(), free, depth)
}

fn split(ring: Vec<DVec2>, free: Vec<bool>, depth: u32) -> Vec<Part> {
    let (_, _, half) = frame(&ring, None);
    let whole = doubled(&ring) / 2.0;
    if depth == 0 || whole > 0.80 * 4.0 * half.x * half.y {
        return vec![(ring, free)];
    }
    // From every corner that points inward, on along either of its edges to the other side: the
    // shortest such cut.
    let count = ring.len();
    let mut best: Option<(f64, usize, usize, DVec2)> = None;
    for index in 0..count {
        let (before, at, after) = (
            ring[(index + count - 1) % count],
            ring[index],
            ring[(index + 1) % count],
        );
        if (at - before).perp_dot(after - at) > -0.3 {
            continue;
        }
        for way in [
            (at - before).normalize_or_zero(),
            (at - after).normalize_or_zero(),
        ] {
            for other in 0..count {
                let (c, d) = (ring[other], ring[(other + 1) % count]);
                if other == index || (other + 1) % count == index {
                    continue;
                }
                let edge = d - c;
                let bottom = way.perp_dot(edge);
                if bottom.abs() < 1e-6 {
                    continue;
                }
                let far = (c - at).perp_dot(edge) / bottom;
                let part = (c - at).perp_dot(way) / bottom;
                if far > 0.5 && (0.0..=1.0).contains(&part) && best.is_none_or(|best| far < best.0)
                {
                    best = Some((far, index, other, at + way * far));
                }
            }
        }
    }
    let Some((_, from, onto, at)) = best else {
        return vec![(ring, free)];
    };
    // From the corner on to the cut's end, and from there back to the corner.
    let walk = |from: usize, to: usize| {
        let mut points = Vec::new();
        let mut index = from;
        loop {
            points.push(index);
            if index == to {
                return points;
            }
            index = (index + 1) % count;
        }
    };
    let mut one: Part = (Vec::new(), Vec::new());
    for index in walk(from, onto) {
        one.0.push(ring[index]);
        one.1.push(free[index]);
    }
    one.0.push(at);
    one.1.push(false);
    let mut two: Part = (vec![at], vec![free[onto]]);
    for index in walk((onto + 1) % count, from) {
        two.0.push(ring[index]);
        two.1.push(free[index]);
    }
    if let Some(last) = two.1.last_mut() {
        *last = false;
    }
    [one, two]
        .into_iter()
        .filter(|(ring, _)| doubled(ring) > 2.0)
        .flat_map(|(ring, free)| split(ring, free, depth - 1))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bent_house_gets_a_roof_over_every_wing() {
        let ring: Vec<DVec2> = [
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 8.0),
            (8.0, 8.0),
            (8.0, 20.0),
            (0.0, 20.0),
        ]
        .map(DVec2::from)
        .to_vec();
        let parts = parts(&ring, &[false; 6], 3);
        assert_eq!(parts.len(), 2);
        let covered: f64 = parts.iter().map(|(ring, _)| doubled(ring) / 2.0).sum();
        assert!((covered - (160.0 + 96.0)).abs() < 1e-6, "{covered}");
        // The cut itself has the other wing behind it.
        assert!(
            parts
                .iter()
                .all(|(_, free)| free.iter().filter(|free| !**free).count() == 1)
        );
    }

    #[test]
    fn a_ridge_runs_the_long_way_or_from_neighbour_to_neighbour() {
        let ring = [(0.0, 0.0), (6.0, 0.0), (6.0, 12.0), (0.0, 12.0)].map(DVec2::from);
        assert!(frame(&ring, None).0.y.abs() > 0.99);
        let along = party_line(&ring, &[false, true, false, true]).unwrap();
        assert!(along.x.abs() > 0.99, "across the shared walls");
        assert!(party_line(&ring, &[false; 4]).is_none());
    }

    #[test]
    fn half_a_ring_is_cut_off_at_the_ridge() {
        let ring = [(0.0, 0.0), (6.0, 0.0), (6.0, 12.0), (0.0, 12.0)].map(DVec2::from);
        let half = clipped(&ring, DVec2::new(3.0, 6.0), DVec2::X, 0.0);
        assert!((doubled(&half) / 2.0 - 36.0).abs() < 1e-9);
    }
}
