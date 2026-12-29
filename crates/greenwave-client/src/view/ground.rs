//! What lies on the ground beside the roads and grows on it: lawns, fields, woods, water, paths,
//! rails and trees.

use glam::{DVec2, Vec3};
use greenwave_sim::geometry::{along, area, length, nearest, side, within};
use greenwave_sim::network::{Class, Network};
use greenwave_sim::scenery::{Cover, Item, Style, Trace};

use super::mold::{Mold, chance, seed, uneven};
use crate::kit::Kit;
use crate::ui::rgb;

/// The edge of a cell of [`Taken`].
const CELL: f64 = 2.0;
/// The most trees of a district.
const TREES: usize = 7_000;

/// What takes up the ground, so that no tree stands on a road.
#[derive(Clone)]
pub struct Taken {
    low: DVec2,
    size: [usize; 2],
    cells: Vec<bool>,
}

impl Taken {
    pub fn new(low: DVec2, high: DVec2) -> Self {
        let size = ((high - low) / CELL).ceil().max(DVec2::ONE);
        let size = [size.x as usize, size.y as usize];
        Self {
            low,
            size,
            cells: vec![false; size[0] * size[1]],
        }
    }

    fn cell(&self, at: DVec2) -> Option<usize> {
        let at = (at - self.low) / CELL;
        let inside =
            at.x >= 0.0 && at.y >= 0.0 && at.x < self.size[0] as f64 && at.y < self.size[1] as f64;
        inside.then(|| at.y as usize * self.size[0] + at.x as usize)
    }

    /// Whether something is there already, or beyond the edge.
    #[must_use]
    pub fn is_taken(&self, at: DVec2) -> bool {
        self.cell(at).is_none_or(|cell| self.cells[cell])
    }

    /// Whether nothing is within `reach` metres.
    #[must_use]
    pub fn is_free(&self, at: DVec2, reach: f64) -> bool {
        let steps = (reach / CELL).ceil() as i32;
        (-steps..=steps).all(|x| {
            (-steps..=steps).all(|y| {
                let off = DVec2::new(f64::from(x), f64::from(y)) * CELL;
                off.length() > reach + CELL / 2.0 || !self.is_taken(at + off)
            })
        })
    }

    pub fn take(&mut self, at: DVec2, reach: f64) {
        let steps = (reach / CELL).ceil() as i32;
        for x in -steps..=steps {
            for y in -steps..=steps {
                let off = DVec2::new(f64::from(x), f64::from(y)) * CELL;
                if off.length() <= reach + CELL / 2.0
                    && let Some(cell) = self.cell(at + off)
                {
                    self.cells[cell] = true;
                }
            }
        }
    }

    pub fn take_path(&mut self, path: &[DVec2], reach: f64) {
        let long = length(path);
        let mut at = 0.0;
        while at <= long {
            self.take(along(path, at).0, reach);
            at += CELL;
        }
    }

    pub fn take_ring(&mut self, ring: &[DVec2]) {
        each_within(ring, CELL, |at| self.take(at, 0.0));
        let mut round = ring.to_vec();
        round.extend(ring.first());
        self.take_path(&round, 0.5);
    }
}

/// The places of a grid of `step` metres that lie within a ring.
fn each_within(ring: &[DVec2], step: f64, mut found: impl FnMut(DVec2)) {
    let (low, high) = ring
        .iter()
        .fold((DVec2::MAX, DVec2::MIN), |(low, high), at| {
            (low.min(*at), high.max(*at))
        });
    let mut y = (low.y / step).floor() * step + step / 2.0;
    while y <= high.y {
        // Where the row enters and leaves the ring.
        let mut cuts: Vec<f64> = (0..ring.len())
            .filter_map(|index| {
                let (a, b) = (ring[index], ring[(index + 1) % ring.len()]);
                ((a.y > y) != (b.y > y)).then_some((b.x - a.x) * (y - a.y) / (b.y - a.y) + a.x)
            })
            .collect();
        cuts.sort_by(f64::total_cmp);
        for pair in cuts.as_chunks::<2>().0 {
            let mut x = (pair[0] / step).floor() * step + step / 2.0;
            while x < pair[1] {
                if x >= pair[0] {
                    found(DVec2::new(x, y));
                }
                x += step;
            }
        }
        y += step;
    }
}

