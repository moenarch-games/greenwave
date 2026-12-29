//! The elevated camera: it looks at a place on the ground from a distance, an angle and a bearing.
//! The ground is flat; its two coordinates are the picture's x and z, so north is negative.
use glam::{DVec2, DVec3, Vec2};
use render_engine::scene::{Camera as SceneCamera, ShadowFilter, Tonemapping};

/// The vertical field of view in radians.
pub const FIELD: f32 = 0.66;
/// The highest houses do not reach the near plane, and beyond them it is as far off as it can be: the
/// farther, the finer layers on the ground are told apart.
const NEAR: f32 = 2.0;
const HIGHEST: f64 = 90.0;
const DISTANCE: (f64, f64) = (60.0, 6_000.0);
const PITCH: (f64, f64) = (0.45, 1.5);

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    /// The place on the ground it looks at.
    pub focus: DVec2,
    pub distance: f64,
    /// The bearing it looks along, radians from north clockwise.
    pub yaw: f64,
    /// How far it looks down, radians from level.
    pub pitch: f64,
    /// Where it is going; the values above follow.
    pub wanted: (DVec2, f64),
    /// Half the extent of the district, which it does not leave.
    pub reach: DVec2,
    eye: DVec3,
    target: DVec3,
}

impl Camera {
    #[must_use]
    pub fn over(focus: DVec2, distance: f64) -> Self {
        Self {
            focus,
            distance,
            yaw: 0.0,
            pitch: 1.12,
            wanted: (focus, distance),
            reach: DVec2::splat(1_000.0),
            eye: DVec3::Y,
            target: DVec3::ZERO,
        }
    }

    /// The ways that are right and up on the screen, on the ground.
    fn axes(&self) -> (DVec2, DVec2) {
        let ahead = DVec2::new(self.yaw.sin(), -self.yaw.cos());
        (DVec2::new(-ahead.y, ahead.x), ahead)
    }

    /// Moves over the ground by `by` (right, up) metres.
    pub fn pan(&mut self, by: DVec2) {
        let (right, ahead) = self.axes();
        let limit = self.reach;
        self.wanted.0 = (self.wanted.0 + right * by.x + ahead * by.y).clamp(-limit, limit);
    }

    pub fn turn(&mut self, yaw: f64, pitch: f64) {
        self.yaw += yaw;
        self.pitch = (self.pitch + pitch).clamp(PITCH.0, PITCH.1);
    }

    /// Goes `factor` times as far away, towards `at` on the ground.
    pub fn zoom(&mut self, factor: f64, at: Option<DVec2>) {
        let before = self.wanted.1;
        self.wanted.1 = (before * factor).clamp(DISTANCE.0, DISTANCE.1);
        if let Some(at) = at {
            let share = self.wanted.1 / before;
            let limit = self.reach;
            self.wanted.0 = (at + (self.wanted.0 - at) * share).clamp(-limit, limit);
        }
    }

    /// Follows its wishes for `seconds`.
    pub fn settle(&mut self, seconds: f64) {
        let share = 1.0 - (-seconds * 14.0).exp();
        self.focus += (self.wanted.0 - self.focus) * share;
        self.distance += (self.wanted.1 - self.distance) * share;
        self.target = DVec3::new(self.focus.x, 0.0, self.focus.y);
        let ahead = self.axes().1 * self.pitch.cos();
        let back = DVec3::new(-ahead.x, self.pitch.sin(), -ahead.y);
        self.eye = self.target + back * self.distance;
    }

    /// The ways right, up and ahead in the picture.
    fn frame(&self) -> (DVec3, DVec3, DVec3) {
        let ahead = (self.target - self.eye).normalize_or(DVec3::NEG_Y);
        let right = ahead.cross(DVec3::Y).normalize();
        (right, right.cross(ahead), ahead)
    }

    /// The ray under `pixel` of a `size` frame.
    #[must_use]
    pub fn ray(&self, pixel: Vec2, size: Vec2) -> (DVec3, DVec3) {
        let half = (FIELD / 2.0).tan();
        let x = (2.0 * pixel.x / size.x - 1.0) * half * size.x / size.y;
        let y = (1.0 - 2.0 * pixel.y / size.y) * half;
        let (right, up, ahead) = self.frame();
        let ray = right * f64::from(x) + up * f64::from(y) + ahead;
        (self.eye, ray.normalize())
    }

    /// The place on the ground under `pixel`, unless that is the sky.
    #[must_use]
    pub fn ground(&self, pixel: Vec2, size: Vec2) -> Option<DVec2> {
        let (from, ray) = self.ray(pixel, size);
        (ray.y < -1e-3).then(|| {
            let at = from - ray * (from.y / ray.y);
            DVec2::new(at.x, at.z)
        })
    }

    /// Where `point` shows in a `size` frame, if in front of the camera.
    #[must_use]
    pub fn project(&self, point: DVec3, size: Vec2) -> Option<Vec2> {
        let (right, up, ahead) = self.frame();
        let out = point - self.eye;
        let depth = out.dot(ahead) as f32;
        if depth < NEAR {
            return None;
        }
        let half = (FIELD / 2.0).tan();
        let x = out.dot(right) as f32 / depth / half * size.y / size.x;
        let y = out.dot(up) as f32 / depth / half;
        Some(Vec2::new(1.0 + x, 1.0 - y) / 2.0 * size)
    }

    /// Where it is.
    #[must_use]
    pub fn eye(&self) -> glam::Vec3 {
        self.eye.as_vec3()
    }

    #[must_use]
    pub fn scene(&self) -> SceneCamera {
        SceneCamera {
            eye: self.eye.as_vec3(),
            target: self.target.as_vec3(),
            fov_y: FIELD,
            near: NEAR.max(((self.eye.y - HIGHEST) * 0.6) as f32),
            ev100: 13.35,
            shadow_filter: ShadowFilter::Gaussian,
            // Keeps the kit's paint, which AgX would pale.
            tonemapping: Tonemapping::TonyMcMapface,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_on_screen_is_found_again_on_the_ground() {
        let mut camera = Camera::over(DVec2::new(100.0, -40.0), 500.0);
        camera.settle(10.0);
        let size = Vec2::new(1280.0, 720.0);
        let at = DVec2::new(160.0, 20.0);
        let pixel = camera
            .project(DVec3::new(at.x, 0.0, at.y), size)
            .expect("in view");
        let found = camera.ground(pixel, size).expect("on the ground");
        assert!(found.distance(at) < 0.5, "{found} for {at}");
    }
}
