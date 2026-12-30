use std::time::Duration;

use engine::Camera;
use nalgebra_glm::{Vec3, vec3};

const MOVE_SPEED: f32 = 3.0;
const FAST_MULTIPLIER: f32 = 4.0;
const LOOK_SENSITIVITY: f32 = 0.003;
const MAX_FRAME_DELTA: Duration = Duration::from_millis(100);
const MAX_PITCH: f32 = std::f32::consts::FRAC_PI_2 - 0.001;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ControlKey {
    Forward,
    Backward,
    Left,
    Right,
    Up,
    Down,
    Speed,
}

#[derive(Default)]
struct Keys {
    forward: bool,
    backward: bool,
    left: bool,
    right: bool,
    up: bool,
    down: bool,
    speed: bool,
}

pub(crate) struct CameraController {
    camera: Camera,
    yaw: f32,
    pitch: f32,
    keys: Keys,
    mouse_delta: (f64, f64),
}

impl CameraController {
    pub(crate) fn new(camera: Camera) -> Self {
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
            ControlKey::Up => &mut self.keys.up,
            ControlKey::Down => &mut self.keys.down,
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

        let forward = self.forward();
        let right = vec3(self.yaw.sin(), -self.yaw.cos(), 0.0);
        let mut movement = Vec3::zeros();
        if self.keys.forward {
            movement += forward;
        }
        if self.keys.backward {
            movement -= forward;
        }
        if self.keys.right {
            movement += right;
        }
        if self.keys.left {
            movement -= right;
        }
        if self.keys.up {
            movement += Vec3::z();
        }
        if self.keys.down {
            movement -= Vec3::z();
        }

        let speed = if self.keys.speed {
            MOVE_SPEED * FAST_MULTIPLIER
        } else {
            MOVE_SPEED
        };
        let delta = delta.min(MAX_FRAME_DELTA).as_secs_f32();
        let eye = vec3(self.camera.eye[0], self.camera.eye[1], self.camera.eye[2]);
        let eye = if movement.norm_squared() > 0.0 {
            eye + movement.normalize() * (speed * delta)
        } else {
            eye
        };
        let target = eye + forward;
        self.camera.eye = [eye[0], eye[1], eye[2]];
        self.camera.target = [target[0], target[1], target[2]];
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

    fn controller() -> CameraController {
        CameraController::new(Camera {
            eye: [0.0; 3],
            target: [1.0, 0.0, 0.0],
            up: [0.0, 0.0, 1.0],
            fov_y_radians: 45.0_f32.to_radians(),
            near_plane: 0.1,
            far_plane: 1000.0,
        })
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
    fn forward_moves_along_the_view() {
        let mut controller = controller();
        controller.set_key(ControlKey::Forward, true);
        controller.update(Duration::from_millis(100));

        let camera = controller.camera();
        assert_vec_close(camera.eye, [0.3, 0.0, 0.0]);
        assert_vec_close(camera.target, [1.3, 0.0, 0.0]);
    }

    #[test]
    fn diagonal_movement_is_normalized() {
        let mut controller = controller();
        controller.set_key(ControlKey::Forward, true);
        controller.set_key(ControlKey::Right, true);
        controller.update(Duration::from_millis(100));

        let eye = controller.camera().eye;
        let distance = eye.iter().map(|value| value * value).sum::<f32>().sqrt();
        assert!((distance - 0.3).abs() < 1e-5);
        assert!(eye[0] > 0.0);
        assert!(eye[1] < 0.0);
    }

    #[test]
    fn vertical_keys_move_in_world_space() {
        let mut controller = controller();
        controller.set_key(ControlKey::Up, true);
        controller.update(Duration::from_millis(100));
        assert_vec_close(controller.camera().eye, [0.0, 0.0, 0.3]);

        controller.set_key(ControlKey::Up, false);
        controller.set_key(ControlKey::Down, true);
        controller.update(Duration::from_millis(100));
        assert_vec_close(controller.camera().eye, [0.0; 3]);
    }

    #[test]
    fn speed_modifier_multiplies_movement() {
        let mut controller = controller();
        controller.set_key(ControlKey::Forward, true);
        controller.set_key(ControlKey::Speed, true);
        controller.update(Duration::from_millis(100));

        assert_vec_close(controller.camera().eye, [1.2, 0.0, 0.0]);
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

    #[test]
    fn forward_follows_a_pitched_view() {
        let mut controller = controller();
        controller.add_mouse_delta((0.0, -100.0));
        controller.update(Duration::ZERO);
        let before = controller.camera();
        let direction = [
            before.target[0] - before.eye[0],
            before.target[1] - before.eye[1],
            before.target[2] - before.eye[2],
        ];

        controller.set_key(ControlKey::Forward, true);
        controller.update(Duration::from_millis(100));
        let eye = controller.camera().eye;
        assert_vec_close(
            eye,
            [direction[0] * 0.3, direction[1] * 0.3, direction[2] * 0.3],
        );
        assert!(eye[2] > 0.0);
    }

    #[test]
    fn large_frame_deltas_are_clamped() {
        let mut controller = controller();
        controller.set_key(ControlKey::Forward, true);
        controller.update(Duration::from_secs(10));

        assert_vec_close(controller.camera().eye, [0.3, 0.0, 0.0]);
    }

    #[test]
    fn clear_input_releases_keys_and_pending_look() {
        let mut controller = controller();
        controller.set_key(ControlKey::Forward, true);
        controller.add_mouse_delta((50.0, 25.0));
        controller.clear_input();
        controller.update(Duration::from_secs(1));

        let camera = controller.camera();
        assert_vec_close(camera.eye, [0.0; 3]);
        assert_vec_close(camera.target, [1.0, 0.0, 0.0]);
    }
}
