//! The district drawn: roads, houses, vehicles and lights as plain shapes. The simulation's north
//! is the picture's negative z.

use std::collections::BTreeMap;

use glam::{DVec2, Mat4, Quat, Vec2, Vec3, Vec4};
use greenwave_sim::geometry::side;
use greenwave_sim::network::{Link, LinkId, Network, Use};
use greenwave_sim::plan::District;
use greenwave_sim::signal::Light;
use greenwave_sim::vehicle::Kind;
use greenwave_sim::world::World;
use render_engine::material::{AlphaMode, StandardMaterial};
use render_engine::mesh::MeshData;
use render_engine::scene::{Ambient, Fog, FogFalloff, Scene, ShadowMapSizes, Sun, SunShadows};
use render_engine::world::{
    Appearance, Instance, InstanceId, MaterialId, MeshId, ShadowCasting, World as Drawn,
};

use crate::camera::Camera;
use crate::ui::rgb;

const GRASS: u32 = 0xa9b48c;
const ASPHALT: u32 = 0x4b5053;
const CROSSING: u32 = 0x44494c;
const CYCLING: u32 = 0xa1584a;
const PAINT: u32 = 0xe8e6de;
const HOME: u32 = 0xd9cbb2;
const WORK: u32 = 0xb7bfc8;
/// Houses in one mesh, so that what is out of sight is not drawn.
const HOUSES: usize = 150;
/// Links in one mesh of roads.
const ROADS: usize = 40;
/// How high things lie above the grass, one over the other.
const ROAD_UP: f32 = 0.10;
const CROSSING_UP: f32 = 0.13;
const PAINT_UP: f32 = 0.17;
const QUEUE_UP: f32 = 0.24;
const LIGHT_UP: f32 = 0.30;
/// The paint of cars.
const CARS: [u32; 8] = [
    0xf2f2ee, 0x2f3437, 0x8d959a, 0xb3402f, 0x2d5f93, 0xd9d4c5, 0x56705a, 0x6b7a86,
];
const LORRIES: [u32; 3] = [0xdfa23a, 0xe9e6dc, 0x3f6f8f];
const RIDERS: [u32; 4] = [0x1fa3a3, 0xe07a1f, 0x7a4fb0, 0xd23f6a];

/// Where a place of the simulation is in the picture, `up` metres over the ground.
#[must_use]
pub fn placed(at: DVec2, up: f32) -> Vec3 {
    Vec3::new(at.x as f32, up, -at.y as f32)
}

/// A mesh under construction, flat shaded.
#[derive(Default)]
struct Mold(MeshData);

impl Mold {
    /// A flat polygon, its corners counter-clockwise from outside.
    fn face(&mut self, corners: &[Vec3], color: u32) {
        let normal = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .normalize_or(Vec3::Y);
        let mesh = &mut self.0;
        let first = mesh.positions.len() as u32;
        for corner in corners {
            mesh.positions.push(*corner);
            mesh.normals.push(normal);
            mesh.uvs.push(Vec2::ZERO);
            mesh.colors.push(rgb(color).extend(1.0));
        }
        for index in 1..corners.len() as u32 - 1 {
            mesh.indices
                .extend([first, first + index, first + index + 1]);
        }
    }

    /// A box between two corners.
    fn block(&mut self, low: [f32; 3], high: [f32; 3], color: u32) {
        let at = |x: usize, y: usize, z: usize| {
            Vec3::new(
                [low[0], high[0]][x],
                [low[1], high[1]][y],
                [low[2], high[2]][z],
            )
        };
        self.face(&[at(0, 1, 1), at(1, 1, 1), at(1, 1, 0), at(0, 1, 0)], color);
        self.face(&[at(0, 0, 1), at(1, 0, 1), at(1, 1, 1), at(0, 1, 1)], color);
        self.face(&[at(1, 0, 0), at(0, 0, 0), at(0, 1, 0), at(1, 1, 0)], color);
        self.face(&[at(1, 0, 1), at(1, 0, 0), at(1, 1, 0), at(1, 1, 1)], color);
        self.face(&[at(0, 0, 0), at(0, 0, 1), at(0, 1, 1), at(0, 1, 0)], color);
    }

