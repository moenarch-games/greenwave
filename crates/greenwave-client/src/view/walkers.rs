//! People on foot: small figures with a coat, a head and legs that take turns.

use glam::{DVec2, Mat4, Vec3};
use greenwave_sim::vehicle::DT;
use greenwave_sim::world::World;
use render_engine::world::{Appearance, Instance, MaterialId, MeshId, World as Drawn};

use super::mold::{Mold, chance, pick, placed};
use super::streets::ROAD_UP;
use super::{copy, facing};
use crate::ui::rgb;

/// Larger than life, as those on bicycles are, or nobody would see them from up here.
const LARGE: f32 = 1.2;
/// Metres one goes with both legs.
const STRIDE: f64 = 1.5;
/// Farther away than this many metres a figure is one shape.
const NEAR: f32 = 180.0;

const COATS: [u32; 9] = [
    0x2f6fb5, 0xc8402c, 0xe6c229, 0x3f4a55, 0xd9d9d2, 0x5b8f3a, 0x7a4fb0, 0xe07a1f, 0x8a5a3c,
];
const TROUSERS: u32 = 0x2b3038;
const SKINS: [u32; 4] = [0xe3b58f, 0xc68a5e, 0x8a5a3c, 0xf0c9a4];

/// The meshes of a figure.
pub struct Figure {
    coat: MeshId,
    head: MeshId,
    /// Standing, and each foot before the other.
    legs: [MeshId; 3],
    /// Head and legs in one, for afar.
    rest: MeshId,
}

impl Figure {
    pub fn new(world: &mut Drawn) -> Self {
        let white = Vec3::ONE;
        let ahead = DVec2::X;
        let mut coat = Mold::default();
        coat.block(DVec2::ZERO, ahead, 0.26, 0.44, [0.78, 1.46], white);
        for hand in [-0.27, 0.27] {
            coat.block(
                DVec2::new(0.02, hand),
                ahead,
                0.13,
                0.11,
                [0.82, 1.42],
                white,
            );
        }
        let head = |mold: &mut Mold, color| {
            mold.block(
                DVec2::new(0.02, 0.0),
                ahead,
                0.21,
                0.19,
                [1.48, 1.74],
                color,
            );
        };
        let legs = |mold: &mut Mold, apart: f64| {
            for (hand, step) in [(-0.11, apart), (0.11, -apart)] {
                let at = DVec2::new(step, hand);
                mold.block(at, ahead, 0.17, 0.16, [0.0, 0.42], rgb(TROUSERS));
                let at = DVec2::new(step * 0.45, hand);
                mold.block(at, ahead, 0.18, 0.18, [0.40, 0.80], rgb(TROUSERS));
            }
        };
        let mut only = Mold::default();
        head(&mut only, white);
        let mut rest = Mold::default();
        head(&mut rest, rgb(SKINS[0]));
        legs(&mut rest, 0.14);
        let legs = [0.0, 0.2, -0.2].map(|apart| {
            let mut mold = Mold::default();
            legs(&mut mold, apart);
            world.add_mesh(&mold.0)
        });
        Self {
            coat: world.add_mesh(&coat.0),
            head: world.add_mesh(&only.0),
            legs,
            rest: world.add_mesh(&rest.0),
        }
    }

    /// Everybody on foot, `share` of the way from the last tick to this one.
    pub fn paint(
        &self,
        sim: &World,
        material: MaterialId,
        eye: Vec3,
        share: f64,
        wanted: &mut Vec<Instance>,
    ) {
        for (number, me) in sim.feet.walkers.iter().enumerate() {
            let Some(me) = me else { continue };
            let who = number as u64;
            let (at, to) = sim.on_foot(me);
            let pace = sim.demand.strolls[number].pace;
            let back = if me.waits {
                0.0
            } else {
                pace * DT * (1.0 - share)
            };
            // Not all in one line.
            let aside = f64::from(chance(who, 81) - 0.5) * 1.1;
            let at = at - to * back + greenwave_sim::geometry::side(to) * aside;
            let place = facing(placed(at, ROAD_UP), to) * Mat4::from_scale(Vec3::splat(LARGE));
            let mut part = |mesh, tint| {
                wanted.push(Instance {
                    appearance: Appearance {
                        tint,
                        ..Appearance::DEFAULT
                    },
                    ..copy(mesh, material, place)
                });
            };
            part(self.coat, pick(&COATS, chance(who, 82)));
            if eye.distance(place.w_axis.truncate()) > NEAR {
                part(self.rest, Vec3::ONE);
                continue;
            }
            part(self.head, pick(&SKINS, chance(who, 83)));
            let turn = ((me.gone - back) / STRIDE).rem_euclid(1.0);
            let legs = match turn {
                _ if me.waits => 0,
                turn if turn < 0.35 => 1,
                turn if (0.5..0.85).contains(&turn) => 2,
                _ => 0,
            };
            part(self.legs[legs], Vec3::ONE);
        }
    }
}
