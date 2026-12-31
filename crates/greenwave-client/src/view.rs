//! The district drawn: ground, roads, houses, what stands beside them, vehicles and lights.

mod ground;
mod houses;
mod mold;
mod streets;
mod traffic;
mod walkers;

use std::collections::BTreeMap;

use glam::{DVec2, Mat4, Quat, Vec3, Vec4};
use greenwave_sim::foot::{CrossingId, Guard};
use greenwave_sim::geometry::side;
use greenwave_sim::network::{LinkId, Network};
use greenwave_sim::plan::{District, Plan};
use greenwave_sim::signal::Light;
use greenwave_sim::world::World;
use render_engine::material::{AlphaMode, StandardMaterial};
use render_engine::scene::{Ambient, Fog, FogFalloff, Scene, ShadowMapSizes, Sun, SunShadows};
use render_engine::world::{
    Appearance, Instance, InstanceId, MaterialId, MeshId, ShadowCasting, World as Drawn,
};

use crate::camera::Camera;
use crate::kit::{Archives, Kit};
use crate::ui::rgb;
use ground::Planted;
use mold::Mold;
pub use mold::placed;
use streets::{LIGHT_UP, Roads};
use traffic::{Painter, Traffic};
use walkers::Figure;

/// The edge of the squares the district is cut into, so that what is out of sight is not drawn.
const SQUARE: f64 = 500.0;
/// The same for what stands in numbers, where Three.js draws: it pays for every batch, not for what is in
/// it.
const BATCH: f32 = 900.0;
/// How far around the roads the ground is drawn in detail.
const AROUND: f64 = 350.0;
/// Farther away than this many metres small things are left out.
const SMALL: f32 = 750.0;

/// How much of a road the colours laid over it hide.
const VEIL: f32 = 0.55;

/// What of the street kit the game plants by name.
#[cfg(test)]
pub const THINGS: [&str; 31] = [
    "signal.post",
    "signal.mast",
    "lamp.street",
    "lamp.path",
    "sign.stop",
    "sign.give-way",
    "sign.priority",
    "sign.crossing",
    "sign.bus-stop",
    "sign.limit-20",
    "sign.limit-30",
    "sign.limit-40",
    "sign.limit-50",
    "sign.limit-60",
    "sign.limit-70",
    "sign.limit-80",
    "sign.limit-100",
    "sign.limit-120",
    "bench",
    "bin",
    "bollard",
    "shelter",
    "cycle-stand",
    "tree.linden",
    "tree.maple",
    "tree.birch",
    "tree.young",
    "tree.pine",
    "tree.spruce",
    "bush-1",
    "bush-2",
];

fn copy(mesh: MeshId, material: MaterialId, place: Mat4) -> Instance {
    Instance {
        mesh,
        material,
        world_from_local: place,
        skin: None,
        shadow: ShadowCasting::ALL,
        appearance: Appearance::DEFAULT,
        previous_world_from_local: None,
    }
}

/// The same without a shadow.
fn unseen(one: Instance) -> Instance {
    Instance {
        shadow: ShadowCasting::NONE,
        ..one
    }
}

/// Where `at` is, turned to look along `to`.
fn facing(at: Vec3, to: DVec2) -> Mat4 {
    let turn = Quat::from_rotation_y(to.y.atan2(to.x) as f32);
    Mat4::from_rotation_translation(turn, at)
}

/// What is chosen, for the picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    /// Links, or one lane of each, laid over with a colour.
    pub links: Vec<(LinkId, Option<usize>, u32)>,
    /// Rings around places, with their radius.
    pub rings: Vec<(DVec2, f32, u32)>,
}

/// Something that stands somewhere, drawn at the level its distance asks for.
struct Stand {
    what: Planted,
    place: Mat4,
    is_small: bool,
    shown: Option<(InstanceId, MeshId)>,
}

/// Metres before a crossing with a button at which those who drive stop.
const STOPS: f64 = 3.0;

/// A lens of a signal: to whom it speaks, and where its three lights are.
struct Lens {
    speaks: Speaks,
    lights: [Mat4; 3],
}

