//! Vehicles: a body whose rear follows its front as on a road, wheels that turn and steer, lamps,
//! and people on bicycles who pedal as fast as they go.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use glam::{DVec2, Mat4, Quat, Vec3};
use greenwave_sim::geometry::bend;
use greenwave_sim::network::Way;
use greenwave_sim::vehicle::{Kind, Place, Vehicle};
use greenwave_sim::world::World;
use render_engine::world::{Appearance, Instance, MaterialId, MeshId};

use super::mold::{chance, pick, placed};
use super::streets::ROAD_UP;
use super::{copy, facing};
use crate::kit::{Body, Kit, Wheel};
use crate::ui::rgb;

/// Nearer than this many metres a vehicle has wheels that turn, and beyond it is one shape.
const NEAR: f32 = 270.0;
/// Metres a bicycle goes in one turn of its cranks.
const GEAR: f32 = 4.6;
/// A little larger than life, or nobody would see them from up here.
const RIDER: f32 = 1.12;
/// How long before a turn people say that they will.
const SAYS: f64 = 45.0;

const RED: u32 = 0xff2a1a;
const ORANGE: u32 = 0xff9a1f;

/// The paint of cars: mostly white, black and grey, as on any road.
const CARS: [u32; 16] = [
    0xeeeeea, 0xe4e6e6, 0x1f2225, 0x2a2d31, 0x3b3f44, 0x8f969b, 0xa9afb2, 0x6b7278, 0xb8babb,
    0x9e2f24, 0xb33a2c, 0x2c4a6e, 0x46647f, 0x1f2f45, 0x47654d, 0xc9b48c,
];
const VANS: [u32; 6] = [0xf1f1ee, 0xf1f1ee, 0xe9e9e4, 0xd8a02a, 0x3f5f80, 0x8b9196];
const TRACTORS: [u32; 6] = [0xb23a2b, 0x35587f, 0xe9e8e2, 0x2f6a4c, 0xd18a26, 0x3a3f45];
const TRAILERS: [u32; 5] = [0xeceae3, 0xe2e4e4, 0x3f6f9f, 0xd9a43a, 0x9aa5a0];
const COATS: [u32; 8] = [
    0x1fa3a3, 0xe07a1f, 0x7a4fb0, 0xd23f6a, 0xe6c229, 0x2f6fb5, 0xd9d9d2, 0x5b8f3a,
];
const IVORY: u32 = 0xe9dcb4;
/// All of one company.
const BUSES: u32 = 0xc8402c;

/// Where the parts of a vehicle have got to, from one picture to the next.
#[derive(Clone, Copy, Debug)]
struct Track {
    /// Under its rear axle, and under its trailer's.
    rear: DVec2,
    trailer: DVec2,
    /// Where its front axle was last, and how far it has come.
    front: DVec2,
    gone: f64,
    picture: u64,
}

/// Draws a load after what pulls it: the point `long` metres behind `front` on the line that the
/// last one was on, and the way it looks.
fn pulled(front: DVec2, last: DVec2, long: f64, to: DVec2) -> (DVec2, DVec2) {
    let mut ahead = (front - last).normalize_or(to);
    // Nothing folds up, however large the step was.
    if ahead.dot(to) < -0.4 {
        ahead = to;
    }
    (front - ahead * long, ahead)
}

#[derive(Default)]
pub struct Traffic {
    tracks: HashMap<usize, Track>,
    picture: u64,
}

/// What is drawn of a picture's vehicles.
pub struct Painter<'a> {
    pub kit: &'a Kit,
    pub glow: MaterialId,
    pub eye: Vec3,
    /// Seconds, for what blinks.
    pub time: f64,
    pub wanted: Vec<Instance>,
}