/// How high a cover lies over the open ground: over those that are named before it.
fn lift(cover: Cover) -> f32 {
    0.010 + 0.008 * cover as u8 as f32
}
/// Paths and yards lie over all covers.
const PATH_UP: f32 = 0.140;

/// The meshes of the ground, one for each material.
#[derive(Default)]
pub struct Ground {
    pub grass: Mold,
    pub asphalt: Mold,
    pub paving: Mold,
    /// Without a texture: rails, walls and hedges.
    pub plain: Mold,
    pub water: Mold,
}

/// The colour of open ground at a place. The grass of the kit is green already.
fn meadow(at: DVec2) -> Vec3 {
    let wide = uneven(at, 260.0, 1);
    let near = uneven(at, 45.0, 2);
    let dry = rgb(0xf6e9c6);
    let lush = rgb(0xdfeccb);
    lush.lerp(dry, wide * 0.6 + near * 0.4) * (0.90 + 0.18 * near)
}

pub fn build(kit: &Kit, network: &Network, [low, high]: [DVec2; 2]) -> Ground {
    let mut ground = Ground::default();
    lie_of_the_land(kit, &mut ground.grass, low, high);
    let scenery = &network.plain.scenery;
    for piece in &scenery.areas {
        let up = lift(piece.cover);
        let own = seed(piece.outline[0]);
        let shade = 0.93 + 0.14 * chance(own, 3);
        let grass = kit.grass.repeat;
        let mut green = |repeat: f64, value: u32| {
            let color = rgb(value) * shade;
            ground
                .grass
                .sheet(&piece.outline, &piece.holes, up, repeat, |at| {
                    color * (0.92 + 0.16 * uneven(at, 60.0, 4))
                });
        };
        match piece.cover {
            Cover::Homes => green(grass, 0xf0ead6),
            Cover::Grass => green(grass, 0xe6f2cc),
            Cover::Park => green(grass, 0xd6ecc0),
            Cover::Meadow => green(grass * 1.7, 0xf2ecc0),
            Cover::Scrub => green(grass * 0.7, 0xb9c79a),
            Cover::Wood => green(grass * 0.7, 0x9aa67e),
            Cover::Field => green(
                grass * 2.0,
                [0xf5e2b0, 0xe9e6ae, 0xd8c49a, 0xe2efb4][(own % 4) as usize],
            ),
            Cover::Allotments => green(grass * 0.5, 0xdcdcae),
            Cover::Pitch => green(grass * 0.6, 0xc6eab8),
            Cover::Works => green(grass, 0xe6dfd2),
            Cover::Parking => {
                let color = rgb(0x8b8d8e) * shade;
                ground
                    .asphalt
                    .sheet(&piece.outline, &piece.holes, up, kit.asphalt.repeat, |_| {
                        color
                    });
            }
            Cover::Rails | Cover::Sand => {
                let color = rgb(if piece.cover == Cover::Sand {
                    0xe6d3a4
                } else {
                    0x9d958a
                }) * shade;
                ground
                    .asphalt
                    .sheet(&piece.outline, &piece.holes, up, 5.0, |_| color);
            }
            Cover::Square => {
                let color = rgb(0xd2cdc3) * shade;
                ground
                    .paving
                    .sheet(&piece.outline, &piece.holes, up, kit.paving.repeat, |_| {
                        color
                    });
            }
            Cover::Water => {
                ground
                    .water
                    .sheet(&piece.outline, &piece.holes, up, 18.0, |_| Vec3::ONE);
            }
        }
    }
    for way in &scenery.ways {
        let path = &way.path;
        let strip = |mold: &mut Mold, wide: f64, up: f32, repeat: f64, color: u32| {
            mold.band(path, [-wide / 2.0, wide / 2.0], up, repeat, rgb(color));
        };
        match way.trace {
            Trace::Drive => strip(
                &mut ground.asphalt,
                3.6,
                PATH_UP,
                kit.asphalt.repeat,
                0x8f9090,
            ),
            Trace::Footway => strip(
                &mut ground.paving,
                1.9,
                PATH_UP + 0.004,
                kit.paving.repeat,
                0xcfcabf,
            ),
            Trace::Track => strip(&mut ground.asphalt, 2.4, PATH_UP - 0.004, 6.0, 0xc9b590),
            Trace::Stream => strip(&mut ground.water, 3.2, lift(Cover::Water), 18.0, 0xffffff),
            Trace::Rail => rail(&mut ground, path),
            Trace::Hedge => wall(&mut ground.plain, path, 0.9, 1.4, 0x4f6a30),
            Trace::Wall => wall(&mut ground.plain, path, 0.3, 1.5, 0xa49e92),
        }
    }
    ground
}