    /// A band of `half` the width along `path`, whose middle lies `aside` to its right.
    fn band(&mut self, path: &[DVec2], aside: f64, half: f64, up: f32, color: u32) {
        let corners: Vec<(Vec3, Vec3)> = (0..path.len())
            .map(|index| {
                // Mitred where the path bends.
                let before = path[index.saturating_sub(1)];
                let after = path[(index + 1).min(path.len() - 1)];
                let to = (after - before).normalize_or(DVec2::X);
                let first = if index > 0 {
                    path[index] - before
                } else {
                    after - path[index]
                };
                let slant = first.normalize_or(to).dot(to).max(0.6);
                let right = side(to) / slant;
                let middle = path[index];
                (
                    placed(middle + right * (aside - half), up),
                    placed(middle + right * (aside + half), up),
                )
            })
            .collect();
        for pair in corners.windows(2) {
            let ((a, b), (c, d)) = (pair[0], pair[1]);
            self.face(&[a, b, d, c], color);
        }
    }

    /// A band along a link from one distance to another, whose middle and width `across` tells.
    fn along(
        &mut self,
        path: &[DVec2],
        [from, to]: [f64; 2],
        across: impl Fn(f64) -> (f64, f64),
        up: f32,
        color: u32,
    ) {
        let mut last = None;
        let count = ((to - from) / 3.0).ceil().max(1.0) as usize;
        for index in 0..=count {
            let metres = from + (to - from) * index as f64 / count as f64;
            let (at, heads) = greenwave_sim::geometry::along(path, metres);
            let (aside, wide) = across(metres);
            let right = side(heads);
            let edge = |by: f64| placed(at + right * (aside + by), up);
            let (a, b) = (edge(-wide / 2.0), edge(wide / 2.0));
            if let Some((before_a, before_b)) = last.replace((a, b)) {
                self.face(&[before_a, before_b, b, a], color);
            }
        }
    }

    /// A house: walls and a flat roof over any outline.
    fn house(&mut self, outline: &[DVec2], height: f32, color: u32) {
        let doubled: f64 = (0..outline.len())
            .map(|index| outline[index].perp_dot(outline[(index + 1) % outline.len()]))
            .sum();
        let mut ring = outline.to_vec();
        if doubled < 0.0 {
            ring.reverse();
        }
        for (index, a) in ring.iter().enumerate() {
            let b = ring[(index + 1) % ring.len()];
            self.face(
                &[
                    placed(*a, 0.0),
                    placed(b, 0.0),
                    placed(b, height),
                    placed(*a, height),
                ],
                color,
            );
        }
        for corner in triangles(&ring) {
            self.face(&corner.map(|index| placed(ring[index], height)), color);
        }
    }
}

/// Cuts a ring that runs counter-clockwise into triangles, ear by ear.
fn triangles(ring: &[DVec2]) -> Vec<[usize; 3]> {
    let mut left: Vec<usize> = (0..ring.len()).collect();
    let mut found = Vec::new();
    while left.len() > 3 {
        let count = left.len();
        let ear = (0..count).find(|index| {
            let [a, b, c] = [index + count - 1, *index, index + 1].map(|at| ring[left[at % count]]);
            let is_convex = (b - a).perp_dot(c - b) > 0.0;
            is_convex
                && left.iter().all(|other| {
                    let at = ring[*other];
                    at == a || at == b || at == c || {
                        let inside = |p: DVec2, q: DVec2| (q - p).perp_dot(at - p) >= 0.0;
                        !(inside(a, b) && inside(b, c) && inside(c, a))
                    }
                })
        });
        // An outline that crosses itself has no ear at some point: the rest stays open.
        let Some(ear) = ear else { return found };
        found.push([
            left[(ear + count - 1) % count],
            left[ear],
            left[(ear + 1) % count],
        ]);
        left.remove(ear);
    }
    if left.len() == 3 {
        found.push([left[0], left[1], left[2]]);
    }
    found
}

/// Looking along x, its front at the origin.
fn car() -> MeshData {
    let mut m = Mold::default();
    m.block([-4.4, 0.25, -0.92], [0.0, 0.95, 0.92], 0xffffff);
    m.block([-3.6, 0.95, -0.8], [-1.2, 1.5, 0.8], 0x55606a);
    m.0
}

fn lorry() -> MeshData {
    let mut m = Mold::default();
    m.block([-2.2, 0.4, -1.2], [0.0, 2.7, 1.2], 0xffffff);
    m.block([-11.0, 0.7, -1.25], [-2.5, 3.5, 1.25], 0xf3f1ea);
    m.0
}

