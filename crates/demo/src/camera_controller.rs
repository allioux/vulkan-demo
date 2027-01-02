use std::time::Duration;

use engine::Camera;
use nalgebra_glm::{Vec3, vec3};

use crate::{
    collision::CollisionWorld,
    walker::{Intent, Walker},
};

const LOOK_SENSITIVITY: f32 = 0.003;
const MAX_FRAME_DELTA: Duration = Duration::from_millis(100);
const MAX_PITCH: f32 = std::f32::consts::FRAC_PI_2 - 0.001;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ControlKey {
    Forward,
    Backward,
    Left,
    Right,
    Jump,
    Speed,
}

#[derive(Default)]
struct Keys {
    forward: bool,
    backward: bool,
    left: bool,
    right: bool,
    jump: bool,
    speed: bool,
}

impl Keys {
    /// Sum of the pressed directions, not normalized.
    fn direction(&self, forward: Vec3, yaw: f32) -> Vec3 {
        let right = vec3(yaw.sin(), -yaw.cos(), 0.0);
        let axis = |positive: bool, negative: bool| {
            f32::from(u8::from(positive)) - f32::from(u8::from(negative))
        };
        forward * axis(self.forward, self.backward) + right * axis(self.right, self.left)
    }
}

pub(crate) struct CameraController {
    camera: Camera,
    yaw: f32,
    pitch: f32,
    keys: Keys,
    mouse_delta: (f64, f64),
    /// What the player walks on. Without it, the camera stays in place.
    ground: Option<(CollisionWorld, Walker)>,
}

impl CameraController {
    pub(crate) fn new(camera: Camera, world: Option<CollisionWorld>) -> Self {
        let direction = vec3(
            camera.target[0] - camera.eye[0],
            camera.target[1] - camera.eye[1],
            camera.target[2] - camera.eye[2],
        );
        let horizontal_distance =
            (direction[0] * direction[0] + direction[1] * direction[1]).sqrt();

        Self {
            camera,
            yaw: direction[1].atan2(direction[0]),
            pitch: direction[2].atan2(horizontal_distance),
            keys: Keys::default(),
            mouse_delta: (0.0, 0.0),
            ground: world.map(|world| (world, Walker::new(camera.eye.into()))),
        }
    }

    pub(crate) fn camera(&self) -> Camera {
        self.camera
    }

    pub(crate) fn set_key(&mut self, key: ControlKey, pressed: bool) {
        let state = match key {
            ControlKey::Forward => &mut self.keys.forward,
            ControlKey::Backward => &mut self.keys.backward,
            ControlKey::Left => &mut self.keys.left,
            ControlKey::Right => &mut self.keys.right,
            ControlKey::Jump => &mut self.keys.jump,
            ControlKey::Speed => &mut self.keys.speed,
        };
        *state = pressed;
    }

    pub(crate) fn add_mouse_delta(&mut self, delta: (f64, f64)) {
        self.mouse_delta.0 += delta.0;
        self.mouse_delta.1 += delta.1;
    }

    pub(crate) fn clear_input(&mut self) {
        self.keys = Keys::default();
        self.mouse_delta = (0.0, 0.0);
    }

    pub(crate) fn update(&mut self, delta: Duration) {
        let (mouse_x, mouse_y) = self.mouse_delta;
        self.mouse_delta = (0.0, 0.0);
        self.yaw = (self.yaw - mouse_x as f32 * LOOK_SENSITIVITY + std::f32::consts::PI)
            .rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        self.pitch = (self.pitch - mouse_y as f32 * LOOK_SENSITIVITY).clamp(-MAX_PITCH, MAX_PITCH);

        let delta = delta.min(MAX_FRAME_DELTA);
        let eye = match &mut self.ground {
            Some((world, walker)) => {
                let forward = vec3(self.yaw.cos(), self.yaw.sin(), 0.0);
                let direction = self.keys.direction(forward, self.yaw);
                let intent = Intent {
                    direction: direction.try_normalize(1e-6).unwrap_or_default(),
                    run: self.keys.speed,
                    jump: self.keys.jump,
                };
                walker.advance(world, &intent, delta);
                walker.eye()
            }
            None => self.camera.eye.into(),
        };
        let target = eye + self.forward();
        self.camera.eye = eye.into();
        self.camera.target = target.into();
    }