/// The open ground: fine around the roads, coarse beyond, and nowhere of one colour.
fn lie_of_the_land(kit: &Kit, mold: &mut Mold, low: DVec2, high: DVec2) {
    const COARSE: f64 = 400.0;
    let low = (low / COARSE).floor() * COARSE;
    let high = (high / COARSE).ceil() * COARSE;
    let mut grid = |low: DVec2, high: DVec2, step: f64, is_left_out: &dyn Fn(DVec2) -> bool| {
        let count = ((high - low) / step).round().as_uvec2();
        let first = mold.0.positions.len() as u32;
        for y in 0..=count.y {
            for x in 0..=count.x {
                let at = low + DVec2::new(f64::from(x), f64::from(y)) * step;
                let repeat = kit.grass.repeat;
                mold.0.positions.push(super::placed(at, 0.0));
                mold.0.normals.push(Vec3::Y);
                mold.0.uvs.push((at / repeat).as_vec2());
                mold.0.colors.push(meadow(at).extend(1.0));
            }
        }
        for y in 0..count.y {
            for x in 0..count.x {
                let middle = low + DVec2::new(f64::from(x) + 0.5, f64::from(y) + 0.5) * step;
                if !is_left_out(middle) {
                    let a = first + y * (count.x + 1) + x;
                    let (b, c, d) = (a + 1, a + count.x + 1, a + count.x + 2);
                    mold.0.indices.extend([a, b, d, a, d, c]);
                }
            }
        }
    };
    grid(low, high, 20.0, &|_| false);
    let far = DVec2::splat(COARSE * 14.0);
    grid(low - far, high + far, COARSE, &|at| {
        at.cmpgt(low).all() && at.cmplt(high).all()
    });
}

/// Ballast with sleepers and two rails.
fn rail(ground: &mut Ground, path: &[DVec2]) {
    let plain = &mut ground.plain;
    ground
        .asphalt
        .band(path, [-1.7, 1.7], PATH_UP + 0.008, 5.0, rgb(0x8d857a));
    let long = length(path);
    let mut at = 0.4;
    while at < long {
        let (middle, to) = along(path, at);
        let out = side(to);
        let sleeper = [middle - out * 1.25, middle + out * 1.25];
        plain.band(&sleeper, [-0.13, 0.13], PATH_UP + 0.03, 1.0, rgb(0x6d6257));
        at += 1.3;
    }
    for hand in [-0.72, 0.72] {
        plain.band(
            path,
            [hand - 0.07, hand + 0.07],
            PATH_UP + 0.10,
            1.0,
            rgb(0xb0b3b5),
        );
    }
}

fn wall(mold: &mut Mold, path: &[DVec2], thick: f64, high: f32, color: u32) {
    for pair in path.windows(2) {
        let way = pair[1] - pair[0];
        if way.length() > 0.2 {
            let middle = (pair[0] + pair[1]) / 2.0;
            mold.block(
                middle,
                way.normalize(),
                way.length() + thick,
                thick,
                [0.0, high],
                rgb(color),
            );
        }
    }
}