/// Larger than life, or nobody would see it from up here.
fn bicycle() -> MeshData {
    let mut m = Mold::default();
    m.block([-1.8, 0.1, -0.12], [0.0, 0.8, 0.12], 0x30363a);
    m.block([-1.35, 0.8, -0.36], [-0.65, 1.75, 0.36], 0xffffff);
    m.0
}

fn copy(mesh: MeshId, material: MaterialId, place: Mat4) -> Instance {
    Instance {
        mesh,
        material,
        world_from_local: place,
        skin: None,
        shadow: ShadowCasting::NONE,
        appearance: Appearance::DEFAULT,
        previous_world_from_local: None,
    }
}

/// Where `at` is, turned to look along `to`.
fn facing(at: Vec3, to: DVec2) -> Mat4 {
    let turn = Quat::from_rotation_y(libm_atan2(to.y, to.x));
    Mat4::from_rotation_translation(turn, at)
}

fn libm_atan2(y: f64, x: f64) -> f32 {
    y.atan2(x) as f32
}

/// What is chosen, for the picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    /// Links, or one lane of each, laid over with a colour.
    pub links: Vec<(LinkId, Option<usize>, u32)>,
    /// Rings around places, with their radius.
    pub rings: Vec<(DVec2, f32, u32)>,
}

pub struct View {
    plain: MaterialId,
    glow: MaterialId,
    veil: MaterialId,
    meshes: [MeshId; 3],
    bar: MeshId,
    ring: MeshId,
    owned: Vec<MeshId>,
    fixed: Vec<InstanceId>,
    vehicles: Vec<InstanceId>,
    lights: Vec<InstanceId>,
    marks: Marks,
    marked: Vec<InstanceId>,
    bands: BTreeMap<(LinkId, Option<usize>), MeshId>,
}

impl View {
    #[must_use]
    pub fn new(world: &mut Drawn) -> Self {
        let plain = world.add_material(&StandardMaterial {
            perceptual_roughness: 0.92,
            reflectance: 0.15,
            ..StandardMaterial::color(Vec3::ONE)
        });
        let glow = world.add_material(&StandardMaterial {
            unlit: true,
            ..StandardMaterial::color(Vec3::ONE)
        });
        let veil = world.add_material(&StandardMaterial {
            base_color: Vec4::new(1.0, 1.0, 1.0, 0.62),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..StandardMaterial::default()
        });
        let meshes = [car(), lorry(), bicycle()].map(|mesh| world.add_mesh(&mesh));
        // Across the lane, one metre each way.
        let mut bar = Mold::default();
        bar.face(
            &[
                Vec3::new(-0.5, 0.0, 0.5),
                Vec3::new(0.5, 0.0, 0.5),
                Vec3::new(0.5, 0.0, -0.5),
                Vec3::new(-0.5, 0.0, -0.5),
            ],
            0xffffff,
        );
        let mut ring = Mold::default();
        for index in 0..40 {
            let at = |index: i32, far: f32| {
                let angle = index as f32 / 40.0 * std::f32::consts::TAU;
                Vec3::new(angle.cos() * far, 0.0, -angle.sin() * far)
            };
            ring.face(
                &[
                    at(index, 0.86),
                    at(index, 1.0),
                    at(index + 1, 1.0),
                    at(index + 1, 0.86),
                ],
                0xffffff,
            );
        }
        Self {
            plain,
            glow,
            veil,
            meshes,
            bar: world.add_mesh(&bar.0),
            ring: world.add_mesh(&ring.0),
            owned: Vec::new(),
            fixed: Vec::new(),
            vehicles: Vec::new(),
            lights: Vec::new(),
            marks: Marks::default(),
            marked: Vec::new(),
            bands: BTreeMap::new(),
        }
    }

