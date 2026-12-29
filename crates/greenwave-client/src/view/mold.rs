//! Meshes under construction. The simulation's north is the picture's negative z.

use glam::{DVec2, Vec2, Vec3};
use greenwave_sim::geometry::side;
use render_engine::mesh::MeshData;

use crate::ui::rgb;

/// Where a place of the simulation is in the picture, `up` metres over the ground.
#[must_use]
pub fn placed(at: DVec2, up: f32) -> Vec3 {
    Vec3::new(at.x as f32, up, -at.y as f32)
}

/// A number from 0 up to 1 that always is the same for the same thing.
#[must_use]
pub fn chance(of: u64, salt: u64) -> f32 {
    let mut value = of
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add(salt.wrapping_mul(0xd1b5_4a32_d192_ed03));
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((value ^ (value >> 31)) >> 40) as f32 / (1_u64 << 24) as f32
}

/// A number for a place.
#[must_use]
pub fn seed(at: DVec2) -> u64 {
    let part = |value: f64| (value * 10.0).round() as i64 as u64;
    part(at.x).wrapping_mul(0x1_0000_01b3) ^ part(at.y)
}

/// Uneven from place to place, smoothly, from 0 to 1; `wide` metres from one value to the next.
#[must_use]
pub fn uneven(at: DVec2, wide: f64, salt: u64) -> f32 {
    let at = at / wide;
    let cell = at.floor();
    let part = (at - cell).as_vec2();
    let part = part * part * (Vec2::splat(3.0) - 2.0 * part);
    let corner = |x: f64, y: f64| chance(seed((cell + DVec2::new(x, y)) * 7.0), salt);
    let low = corner(0.0, 0.0) + (corner(1.0, 0.0) - corner(0.0, 0.0)) * part.x;
    let high = corner(0.0, 1.0) + (corner(1.0, 1.0) - corner(0.0, 1.0)) * part.x;
    low + (high - low) * part.y
}

/// One of the `choices`.
#[must_use]
pub fn pick(choices: &[u32], chance: f32) -> Vec3 {
    let index = (chance * choices.len() as f32) as usize;
    rgb(choices[index.min(choices.len() - 1)])
}

/// Doubled and signed: positive where the ring runs counter-clockwise.
#[must_use]
pub fn doubled(ring: &[DVec2]) -> f64 {
    (0..ring.len())
        .map(|index| ring[index].perp_dot(ring[(index + 1) % ring.len()]))
        .sum()
}

#[must_use]
pub fn counter_clockwise(ring: &[DVec2]) -> Vec<DVec2> {
    let mut ring = ring.to_vec();
    if doubled(&ring) < 0.0 {
        ring.reverse();
    }
    ring
}

/// Cuts a ring with holes into triangles, counter-clockwise, as indices into the points of the ring
/// and then of the holes.
#[must_use]
pub fn triangles(ring: &[DVec2], holes: &[Vec<DVec2>]) -> Vec<[usize; 3]> {
    let points: Vec<DVec2> = ring.iter().chain(holes.iter().flatten()).copied().collect();
    let mut starts = Vec::new();
    let mut at = ring.len();
    for hole in holes {
        starts.push(at as u32);
        at += hole.len();
    }
    let mut found: Vec<u32> = Vec::new();
    earcut::Earcut::new().earcut(points.iter().map(|at| at.to_array()), &starts, &mut found);
    found
        .as_chunks::<3>()
        .0
        .iter()
        .map(|corner| {
            let [a, b, c] = [corner[0], corner[1], corner[2]].map(|index| index as usize);
            if (points[b] - points[a]).perp_dot(points[c] - points[a]) < 0.0 {
                [a, c, b]
            } else {
                [a, b, c]
            }
        })
        .collect()
}

/// A mesh under construction.
#[derive(Default)]
pub struct Mold(pub MeshData);