    fn forward(&self) -> Vec3 {
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        vec3(cos_pitch * cos_yaw, cos_pitch * sin_yaw, sin_pitch)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use engine::Camera;

    use super::{CameraController, ControlKey, MAX_PITCH};
    use crate::collision::{CollisionWorld, tests::quad};

    const CAMERA: Camera = Camera {
        eye: [0.0; 3],
        target: [1.0, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
        fov_y_radians: std::f32::consts::FRAC_PI_4,
        near_plane: 0.1,
        far_plane: 1000.0,
    };

    fn controller() -> CameraController {
        CameraController::new(CAMERA, None)
    }

    /// Stands on a wide floor, with the eyes at the origin.
    fn standing() -> CameraController {
        let floor = quad([-50.0, -50.0, -1.65], [100.0, 0.0, 0.0], [0.0, 100.0, 0.0]);
        CameraController::new(CAMERA, CollisionWorld::new(floor.to_vec()))
    }

    /// Returns where a second of walking with the keys leads.
    fn walk(mut controller: CameraController, keys: &[ControlKey]) -> [f32; 3] {
        for key in keys {
            controller.set_key(*key, true);
        }
        for _ in 0..60 {
            controller.update(Duration::from_millis(16));
        }
        controller.camera().eye
    }

    fn assert_vec_close(actual: [f32; 3], expected: [f32; 3]) {
        for index in 0..3 {
            assert!(
                (actual[index] - expected[index]).abs() < 1e-5,
                "component {index}: expected {}, got {}",
                expected[index],
                actual[index]
            );
        }
    }

    #[test]
    fn walks_level_wherever_the_player_looks() {
        for mouse_y in [-100.0, 0.0, 100.0] {
            let mut controller = standing();
            controller.add_mouse_delta((0.0, mouse_y));
            let eye = walk(controller, &[ControlKey::Forward]);
            assert!(eye[0] > 3.0, "{eye:?}");
            assert!(eye[1].abs() < 0.01 && eye[2].abs() < 0.01, "{eye:?}");
        }
    }

    #[test]
    fn stays_in_place_without_ground() {
        let eye = walk(controller(), &[ControlKey::Forward, ControlKey::Jump]);
        assert_vec_close(eye, [0.0; 3]);
    }

    #[test]
    fn diagonal_movement_is_not_faster() {
        let straight = walk(standing(), &[ControlKey::Forward]);
        let diagonal = walk(standing(), &[ControlKey::Forward, ControlKey::Right]);
        assert!(diagonal[0] > 0.0 && diagonal[1] < 0.0);
        assert!((diagonal[0].hypot(diagonal[1]) - straight[0]).abs() < 0.05);
    }

    #[test]
    fn speed_key_runs() {
        let walking = walk(standing(), &[ControlKey::Forward]);
        let running = walk(standing(), &[ControlKey::Forward, ControlKey::Speed]);
        assert!(running[0] > walking[0] * 1.5);
    }

    #[test]
    fn large_frame_deltas_are_clamped() {
        let mut controller = standing();
        controller.set_key(ControlKey::Forward, true);
        controller.update(Duration::from_secs(10));
        let eye = controller.camera().eye;
        assert!(eye[0] > 0.0 && eye[0] < 0.6, "{eye:?}");
    }

    #[test]
    fn clear_input_releases_keys_and_pending_look() {
        let mut controller = standing();
        controller.set_key(ControlKey::Forward, true);
        controller.add_mouse_delta((50.0, 25.0));
        controller.clear_input();
        let eye = walk(controller, &[]);
        assert!(eye.iter().all(|value| value.abs() < 0.01), "{eye:?}");
    }

    #[test]
    fn mouse_right_turns_toward_the_right() {
        let mut controller = controller();
        controller.add_mouse_delta((100.0, 0.0));
        controller.update(Duration::ZERO);

        let camera = controller.camera();
        let direction = [
            camera.target[0] - camera.eye[0],
            camera.target[1] - camera.eye[1],
            camera.target[2] - camera.eye[2],
        ];
        let yaw = -0.3_f32;
        assert_vec_close(direction, [yaw.cos(), yaw.sin(), 0.0]);
    }

    #[test]
    fn pitch_is_clamped_before_becoming_degenerate() {
        let mut controller = controller();
        controller.add_mouse_delta((0.0, -1_000_000.0));
        controller.update(Duration::ZERO);
        let camera = controller.camera();
        assert!(camera.target[2] - camera.eye[2] > MAX_PITCH.sin() - 1e-5);
        assert!(camera.target[0] - camera.eye[0] > 1e-4);

        controller.add_mouse_delta((0.0, 2_000_000.0));
        controller.update(Duration::ZERO);
        let camera = controller.camera();
        assert!(camera.target[2] - camera.eye[2] < -MAX_PITCH.sin() + 1e-5);
        assert!(camera.target[0] - camera.eye[0] > 1e-4);
    }
}