    /// Shows `district` instead of what was there.
    pub fn show(&mut self, world: &mut Drawn, district: &District) {
        for list in [
            &mut self.fixed,
            &mut self.vehicles,
            &mut self.lights,
            &mut self.marked,
        ] {
            for instance in list.drain(..) {
                world.remove_instance(instance);
            }
        }
        self.marks = Marks::default();
        for mesh in self
            .owned
            .drain(..)
            .chain(std::mem::take(&mut self.bands).into_values())
        {
            world.remove_mesh(mesh);
        }
        let network = &district.network;
        let (low, high) = extent(network);
        let mut grass = Mold::default();
        let (low, high) = (low - DVec2::splat(4_000.0), high + DVec2::splat(4_000.0));
        grass.face(
            &[
                placed(low, 0.0),
                placed(DVec2::new(high.x, low.y), 0.0),
                placed(high, 0.0),
                placed(DVec2::new(low.x, high.y), 0.0),
            ],
            GRASS,
        );
        self.fix(world, grass);
        for links in (0..network.links().len()).collect::<Vec<_>>().chunks(ROADS) {
            let mut roads = Mold::default();
            for link in links {
                road(&mut roads, network, *link);
            }
            self.fix(world, roads);
        }
        for turns in network.turns.chunks(400) {
            let mut crossings = Mold::default();
            for turn in turns {
                let half = if turn.cycles { 0.9 } else { 1.8 };
                crossings.band(&turn.path, 0.0, half, CROSSING_UP, CROSSING);
            }
            self.fix(world, crossings);
        }
        for houses in network.plain.buildings.chunks(HOUSES) {
            let mut block = Mold::default();
            for house in houses {
                let color = if house.is_home { HOME } else { WORK };
                // Low, so that they do not hide the streets behind them.
                block.house(
                    &house.outline,
                    (house.height * 0.55).min(14.0) as f32,
                    color,
                );
            }
            self.fix(world, block);
        }
    }

    fn fix(&mut self, world: &mut Drawn, mold: Mold) {
        if mold.0.indices.is_empty() {
            return;
        }
        let mesh = world.add_mesh(&mold.0);
        self.owned.push(mesh);
        let instance = Instance {
            shadow: ShadowCasting::ALL,
            ..copy(mesh, self.plain, Mat4::IDENTITY)
        };
        self.fixed.push(world.add_instance(instance));
    }

    /// Brings vehicles and lights up to date. `seen` gives the place and heading to draw a trip's
    /// vehicle at.
    pub fn update(
        &mut self,
        world: &mut Drawn,
        sim: &World,
        seen: impl Fn(usize) -> Option<(DVec2, DVec2)>,
    ) {
        let mut wanted = Vec::new();
        for me in sim.vehicles.iter().flatten() {
            let Some((at, to)) = seen(me.trip) else {
                continue;
            };
            let paint = match me.kind {
                Kind::Car => CARS[me.trip * 7 % CARS.len()],
                Kind::Lorry => LORRIES[me.trip % LORRIES.len()],
                Kind::Bicycle => RIDERS[me.trip % RIDERS.len()],
            };
            wanted.push(Instance {
                shadow: ShadowCasting::ALL,
                appearance: Appearance {
                    tint: rgb(paint),
                    ..Appearance::DEFAULT
                },
                ..copy(
                    self.meshes[me.kind as usize],
                    self.plain,
                    facing(placed(at, ROAD_UP), to),
                )
            });
        }
        // Brake lights.
        for me in sim.vehicles.iter().flatten().filter(|me| me.brakes) {
            let Some((at, to)) = seen(me.trip) else {
                continue;
            };
            let at = at - to * me.kind.length();
            let wide = if me.kind.is_bicycle() { 0.3 } else { 1.7 };
            let place = facing(placed(at, ROAD_UP + 0.7), to)
                * Mat4::from_scale(Vec3::new(0.35, 1.0, wide));
            wanted.push(Instance {
                appearance: Appearance {
                    tint: rgb(0xff2a1a),
                    ..Appearance::DEFAULT
                },
                ..copy(self.bar, self.glow, place)
            });
        }
        keep(world, &mut self.vehicles, &wanted);

        // A light is the stop line in its colour.
        let network = &sim.district.network;
        let mut wanted = Vec::new();
        for (id, link) in network.links().iter().enumerate() {
            for lane in 0..link.lanes.len() {
                let turns = &network.onward[id][lane];
                // A lane that leads two ways shows the better light: each half of the line one.
                let mut lights: Vec<Light> =
                    turns.iter().filter_map(|turn| sim.light(*turn)).collect();
                lights.dedup();
                let count = lights.len().min(2);
                let (at, to) = link.place(lane, link.length - 0.8);
                let wide = link.across(lane, link.length).1 * 0.86;
                for (index, light) in lights.into_iter().take(2).enumerate() {
                    let part = wide / count as f64;
                    let aside = (index as f64 + 0.5) * part - wide / 2.0;
                    let color = match light {
                        Light::Green => 0x3ddc6a,
                        Light::Amber => 0xffc02e,
                        Light::Red => 0xf0402e,
                    };
                    let place = facing(placed(at - side(to) * aside, LIGHT_UP), to)
                        * Mat4::from_scale(Vec3::new(1.7, 1.0, part as f32));
                    wanted.push(Instance {
                        appearance: Appearance {
                            tint: rgb(color),
                            ..Appearance::DEFAULT
                        },
                        ..copy(self.bar, self.glow, place)
                    });
                }
            }
        }
        keep(world, &mut self.lights, &wanted);
    }