/// Something that stands somewhere: which model, where, how it is turned and how large it is.
#[derive(Clone, Copy, Debug)]
pub struct Planted {
    pub name: &'static str,
    pub at: DVec2,
    pub to: DVec2,
    pub scale: f32,
    pub tint: Vec3,
}

const LEAFY: [&str; 4] = ["tree.linden", "tree.maple", "tree.birch", "tree.young"];

/// Marks what takes up the ground and gives the trees and bushes that stand on the rest.
pub fn plant(network: &Network, taken: &mut Taken) -> Vec<Planted> {
    let scenery = &network.plain.scenery;
    for house in &network.plain.buildings {
        taken.take_ring(&house.outline);
    }
    for link in network.links() {
        let beside = if link.class == Class::Cycleway {
            1.0
        } else {
            3.2
        };
        taken.take_path(&link.path, link.kerb + beside);
    }
    for turn in &network.turns {
        taken.take_path(&turn.path, 3.5);
    }
    for way in &scenery.ways {
        let reach = match way.trace {
            Trace::Drive | Trace::Rail | Trace::Stream => 2.2,
            _ => 1.0,
        };
        taken.take_path(&way.path, reach);
    }
    for piece in &scenery.areas {
        if matches!(
            piece.cover,
            Cover::Water
                | Cover::Pitch
                | Cover::Parking
                | Cover::Square
                | Cover::Rails
                | Cover::Sand
        ) {
            taken.take_ring(&piece.outline);
        }
    }
    let mut trees: Vec<Planted> = Vec::new();
    let grow = |trees: &mut Vec<Planted>, at: DVec2, name: &'static str, scale: f32| {
        let own = seed(at);
        let turn = f64::from(chance(own, 31)) * std::f64::consts::TAU;
        let warm = chance(own, 32);
        trees.push(Planted {
            name,
            at,
            to: DVec2::from_angle(turn),
            scale: scale * (0.82 + 0.36 * chance(own, 33)),
            tint: Vec3::new(0.86 + 0.30 * warm, 0.92 + 0.14 * chance(own, 34), 0.86),
        });
    };
    let filled: Vec<Vec<DVec2>> = network
        .junctions
        .iter()
        .filter_map(|one| super::streets::filled(network, one, &|_| 0.5))
        .collect();
    // Those on the map stand where it says, but for islands that are asphalt here.
    let on_road = |at: DVec2| {
        let links = network.links().iter().filter(|link| link.for_cars());
        let mut paths = links
            .map(|link| (&link.path, link.kerb))
            .chain(network.turns.iter().map(|turn| (&turn.path, 3.0)));
        let is_on = paths.any(|(path, half)| {
            let long = length(path);
            path[0].distance(at) < long + half + 1.0 && nearest(path, at).0 < half + 0.6
        });
        is_on || filled.iter().any(|ring| within(ring, at))
    };
    for thing in &scenery.things {
        if thing.item == Item::Tree && !on_road(thing.at) {
            let own = chance(seed(thing.at), 35);
            // A row in a street is of one kind.
            let kind = uneven(thing.at, 160.0, 36) * 0.8 + own * 0.2;
            let name = LEAFY[((kind * 3.3) as usize).min(2)];
            grow(
                &mut trees,
                thing.at,
                if own < 0.12 { "tree.young" } else { name },
                0.80,
            );
            taken.take(thing.at, 2.0);
        }
    }
    for piece in &scenery.areas {
        let (step, share) = match piece.cover {
            Cover::Wood => (7.5, 0.9),
            Cover::Scrub => (4.5, 0.75),
            Cover::Park => (17.0, 0.5),
            Cover::Allotments => (9.0, 0.5),
            Cover::Grass | Cover::Meadow => (26.0, 0.22),
            Cover::Works => (19.0, 0.35),
            _ => continue,
        };
        let conifers = piece.cover == Cover::Wood;
        each_within(&piece.outline, step, |at| {
            let own = seed(at);
            let off = DVec2::new(f64::from(chance(own, 41)), f64::from(chance(own, 42))) - 0.5;
            let at = at + off * step * 0.8;
            if trees.len() >= TREES
                || chance(own, 43) > share
                || !taken.is_free(at, 1.5)
                || piece.holes.iter().any(|hole| within(hole, at))
            {
                return;
            }
            let kind = chance(own, 44);
            let (name, scale) = match piece.cover {
                Cover::Scrub if kind < 0.85 => {
                    (["bush-1", "bush-2"][(kind * 40.0) as usize % 2], 1.2)
                }
                Cover::Allotments if kind < 0.6 => ("bush-1", 0.9),
                Cover::Allotments | Cover::Scrub => ("tree.young", 0.8),
                _ if conifers && uneven(at, 70.0, 45) > 0.62 => (
                    ["tree.pine", "tree.spruce"][(kind * 40.0) as usize % 2],
                    1.0,
                ),
                _ => (LEAFY[((kind * 4.0) as usize).min(3)], 0.95),
            };
            grow(&mut trees, at, name, scale);
            taken.take(at, 1.0);
        });
    }
    // Gardens and yards behind the houses.
    for house in &network.plain.buildings {
        if !matches!(house.style, Style::House | Style::Flats) {
            continue;
        }
        let (floor, middle) = area(&house.outline);
        let own = seed(middle);
        let reach = floor.sqrt() / 2.0;
        for index in 0..4_u64 {
            let angle = f64::from(chance(own ^ index, 51)) * std::f64::consts::TAU;
            let at = middle
                + DVec2::from_angle(angle)
                    * (reach + 4.0 + 13.0 * f64::from(chance(own ^ index, 52)));
            if trees.len() >= TREES || !taken.is_free(at, 2.0) {
                continue;
            }
            let kind = chance(own ^ index, 53);
            let (name, scale) = match kind {
                k if k < 0.34 => ("bush-1", 1.0),
                k if k < 0.52 => ("bush-2", 1.0),
                k if k < 0.76 => ("tree.young", 0.85),
                k if k < 0.84 => ("tree.spruce", 0.65),
                k if k < 0.93 => ("tree.maple", 0.62),
                _ => ("tree.birch", 0.62),
            };
            grow(&mut trees, at, name, scale);
            taken.take(at, 1.5);
        }
    }
    trees
}