#[derive(Clone, Copy)]
enum Speaks {
    /// At the end of a link.
    Lane(LinkId, usize),
    /// Before a crossing with a button.
    Crossing(CrossingId),
}

pub struct View {
    kit: Kit,
    plain: MaterialId,
    water: MaterialId,
    glow: MaterialId,
    veil: MaterialId,
    bar: MeshId,
    ring: MeshId,
    /// The place whose land and houses are drawn, by its hash.
    shown: Option<u64>,
    land: Laid,
    streets: Laid,
    /// Where houses, roads and trees are, for what is put beside them.
    taken: Option<ground::Taken>,
    /// The houses of the land, and how high they are drawn.
    houses: Vec<InstanceId>,
    high: f32,
    /// What is painted on the roads, which from far away only makes them paler.
    paint: Vec<(MeshId, Option<InstanceId>)>,
    is_far: bool,
    /// The signs that go with the plan.
    signs: Vec<Stand>,
    plan: Option<Plan>,
    /// Where the camera was when the levels were chosen.
    focused: Option<Vec3>,
    lenses: Vec<Lens>,
    traffic: Traffic,
    figure: Figure,
    vehicles: Vec<InstanceId>,
    lights: Vec<InstanceId>,
    marks: Marks,
    marked: Vec<InstanceId>,
    /// What a link is laid over with, from near and from far.
    bands: BTreeMap<(LinkId, Option<usize>, bool), MeshId>,
}

impl View {
    /// # Errors
    ///
    /// If the archives are not the kits the game is made for.
    pub fn new(world: &mut Drawn, archives: &Archives) -> Result<Self, String> {
        if world.is_mirrored() {
            world.set_mirror_cell(BATCH);
        }
        let kit = Kit::new(world, archives)?;
        let plain = world.add_material(&StandardMaterial {
            perceptual_roughness: 0.92,
            reflectance: 0.15,
            ..StandardMaterial::color(Vec3::ONE)
        });
        let water = world.add_material(&StandardMaterial {
            // Ruffled: a calm sheet would throw the sun back as one white patch.
            perceptual_roughness: 0.42,
            reflectance: 0.35,
            ..StandardMaterial::color(rgb(0x4f7884))
        });
        let glow = world.add_material(&StandardMaterial {
            unlit: true,
            ..StandardMaterial::color(Vec3::ONE)
        });
        let veil = world.add_material(&StandardMaterial {
            base_color: Vec3::ONE.extend(VEIL),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..StandardMaterial::default()
        });
        // Across the lane, one metre each way.
        let mut bar = Mold::default();
        bar.plain(
            &[
                Vec3::new(-0.5, 0.0, 0.5),
                Vec3::new(0.5, 0.0, 0.5),
                Vec3::new(0.5, 0.0, -0.5),
                Vec3::new(-0.5, 0.0, -0.5),
            ],
            Vec3::ONE,
        );
        let mut ring = Mold::default();
        for index in 0..40 {
            let at = |index: i32, far: f32| {
                let angle = index as f32 / 40.0 * std::f32::consts::TAU;
                Vec3::new(angle.cos() * far, 0.0, -angle.sin() * far)
            };
            ring.plain(
                &[
                    at(index, 0.86),
                    at(index, 1.0),
                    at(index + 1, 1.0),
                    at(index + 1, 0.86),
                ],
                Vec3::ONE,
            );
        }
        let figure = Figure::new(world);
        Ok(Self {
            kit,
            plain,
            water,
            glow,
            veil,
            bar: world.add_mesh(&bar.0),
            ring: world.add_mesh(&ring.0),
            shown: None,
            land: Laid::default(),
            streets: Laid::default(),
            taken: None,
            houses: Vec::new(),
            high: 1.0,
            paint: Vec::new(),
            is_far: false,
            signs: Vec::new(),
            plan: None,
            focused: None,
            lenses: Vec::new(),
            traffic: Traffic::default(),
            figure,
            vehicles: Vec::new(),
            lights: Vec::new(),
            marks: Marks::default(),
            marked: Vec::new(),
            bands: BTreeMap::new(),
        })
    }