impl Painter<'_> {
    fn part(&mut self, mesh: MeshId, tint: Vec3, place: Mat4) {
        self.wanted.push(Instance {
            appearance: Appearance {
                tint,
                ..Appearance::DEFAULT
            },
            ..copy(mesh, self.kit.of_vehicles, place)
        });
    }

    /// A lamp that is on.
    fn lamp(&mut self, place: Mat4, at: Vec3, size: Vec3, color: u32) {
        let place = place * Mat4::from_translation(at) * Mat4::from_scale(size);
        self.wanted.push(Instance {
            appearance: Appearance {
                tint: rgb(color),
                ..Appearance::DEFAULT
            },
            ..super::unseen(copy(self.kit.lamp, self.glow, place))
        });
    }

    fn wheels(&mut self, wheels: &[Wheel], mesh: MeshId, place: Mat4, gone: f64, steer: f32) {
        for wheel in wheels {
            let turned = (gone / f64::from(wheel.radius)).rem_euclid(std::f64::consts::TAU) as f32;
            // Ahead is x: rolling on turns a wheel about its axle, z, to the right.
            let hand = if wheel.at.z < 0.0 { PI } else { 0.0 };
            let steer = if wheel.steers { steer } else { 0.0 };
            let roll = if hand > 0.0 { turned } else { -turned };
            let turn = Quat::from_rotation_y(steer + hand) * Quat::from_rotation_z(roll);
            let place = place
                * Mat4::from_scale_rotation_translation(Vec3::splat(wheel.scale), turn, wheel.at);
            self.part(mesh, Vec3::ONE, place);
        }
    }

    fn body(&mut self, body: &Body, tint: Vec3, place: Mat4, near: bool, gone: f64, steer: f32) {
        if !near {
            self.part(body.far, tint, place);
            return;
        }
        self.part(body.paint, tint, place);
        self.part(body.trim, Vec3::ONE, place);
        self.wheels(&body.wheels, body.wheel, place, gone, steer);
    }
}

/// The body a trip's car has, and its paint.
fn look(trip: usize) -> (&'static str, Vec3) {
    let trip = trip as u64;
    let kind = chance(trip, 61);
    let name = match kind {
        kind if kind < 0.26 => "small",
        kind if kind < 0.48 => "saloon",
        kind if kind < 0.70 => "estate",
        kind if kind < 0.84 => "suv",
        kind if kind < 0.95 => "van",
        _ => "taxi",
    };
    let tint = match name {
        "taxi" => rgb(IVORY),
        "van" => pick(&VANS, chance(trip, 62)),
        _ => pick(&CARS, chance(trip, 62)),
    };
    (name, tint)
}

/// The way a vehicle is about to turn, or is turning.
fn turning(sim: &World, me: &Vehicle) -> Option<Way> {
    let network = &sim.district.network;
    match me.place {
        Place::Turn(turn) => Some(network.turns[turn].way),
        Place::Link(link, lane) => {
            if network.link(link).length - me.at > SAYS {
                return None;
            }
            let next = me.route.get(me.leg + 1)?;
            let lanes = &network.onward[link];
            let turns = lanes.get(lane)?.iter().chain(lanes.iter().flatten());
            let mut found = turns.map(|turn| &network.turns[*turn]);
            Some(found.find(|turn| turn.to == *next)?.way)
        }
    }
}

impl Traffic {
    pub fn clear(&mut self) {
        self.tracks.clear();
    }

    /// Everybody on the road. `seen` gives the place and heading of a trip's front.
    pub fn paint(
        &mut self,
        painter: &mut Painter,
        sim: &World,
        seen: impl Fn(usize) -> Option<(DVec2, DVec2)>,
    ) {
        self.picture += 1;
        for me in sim.vehicles.iter().flatten() {
            if let Some((at, to)) = seen(me.trip) {
                self.one(painter, sim, me, at, to);
            }
        }
        let picture = self.picture;
        self.tracks.retain(|_, track| track.picture == picture);
    }