/// The road a place belongs to: which link, how far along it, and how far off.
pub fn at_road(network: &Network, at: DVec2, most: f64) -> Option<(usize, f64, f64)> {
    let mut best: Option<(usize, f64, f64)> = None;
    for (id, link) in network.links().iter().enumerate() {
        if !link.for_cars() {
            continue;
        }
        let limit = best.map_or(most, |best| best.2);
        let near = link
            .path
            .iter()
            .fold(f64::MAX, |near, point| near.min(point.distance(at)));
        if near > limit + link.length {
            continue;
        }
        let (apart, along) = nearest(&link.path, at);
        if apart < limit {
            best = Some((id, along, apart));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_taken_is_neither_free_nor_is_what_lies_beside_it() {
        let mut taken = Taken::new(DVec2::splat(-50.0), DVec2::splat(50.0));
        taken.take_ring(&[(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)].map(DVec2::from));
        assert!(taken.is_taken(DVec2::splat(10.0)));
        assert!(!taken.is_free(DVec2::new(-3.0, 10.0), 5.0));
        assert!(taken.is_free(DVec2::new(-20.0, 10.0), 5.0));
        assert!(
            taken.is_taken(DVec2::splat(80.0)),
            "beyond the edge nothing stands"
        );
    }

    #[test]
    fn a_grid_fills_a_ring_and_nothing_else() {
        let ring = [
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 4.0),
            (4.0, 4.0),
            (4.0, 10.0),
            (0.0, 10.0),
        ]
        .map(DVec2::from);
        let mut count = 0;
        each_within(&ring, 1.0, |at| {
            assert!(within(&ring, at));
            count += 1;
        });
        assert_eq!(count, 64);
    }
}