    /// Shows `district` instead of what was there. If it is the same place with other lanes, only
    /// its streets are made anew.
    pub fn show(&mut self, world: &mut Drawn, district: &District) {
        for list in [&mut self.vehicles, &mut self.lights, &mut self.marked] {
            for instance in list.drain(..) {
                world.remove_instance(instance);
            }
        }
        for mesh in std::mem::take(&mut self.bands).into_values() {
            world.remove_mesh(mesh);
        }
        self.marks = Marks::default();
        self.plan = None;
        self.focused = None;
        self.traffic.clear();
        for (_, shown) in self.paint.drain(..) {
            if let Some(id) = shown {
                world.remove_instance(id);
            }
        }
        self.streets.clear(world);
        for sign in self.signs.drain(..) {
            sign.remove(world);
        }
        if self.shown != Some(district.hash) {
            self.settle(world, district);
            self.shown = Some(district.hash);
        }
        self.pave(world, district);
    }

    /// The land and the houses, which no plan changes.
    fn settle(&mut self, world: &mut Drawn, district: &District) {
        let network = &district.as_found().network;
        self.land.clear(world);
        self.houses.clear();
        self.high = 1.0;
        let (low, high) = extent(network);
        let (low, high) = (low - AROUND, high + AROUND);
        let kit = &self.kit;
        let ground = ground::build(kit, network, [low, high]);
        let mut taken = ground::Taken::new(low, high);
        let planted = ground::plant(network, &mut taken);
        self.taken = Some(taken);
        for (mold, material) in [
            (ground.grass, kit.grass.material),
            (ground.asphalt, kit.asphalt.material),
            (ground.paving, kit.paving.material),
            (ground.plain, self.plain),
            (ground.water, self.water),
        ] {
            self.land.lay(world, &mold, material, false);
        }
        for block in houses::build(kit, &network.plain.buildings, SQUARE).into_values() {
            for (mold, material) in [
                (block.walls, kit.facades.material),
                (block.tiles, kit.tiles.material),
                (block.flat, kit.flat.material),
            ] {
                self.houses
                    .extend(self.land.lay(world, &mold, material, true));
            }
        }
        self.land.stands = planted.into_iter().map(Stand::new).collect();
    }

    /// The streets with the lanes they have now, and what stands beside them.
    fn pave(&mut self, world: &mut Drawn, district: &District) {
        let network = &district.network;
        let found = &district.as_found().network;
        let kit = &self.kit;
        let square = |at: DVec2| {
            let cell = (at / SQUARE).floor().as_i64vec2();
            (cell.x, cell.y)
        };
        let mut roads: BTreeMap<(i64, i64), Roads> = BTreeMap::new();
        for (id, link) in network.links().iter().enumerate() {
            let middle = link.path[link.path.len() / 2];
            let roads = roads.entry(square(middle)).or_default();
            streets::link(kit, roads, network, found, id);
        }
        for (index, junction) in network.junctions.iter().enumerate() {
            let roads = roads.entry(square(junction.at)).or_default();
            streets::junction(kit, roads, network, junction);
            // What was road before the lanes were marked anew is road still.
            if !std::ptr::eq(network, found) {
                streets::junction(kit, roads, found, &found.junctions[index]);
            }
        }
        let mut stripes = Roads::default();
        let mut planted = streets::crossings(&mut stripes, network);
        if let Some(taken) = &self.taken {
            planted.extend(streets::furniture(network, &mut taken.clone()));
        }
        let paint = roads.values().map(|roads| &roads.paint);
        self.streets.lay(world, &stripes.plain, self.plain, false);
        for paint in paint.chain([&stripes.paint]) {
            if !paint.is_empty() {
                let mesh = world.add_mesh(&paint.0);
                self.streets.meshes.push(mesh);
                self.paint.push((mesh, None));
            }
        }
        for roads in roads.into_values() {
            for (mold, material) in [
                (roads.paving, kit.paving.material),
                (roads.setts, kit.setts.material),
                (roads.asphalt, kit.asphalt.material),
                (roads.plain, self.plain),
            ] {
                self.streets.lay(world, &mold, material, false);
            }
        }
        self.signals(network, &mut planted);
        self.streets.stands = planted.into_iter().map(Stand::new).collect();
    }