    fn one(&mut self, painter: &mut Painter, sim: &World, me: &Vehicle, at: DVec2, to: DVec2) {
        let kit = painter.kit;
        let (name, tint) = match me.kind {
            Kind::Car => look(me.trip),
            Kind::Lorry => ("tractor", pick(&TRACTORS, chance(me.trip as u64, 63))),
            Kind::Bus => ("bus", rgb(BUSES)),
            Kind::Bicycle => ("", pick(&COATS, chance(me.trip as u64, 64))),
        };
        let body = (!name.is_empty()).then(|| kit.body(name));
        let scale = if body.is_some() { 1.0 } else { RIDER };
        // Where its axles are, from its middle, and how far its front is ahead of that.
        let wheels = body.map_or(&kit.cyclists.wheels, |body| &body.wheels);
        let half = body.map_or(0.88, |body| body.half);
        let front = wheels
            .iter()
            .map(|wheel| wheel.at.x)
            .fold(f32::MIN, f32::max);
        let rear = wheels
            .iter()
            .map(|wheel| wheel.at.x)
            .fold(f32::MAX, f32::min);
        let [half, front, rear] = [half, front, rear].map(|part| f64::from(part * scale));

        let axle = at - to * (half - front);
        let long = front - rear;
        let coupling = f64::from(kit.coupling);
        let trailer = kit.body("trailer");
        let behind = -f64::from(
            trailer.wheels.iter().map(|wheel| wheel.at.x).sum::<f32>()
                / trailer.wheels.len().max(1) as f32,
        );
        let fresh = Track {
            rear: axle - to * long,
            trailer: axle - to * (front + coupling + behind),
            front: axle,
            gone: f64::from(chance(me.trip as u64, 65)) * 40.0,
            picture: self.picture,
        };
        let track = self.tracks.entry(me.trip).or_insert(fresh);
        let step = axle.distance(track.front);
        if step > 45.0 {
            *track = fresh;
        }
        let (rear_at, ahead) = pulled(axle, track.rear, long, to);
        track.rear = rear_at;
        track.gone += step.min(45.0);
        track.front = axle;
        track.picture = self.picture;
        let steer = bend(ahead, to).clamp(-0.6, 0.6) as f32;
        let middle = axle - ahead * front;
        let place = facing(placed(middle, ROAD_UP), ahead);
        let gone = track.gone;
        let near = painter.eye.distance(place.w_axis.truncate()) < NEAR;

        let is_braking = me.brakes || (me.speed < 0.2 && !me.kind.is_bicycle());
        let Some(body) = body else {
            let place = place
                * Mat4::from_rotation_x(steer * (me.speed as f32 / 5.0).min(1.0) * 0.5)
                * Mat4::from_scale(Vec3::splat(RIDER));
            rider(
                painter,
                me,
                place,
                tint,
                near,
                gone / f64::from(RIDER),
                steer,
            );
            if is_braking {
                painter.lamp(place, kit.cyclists.tail, Vec3::new(0.14, 0.16, 0.20), RED);
            }
            return;
        };
        painter.body(body, tint, place, near, gone, steer);
        // From afar lamps are drawn larger, or they would be lost.
        let more = if near { 1.0 } else { 1.6 };
        let mut last = (place, body.tail);
        if me.kind == Kind::Lorry {
            let hitch = middle - ahead * coupling;
            let track = self
                .tracks
                .get_mut(&me.trip)
                .expect("it was put there above");
            let (at, ahead) = pulled(hitch, track.trailer, behind, ahead);
            track.trailer = at;
            let place = facing(placed(hitch, ROAD_UP), ahead);
            let tint = pick(&TRAILERS, chance(me.trip as u64, 66));
            painter.body(trailer, tint, place, near, gone, 0.0);
            last = (place, trailer.tail);
        }
        if is_braking {
            for lamp in last.1 {
                painter.lamp(last.0, lamp, Vec3::new(0.22, 0.26, 0.46) * more, RED);
            }
        }
        let blinks = (painter.time * 1.4 + f64::from(chance(me.trip as u64, 67))).fract() < 0.55;
        let hand = match turning(sim, me) {
            Some(Way::Left | Way::Back) => 0,
            Some(Way::Right) => 1,
            _ => return,
        };
        if blinks {
            let size = Vec3::new(0.26, 0.24, 0.26) * more;
            painter.lamp(place, body.head[hand], size, ORANGE);
            // Outside the brake lamp.
            let aside = Vec3::new(0.0, 0.05, if hand == 0 { -0.16 } else { 0.16 });
            painter.lamp(last.0, last.1[hand] + aside, size, ORANGE);
        }
    }
}