    /// Shows `marks` over the map.
    pub fn mark(&mut self, world: &mut Drawn, network: &Network, marks: Marks) {
        if marks == self.marks {
            return;
        }
        let mut wanted = Vec::new();
        for (link, lane, color) in &marks.links {
            let mesh = *self.bands.entry((*link, *lane)).or_insert_with(|| {
                let road = network.link(*link);
                let mut band = Mold::default();
                if let Some(lane) = *lane {
                    let long = greenwave_sim::geometry::length(&road.path);
                    let along = [road.begins(lane).min(long), long];
                    let across = |at: f64| road.across(lane, at);
                    band.along(&road.path, along, across, QUEUE_UP, 0xffffff);
                } else {
                    let half = road.width() / 2.0;
                    band.band(&road.path, road.kerb - half, half, QUEUE_UP, 0xffffff);
                }
                world.add_mesh(&band.0)
            });
            wanted.push(Instance {
                appearance: Appearance {
                    tint: rgb(*color),
                    ..Appearance::DEFAULT
                },
                ..copy(mesh, self.veil, Mat4::IDENTITY)
            });
        }
        for (at, radius, color) in &marks.rings {
            let place = Mat4::from_translation(placed(*at, 0.6))
                * Mat4::from_scale(Vec3::new(*radius, 1.0, *radius));
            wanted.push(Instance {
                appearance: Appearance {
                    tint: rgb(*color),
                    ..Appearance::DEFAULT
                },
                ..copy(self.ring, self.glow, place)
            });
        }
        keep(world, &mut self.marked, &wanted);
        self.marks = marks;
    }
}

/// The corners of the box around all roads.
#[must_use]
pub fn extent(network: &Network) -> (DVec2, DVec2) {
    let points = network.links().iter().flat_map(|link| &link.path);
    points.fold((DVec2::MAX, DVec2::MIN), |(low, high), at| {
        (low.min(*at), high.max(*at))
    })
}

/// Paves a link and paints its lanes.
fn road(mold: &mut Mold, network: &Network, id: LinkId) {
    let link = network.link(id);
    if link.pinched.iter().any(Option::is_some) {
        return pinched(mold, link);
    }
    for (index, lane) in link.lanes.iter().enumerate() {
        mold.band(
            &link.path,
            link.across(index, 0.0).0,
            lane.width() / 2.0 + 0.05,
            ROAD_UP,
            paved(lane.of),
        );
    }
    // Dashes between lanes, a line towards those who come the other way.
    for index in 1..link.lanes.len() {
        let aside = link.across(index, 0.0).0 + link.lanes[index].width() / 2.0;
        let mut at = 2.0;
        while at + 3.0 < link.length {
            let dash = greenwave_sim::geometry::cut(&link.path, at, at + 3.0);
            mold.band(&dash, aside, 0.09, PAINT_UP, PAINT);
            at += 8.0;
        }
    }
    let is_first = link
        .opposite
        .is_some_and(|other| other > id && network.link(other).is_open());
    if is_first && link.for_cars() && link.class <= greenwave_sim::network::Class::Tertiary {
        mold.band(&link.path, 0.0, 0.09, PAINT_UP, PAINT);
    }
}

fn paved(of: Use) -> u32 {
    match of {
        Use::Bicycles => CYCLING,
        _ => ASPHALT,
    }
}