    /// Posts beside the lines of the junctions with signals, and which lane each lens speaks to.
    fn signals(&mut self, network: &Network, planted: &mut Vec<Planted>) {
        self.lenses.clear();
        for (id, link) in network.links().iter().enumerate() {
            if !network.plain.signals.contains(&link.to) || link.length < 6.0 {
                continue;
            }
            let lanes: Vec<usize> = link.car_lanes().collect();
            // A way that leads nowhere from here has nothing to wait for.
            if network.onward[id].iter().all(Vec::is_empty) {
                continue;
            }
            let (at, to) = streets::post(link);
            // Where there are lanes to turn from, one over the road speaks to those.
            let is_wide = lanes.len() > 1;
            let name = if is_wide {
                "signal.mast"
            } else {
                "signal.post"
            };
            planted.push(Planted {
                name,
                at,
                to,
                scale: 1.0,
                tint: Vec3::ONE,
            });
            let place = facing(placed(at, 0.0), to);
            let places = if is_wide {
                &self.kit.mast
            } else {
                &self.kit.post
            };
            let right = lanes.first().copied().unwrap_or(0);
            let left = lanes.last().copied().unwrap_or(0);
            for (lights, lane) in places.as_chunks::<3>().0.iter().zip([right, left]) {
                self.lenses.push(Lens {
                    speaks: Speaks::Lane(id, lane),
                    lights: [0, 1, 2].map(|index| place * Mat4::from_translation(lights[index])),
                });
            }
        }
        for (id, crossing) in network.paths.crossings.iter().enumerate() {
            if crossing.guard != Guard::Button || crossing.is_free {
                continue;
            }
            for half in &crossing.halves {
                let (at, to) = streets::beside(network.link(half.link), half.at - STOPS);
                let place = facing(placed(at, 0.0), to);
                planted.push(Planted {
                    name: "signal.post",
                    at,
                    to,
                    scale: 1.0,
                    tint: Vec3::ONE,
                });
                if let Some(lights) = self.kit.post.first_chunk::<3>() {
                    self.lenses.push(Lens {
                        speaks: Speaks::Crossing(id),
                        lights: lights.map(|light| place * Mat4::from_translation(light)),
                    });
                }
            }
        }
    }