impl Mold {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.indices.is_empty()
    }

    /// A flat convex polygon, its corners counter-clockwise from outside, each with its place on the
    /// texture and its colour.
    pub fn face(&mut self, corners: &[(Vec3, Vec2, Vec3)]) {
        let normal = (corners[1].0 - corners[0].0)
            .cross(corners[2].0 - corners[0].0)
            .normalize_or(Vec3::Y);
        let first = self.0.positions.len() as u32;
        for (at, uv, color) in corners {
            self.corner(*at, normal, *uv, *color);
        }
        for index in 1..corners.len() as u32 - 1 {
            self.0
                .indices
                .extend([first, first + index, first + index + 1]);
        }
    }

    fn corner(&mut self, at: Vec3, normal: Vec3, uv: Vec2, color: Vec3) {
        self.0.positions.push(at);
        self.0.normals.push(normal);
        self.0.uvs.push(uv);
        self.0.colors.push(color.extend(1.0));
    }

    /// The same in one colour, for materials without a texture.
    pub fn plain(&mut self, corners: &[Vec3], color: Vec3) {
        let corners: Vec<_> = corners.iter().map(|at| (*at, Vec2::ZERO, color)).collect();
        self.face(&corners);
    }

    /// A box that stands upright on `at`, `long` along `to` and `wide` across, without its floor.
    pub fn block(&mut self, at: DVec2, to: DVec2, long: f64, wide: f64, up: [f32; 2], color: Vec3) {
        let (ahead, right) = (to * long / 2.0, side(to) * wide / 2.0);
        let ring = [
            at - ahead + right,
            at + ahead + right,
            at + ahead - right,
            at - ahead - right,
        ];
        let ring = counter_clockwise(&ring);
        for (index, a) in ring.iter().enumerate() {
            let b = ring[(index + 1) % 4];
            self.plain(
                &[
                    placed(*a, up[0]),
                    placed(b, up[0]),
                    placed(b, up[1]),
                    placed(*a, up[1]),
                ],
                color * 0.92,
            );
        }
        self.plain(&ring.map_to(up[1]), color);
    }

    /// Any outline laid flat at a height; its texture repeats every `repeat` metres.
    pub fn sheet(
        &mut self,
        ring: &[DVec2],
        holes: &[Vec<DVec2>],
        up: f32,
        repeat: f64,
        color: impl Fn(DVec2) -> Vec3,
    ) {
        let first = self.0.positions.len() as u32;
        for at in ring.iter().chain(holes.iter().flatten()) {
            self.corner(placed(*at, up), Vec3::Y, laid(*at, repeat), color(*at));
        }
        for corner in triangles(ring, holes) {
            self.0
                .indices
                .extend(corner.map(|index| first + index as u32));
        }
    }

    /// A strip along `path` from `left` to `right` metres to the right of it, laid like a sheet.
    pub fn band(
        &mut self,
        path: &[DVec2],
        [left, right]: [f64; 2],
        up: f32,
        repeat: f64,
        color: Vec3,
    ) {
        if path.len() < 2 {
            return;
        }
        let first = self.0.positions.len() as u32;
        for (at, to) in mitres(path) {
            for aside in [left, right] {
                let at = at + to * aside;
                self.corner(placed(at, up), Vec3::Y, laid(at, repeat), color);
            }
        }
        for index in 0..path.len() as u32 - 1 {
            let [a, b, c, d] = [0, 1, 2, 3].map(|corner| first + 2 * index + corner);
            self.0.indices.extend([a, b, d, a, d, c]);
        }
    }

    /// Dashes on a band, each `on` metres long and `off` apart.
    pub fn dashes(
        &mut self,
        path: &[DVec2],
        sides: [f64; 2],
        up: f32,
        [on, off]: [f64; 2],
        color: Vec3,
    ) {
        let long = greenwave_sim::geometry::length(path);
        let mut at = off / 2.0;
        while at + on <= long {
            let dash = greenwave_sim::geometry::cut(path, at, at + on);
            self.band(&dash, sides, up, 1.0, color);
            at += on + off;
        }
    }
}

/// Where a place is on a texture that repeats every `repeat` metres.
fn laid(at: DVec2, repeat: f64) -> Vec2 {
    Vec2::new((at.x / repeat) as f32, (-at.y / repeat) as f32)
}

/// The points of a path with the way to their right, longer where the path bends.
fn mitres(path: &[DVec2]) -> impl Iterator<Item = (DVec2, DVec2)> + '_ {
    (0..path.len()).map(|index| {
        let before = path[index.saturating_sub(1)];
        let after = path[(index + 1).min(path.len() - 1)];
        let ahead = (after - path[index]).normalize_or_zero();
        let behind = (path[index] - before).normalize_or_zero();
        let to = (ahead + behind).normalize_or(DVec2::X);
        let first = if index > 0 { behind } else { ahead };
        (path[index], side(to) / first.dot(to).max(0.6))
    })
}