/// The same where a short lane takes room from the others at an end of the link.
fn pinched(mold: &mut Mold, link: &Link) {
    let long = greenwave_sim::geometry::length(&link.path);
    for (index, lane) in link.lanes.iter().enumerate() {
        let from = link.begins(index).min(long);
        let across = |at: f64| {
            let (aside, wide) = link.across(index, at);
            (aside, wide + 0.1)
        };
        mold.along(&link.path, [from, long], across, ROAD_UP, paved(lane.of));
        // A short lane has a line beside it, the others dashes.
        let edge = |at: f64| {
            let (aside, wide) = link.across(index, at);
            (aside + wide / 2.0, 0.18)
        };
        if index == 0 {
            continue;
        }
        if lane.short.is_some() {
            mold.along(&link.path, [from, long], edge, PAINT_UP, PAINT);
            continue;
        }
        let mut at = 2.0;
        while at + 3.0 < long {
            mold.along(&link.path, [at, at + 3.0], edge, PAINT_UP, PAINT);
            at += 8.0;
        }
    }
    let last = link.lanes.len().saturating_sub(1);
    if link.for_cars() && link.opposite.is_some() {
        let from = link.begins(last).min(long);
        let edge = |at: f64| {
            let (aside, wide) = link.across(last, at);
            (aside - wide / 2.0, 0.18)
        };
        mold.along(&link.path, [from, long], edge, PAINT_UP, PAINT);
    }
}

/// Makes the `instances` in the world the `wanted` ones.
fn keep(world: &mut Drawn, instances: &mut Vec<InstanceId>, wanted: &[Instance]) {
    for extra in instances.drain(wanted.len().min(instances.len())..) {
        world.remove_instance(extra);
    }
    for (index, instance) in wanted.iter().enumerate() {
        match instances.get(index) {
            Some(id) => world.set_instance(*id, *instance),
            None => instances.push(world.add_instance(*instance)),
        }
    }
}

/// The light and the camera of a frame.
#[must_use]
pub fn scene(camera: &Camera, shadows: bool) -> Scene {
    let far = camera.distance as f32;
    let haze = Vec4::new(0.62, 0.70, 0.74, 1.0);
    Scene {
        camera: camera.scene(),
        clear_color: haze.truncate(),
        sun: Some(Sun {
            direction: Vec3::new(0.55, -0.95, 0.45).normalize(),
            color: Vec3::new(1.0, 0.95, 0.87),
            illuminance: 72_000.0,
            shadows: shadows.then(|| SunShadows {
                num_cascades: 3,
                first_cascade_far_bound: far * 0.9,
                max_distance: far * 2.0,
                min_caster_texels: 1.5,
                ..SunShadows::default()
            }),
        }),
        moon: None,
        sky: None,
        point_lights: Vec::new(),
        spot_lights: Vec::new(),
        shadow_maps: ShadowMapSizes {
            directional: 2048,
            ..ShadowMapSizes::default()
        },
        ambient: Ambient {
            color: Vec3::new(0.80, 0.88, 1.0),
            brightness: 11_000.0,
        },
        environment: None,
        fog: Some(Fog {
            color: haze.truncate().extend(0.8),
            falloff: FogFalloff::Linear {
                start: 1_800.0 + far,
                end: 6_000.0 + far,
            },
            ..Fog::default()
        }),
        overlay: Vec::new(),
        time: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bent_house_gets_a_whole_roof() {
        let ring: Vec<DVec2> = [
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 1.0),
            (1.0, 1.0),
            (1.0, 4.0),
            (0.0, 4.0),
        ]
        .map(DVec2::from)
        .to_vec();
        let area: f64 = triangles(&ring)
            .iter()
            .map(|corner| {
                let [a, b, c] = corner.map(|index| ring[index]);
                (b - a).perp_dot(c - a) / 2.0
            })
            .sum();
        assert!((area - 7.0).abs() < 1e-9);
    }

    #[test]
    fn roads_and_vehicles_face_up() {
        let mut mold = Mold::default();
        mold.band(
            &[DVec2::ZERO, DVec2::new(5.0, 5.0), DVec2::new(5.0, 10.0)],
            1.0,
            1.0,
            0.1,
            PAINT,
        );
        assert!(mold.0.normals.iter().all(|normal| normal.y > 0.99));
        for mesh in [car(), lorry(), bicycle()] {
            // Seen from above there are roofs.
            assert!(mesh.normals.iter().filter(|normal| normal.y > 0.99).count() >= 8);
        }
    }
}