    /// Brings vehicles, signs and lights up to date. `seen` gives the place and heading to draw a
    /// trip's vehicle at, `share` how much of the tick has gone by; `time` is in seconds.
    pub fn update(
        &mut self,
        world: &mut Drawn,
        sim: &World,
        camera: &Camera,
        time: f64,
        share: f64,
        seen: impl Fn(usize) -> Option<(DVec2, DVec2)>,
    ) {
        let eye = camera.eye();
        let network = &sim.district.network;
        let mut is_new = false;
        if self.plan.as_ref() != Some(&sim.plan) {
            for sign in self.signs.drain(..) {
                sign.remove(world);
            }
            let signs = streets::signs(network, &sim.district, &sim.plan);
            self.signs = signs.into_iter().map(Stand::new).collect();
            self.plan = Some(sim.plan.clone());
            is_new = true;
        }
        let far = camera.distance as f32;
        self.look_from(world, far);
        let high = height(far);
        if (high - self.high).abs() > 0.004 {
            for house in &self.houses {
                let one = Instance {
                    world_from_local: Mat4::from_scale(Vec3::new(1.0, high, 1.0)),
                    ..world.instance(*house)
                };
                world.set_instance(*house, one);
            }
            self.high = high;
        }
        if is_new
            || self
                .focused
                .is_none_or(|last| last.distance(eye) > far * 0.03)
        {
            let stands = self.land.stands.iter_mut().chain(&mut self.streets.stands);
            for stand in stands.chain(&mut self.signs) {
                stand.focus(world, &self.kit, eye);
            }
            self.focused = Some(eye);
        }

        let mut painter = Painter {
            kit: &self.kit,
            glow: self.glow,
            eye,
            time,
            wanted: Vec::new(),
        };
        self.traffic.paint(&mut painter, sim, seen);
        let mut wanted = painter.wanted;
        self.figure.paint(sim, self.plain, eye, share, &mut wanted);
        keep(world, &mut self.vehicles, &wanted);

        let color = |light: Light| {
            rgb(match light {
                Light::Green => 0x3ddc6a,
                Light::Amber => 0xffc02e,
                Light::Red => 0xf0402e,
            })
        };
        // The stop line has the colour of its light, which can be read from any height.
        let mut wanted = Vec::new();
        for (id, link) in network.links().iter().enumerate() {
            for (lane, turns) in network.onward[id].iter().enumerate() {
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
                    let place = facing(placed(at - side(to) * aside, LIGHT_UP), to)
                        * Mat4::from_scale(Vec3::new(1.4, 1.0, part as f32));
                    wanted.push(tinted(copy(self.bar, self.glow, place), color(light)));
                }
            }
        }
        for (id, crossing) in network.paths.crossings.iter().enumerate() {
            let Some(light) = sim.button(id).filter(|_| !crossing.is_free) else {
                continue;
            };
            for half in &crossing.halves {
                let link = network.link(half.link);
                let along = (half.at - STOPS).clamp(0.0, link.length);
                for lane in link.car_lanes().filter(|lane| link.begins(*lane) <= along) {
                    let (at, to) = link.place(lane, along);
                    let wide = link.across(lane, along).1 * 0.86;
                    let place = facing(placed(at, LIGHT_UP), to)
                        * Mat4::from_scale(Vec3::new(1.4, 1.0, wide as f32));
                    wanted.push(tinted(copy(self.bar, self.glow, place), color(light)));
                }
            }
        }
        for lens in &self.lenses {
            let light = match lens.speaks {
                Speaks::Lane(link, lane) => {
                    let mut turns = network.onward[link][lane].iter();
                    turns.find_map(|turn| sim.light(*turn))
                }
                Speaks::Crossing(id) => sim.button(id),
            };
            let Some(light) = light else { continue };
            let place = lens.lights[match light {
                Light::Red => 0,
                Light::Amber => 1,
                Light::Green => 2,
            }];
            if place.w_axis.truncate().distance(eye) < SMALL {
                // Larger than the lens, as a light is to the eye.
                // And clear of its hood, which would cut it in two from above.
                let place = place
                    * Mat4::from_translation(Vec3::new(0.14, 0.0, 0.0))
                    * Mat4::from_scale(Vec3::new(0.32, 0.36, 0.36));
                wanted.push(tinted(copy(self.kit.lamp, self.glow, place), color(light)));
            }
        }
        keep(world, &mut self.lights, &wanted);
    }

    /// From far away the colours of the traffic are what a road shows, and not its lines.
    fn look_from(&mut self, world: &mut Drawn, far: f32) {
        let is_far = far > if self.is_far { 900.0 } else { 1_000.0 };
        for (mesh, shown) in &mut self.paint {
            match (is_far, *shown) {
                (true, Some(id)) => {
                    world.remove_instance(id);
                    *shown = None;
                }
                (false, None) => {
                    let one = unseen(copy(*mesh, self.plain, Mat4::IDENTITY));
                    *shown = Some(world.add_instance(one));
                }
                _ => {}
            }
        }
        if is_far != self.is_far {
            self.is_far = is_far;
            let solid = if is_far { 0.92 } else { VEIL };
            world.set_material_colors(self.veil, Vec3::ONE.extend(solid), Vec3::ZERO);
            // They are laid again, as wide as they are to be seen now.
            self.marks = Marks::default();
        }
    }

    /// Shows `marks` over the map.
    pub fn mark(&mut self, world: &mut Drawn, network: &Network, marks: Marks) {
        if marks == self.marks {
            return;
        }
        let is_far = self.is_far;
        let mut wanted = Vec::new();
        for (link, lane, color) in &marks.links {
            let key = (*link, *lane, is_far);
            let mesh = *self.bands.entry(key).or_insert_with(|| {
                let more = if is_far { 2.5 } else { 0.0 };
                let band = streets::over(network, network.link(*link), *lane, more);
                world.add_mesh(&band.0)
            });
            wanted.push(tinted(copy(mesh, self.veil, Mat4::IDENTITY), rgb(*color)));
        }
        for (at, radius, color) in &marks.rings {
            let place = Mat4::from_translation(placed(*at, 0.6))
                * Mat4::from_scale(Vec3::new(*radius, 1.0, *radius));
            wanted.push(tinted(copy(self.ring, self.glow, place), rgb(*color)));
        }
        keep(world, &mut self.marked, &wanted);
        self.marks = marks;
    }
}