trait Lifted {
    fn map_to(&self, up: f32) -> Vec<Vec3>;
}

impl Lifted for Vec<DVec2> {
    fn map_to(&self, up: f32) -> Vec<Vec3> {
        self.iter().map(|at| placed(*at, up)).collect()
    }
}

/// The ring with every edge moved outward by what `by` says for it, inward if that is less than
/// nothing. The ring runs counter-clockwise.
#[must_use]
pub fn grown(ring: &[DVec2], by: impl Fn(usize) -> f64) -> Vec<DVec2> {
    let count = ring.len();
    (0..count)
        .map(|index| {
            let before = (index + count - 1) % count;
            let into = (ring[index] - ring[before]).normalize_or(DVec2::X);
            let out = (ring[(index + 1) % count] - ring[index]).normalize_or(DVec2::X);
            let (a, b) = (side(into), side(out));
            let turn = 1.0 + a.dot(b);
            if turn < 0.35 {
                // A spike: both edges are moved, the corner is cut off.
                return ring[index] + a * by(before) * 0.7 + b * by(index) * 0.7;
            }
            let shift = into.perp_dot(out);
            if shift.abs() < 1e-3 {
                return ring[index] + a * (by(before) + by(index)) / 2.0;
            }
            // Where the two moved edges meet.
            let along = (by(index) - by(before) * a.dot(b)) / into.dot(b);
            // Edges that run on almost straight but are not moved alike meet far away: not that far.
            let most = 2.0 * by(index).abs().max(by(before).abs());
            ring[index] + a * by(before) + into * along.clamp(-most, most)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ring_grows_and_shrinks_by_as_much_as_its_edges_are_moved() {
        let square = [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)].map(DVec2::from);
        assert!((doubled(&grown(&square, |_| 1.0)) / 2.0 - 36.0).abs() < 1e-9);
        assert!((doubled(&grown(&square, |_| -1.0)) / 2.0 - 4.0).abs() < 1e-9);
        let one = grown(&square, |edge| if edge == 0 { 1.0 } else { 0.0 });
        assert!((doubled(&one) / 2.0 - 20.0).abs() < 1e-9);
        // A corner that hardly is one does not shoot out.
        let bent = [(0.0, 0.0), (4.0, 0.02), (8.0, 0.0), (8.0, 4.0), (0.0, 4.0)].map(DVec2::from);
        for at in grown(&bent, |edge| if edge == 0 { 0.4 } else { 0.0 }) {
            assert!(bent.iter().any(|corner| corner.distance(at) < 1.0), "{at}");
        }
    }

    #[test]
    fn an_outline_with_a_yard_is_cut_into_all_of_itself_but_the_yard() {
        let square = |low: f64, high: f64| {
            [(low, low), (high, low), (high, high), (low, high)]
                .map(DVec2::from)
                .to_vec()
        };
        let mut mold = Mold::default();
        mold.sheet(&square(0.0, 10.0), &[square(4.0, 6.0)], 1.0, 4.0, |_| {
            Vec3::ONE
        });
        let mesh = mold.0;
        let mut covered = 0.0;
        for corner in mesh.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|index| mesh.positions[corner[index] as usize]);
            let normal = (b - a).cross(c - a);
            assert!(normal.y >= 0.0, "it faces up");
            covered += normal.y / 2.0;
        }
        assert!((covered - 96.0).abs() < 1e-3, "{covered}");
    }

    #[test]
    fn a_band_keeps_its_width_and_faces_up() {
        let path = [DVec2::ZERO, DVec2::new(5.0, 5.0), DVec2::new(5.0, 10.0)];
        let mut mold = Mold::default();
        mold.band(&path, [0.0, 2.0], 0.1, 4.0, Vec3::ONE);
        let at = &mold.0.positions;
        assert!((at[0].distance(at[1]) - 2.0).abs() < 1e-4);
        for corner in mold.0.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|index| at[corner[index] as usize]);
            assert!((b - a).cross(c - a).y > 0.0);
        }
    }
}