fn rider(
    painter: &mut Painter,
    me: &Vehicle,
    place: Mat4,
    tint: Vec3,
    near: bool,
    gone: f64,
    steer: f32,
) {
    let kit = painter.kit;
    let all = &kit.cyclists;
    if !near {
        painter.part(all.far, tint, place);
        return;
    }
    let who = (chance(me.trip as u64, 68) * all.trims.len() as f32) as usize;
    painter.part(all.trims[who.min(all.trims.len() - 1)], Vec3::ONE, place);
    painter.part(all.coat, tint, place);
    // Whoever brakes or stands does not pedal: the legs go on from where they were.
    let turn = (gone as f32 / GEAR).fract() * all.legs.len() as f32;
    painter.part(
        all.legs[(turn as usize).min(all.legs.len() - 1)],
        Vec3::ONE,
        place,
    );
    for wheel in &all.wheels {
        let turned = (gone / f64::from(wheel.radius)).rem_euclid(f64::from(TAU)) as f32;
        let steer = if wheel.steers { steer } else { 0.0 };
        let turn = Quat::from_rotation_y(steer) * Quat::from_rotation_z(-turned);
        painter.part(
            all.wheel,
            Vec3::ONE,
            place * Mat4::from_rotation_translation(turn, wheel.at),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rear_follows_its_front_round_a_corner_and_cuts_it() {
        // Ten metres east, then north, in steps of a quarter of a metre.
        let path = |along: f64| {
            if along < 10.0 {
                (DVec2::new(along, 0.0), DVec2::X)
            } else {
                (DVec2::new(10.0, along - 10.0), DVec2::Y)
            }
        };
        let mut rear = DVec2::new(-2.7, 0.0);
        let mut least = f64::MAX;
        for step in 0..160 {
            let (front, to) = path(f64::from(step) * 0.25);
            let (at, ahead) = pulled(front, rear, 2.7, to);
            assert!((front.distance(at) - 2.7).abs() < 1e-9);
            assert!(ahead.dot(rear - at) <= 0.05, "it does not roll back");
            rear = at;
            least = least.min(rear.distance(DVec2::new(10.0, 0.0)));
        }
        assert!(least > 0.3, "the rear wheels cut the corner");
        assert!((rear.x - 10.0).abs() < 0.01, "and come into line");
    }

    #[test]
    fn who_turns_says_so_and_who_stands_shows_it() {
        let district = greenwave_sim::scenario::Bundled::find("kolde-ring").unwrap();
        let mut game = crate::game::Game::default();
        game.begin(district);
        let session = game.session.as_mut().unwrap();
        for _ in 0..1_600 {
            session.world.tick();
        }
        let mut drawn = render_engine::world::World::mirrored();
        let kit = Kit::new(&mut drawn, &crate::kit::read().unwrap()).unwrap();
        let glow = drawn.add_material(&render_engine::material::StandardMaterial::default());
        let mut painter = Painter {
            kit: &kit,
            glow,
            eye: Vec3::ZERO,
            time: 0.0,
            wanted: Vec::new(),
        };
        let sim = &game.session.as_ref().unwrap().world;
        Traffic::default().paint(&mut painter, sim, |trip| game.place(trip));
        let lit = |color: u32| {
            let wanted = painter.wanted.iter();
            wanted
                .filter(|one| one.appearance.tint == rgb(color))
                .count()
        };
        let turning = sim
            .vehicles
            .iter()
            .flatten()
            .filter(|me| matches!(turning(sim, me), Some(Way::Left | Way::Right | Way::Back)));
        assert!(turning.count() > 3);
        assert!(lit(ORANGE) >= 2, "nobody indicates");
        assert!(lit(RED) >= 10, "nobody stands");
    }

    #[test]
    fn paint_and_body_stay_with_a_trip_and_differ_from_trip_to_trip() {
        assert_eq!(look(7), look(7));
        let mut names: Vec<_> = (0..200).map(|trip| look(trip).0).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 6);
    }
}