/// The part of their height that houses are drawn with from so far away: all of it down in the streets,
/// and less the more of the district is in sight, so that they do not hide the streets behind them.
fn height(distance: f32) -> f32 {
    let share = ((distance - 350.0) / 1_150.0).clamp(0.0, 1.0);
    1.0 - 0.55 * share * share * (3.0 - 2.0 * share)
}

/// Something that shines, in a colour.
fn tinted(one: Instance, tint: Vec3) -> Instance {
    Instance {
        appearance: Appearance {
            tint,
            ..Appearance::DEFAULT
        },
        ..unseen(one)
    }
}

/// Meshes that lie or stand where they are, and what stands among them.
#[derive(Default)]
struct Laid {
    meshes: Vec<MeshId>,
    instances: Vec<InstanceId>,
    stands: Vec<Stand>,
}

impl Laid {
    /// Adds a mesh, if there is anything in it.
    fn lay(
        &mut self,
        world: &mut Drawn,
        mold: &Mold,
        material: MaterialId,
        casts: bool,
    ) -> Option<InstanceId> {
        if mold.is_empty() {
            return None;
        }
        let mesh = world.add_mesh(&mold.0);
        self.meshes.push(mesh);
        let one = copy(mesh, material, Mat4::IDENTITY);
        let id = world.add_instance(if casts { one } else { unseen(one) });
        self.instances.push(id);
        Some(id)
    }

    fn clear(&mut self, world: &mut Drawn) {
        for instance in self.instances.drain(..) {
            world.remove_instance(instance);
        }
        for stand in self.stands.drain(..) {
            stand.remove(world);
        }
        for mesh in self.meshes.drain(..) {
            world.remove_mesh(mesh);
        }
    }
}

impl Stand {
    fn remove(self, world: &mut Drawn) {
        if let Some((id, _)) = self.shown {
            world.remove_instance(id);
        }
    }

    fn new(what: Planted) -> Self {
        let place =
            facing(placed(what.at, 0.0), what.to) * Mat4::from_scale(Vec3::splat(what.scale));
        Self {
            what,
            place,
            is_small: !what.name.starts_with("tree") && !what.name.starts_with("bush"),
            shown: None,
        }
    }

    /// Draws it as it is seen from `eye`, or not at all.
    fn focus(&mut self, world: &mut Drawn, kit: &Kit, eye: Vec3) {
        let distance = self.place.w_axis.truncate().distance(eye);
        let model = kit
            .thing(self.what.name)
            .filter(|_| !self.is_small || distance < SMALL);
        let Some(model) = model else {
            if let Some((id, _)) = self.shown.take() {
                world.remove_instance(id);
            }
            return;
        };
        let mesh = model.mesh(distance, self.what.scale);
        if self.shown.is_some_and(|(_, shown)| shown == mesh) {
            return;
        }
        let one = Instance {
            appearance: Appearance {
                tint: self.what.tint,
                ..Appearance::DEFAULT
            },
            ..copy(mesh, kit.of_things, self.place)
        };
        match self.shown {
            Some((id, _)) => {
                world.set_instance(id, one);
                self.shown = Some((id, mesh));
            }
            None => self.shown = Some((world.add_instance(one), mesh)),
        }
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
            illuminance: 70_000.0,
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
            brightness: 13_500.0,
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
