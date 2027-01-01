//! A walking player: gravity, jumping, stairs, and sliding along walls.

use std::time::Duration;

use nalgebra_glm::{Vec3, vec3};

use crate::collision::{Capsule, CollisionWorld};

/// Movement is simulated at this rate, whatever the frame rate.
const STEP: f32 = 1.0 / 120.0;
const BODY: Capsule = Capsule {
    radius: 0.35,
    height: 1.8,
};
const EYE_HEIGHT: f32 = 1.65;
const WALK_SPEED: f32 = 5.0;
const RUN_SPEED: f32 = 9.0;
const GROUND_ACCELERATION: f32 = 60.0;
const AIR_ACCELERATION: f32 = 15.0;
const GRAVITY: f32 = 18.0;
/// Reaches about 1.2 m.
const JUMP_SPEED: f32 = 6.6;
const MAX_FALL_SPEED: f32 = 40.0;
/// Highest obstacle climbed without jumping.
const STEP_HEIGHT: f32 = 0.45;
/// How quickly the view catches up after climbing a step, per second.
const VIEW_RECOVERY: f32 = 14.0;
/// Falling this far below the map returns the player to the start.
const FALL_LIMIT: f32 = 20.0;

pub(crate) struct Intent {
    /// Horizontal direction, at most one unit long.
    pub(crate) direction: Vec3,
    pub(crate) run: bool,
    pub(crate) jump: bool,
}

pub(crate) struct Walker {
    start: Vec3,
    feet: Vec3,
    previous: Vec3,
    velocity: Vec3,
    grounded: bool,
    /// Height still hidden from the view after a step.
    view_offset: f32,
    /// Time not simulated yet.
    pending: f32,
}

impl Walker {
    pub(crate) fn new(eye: Vec3) -> Self {
        let feet = eye - Vec3::z() * EYE_HEIGHT;
        Self {
            start: feet,
            feet,
            previous: feet,
            velocity: Vec3::zeros(),
            grounded: false,
            view_offset: 0.0,
            pending: 0.0,
        }
    }

    /// Continues from another place, keeping the start.
    pub(crate) fn teleport(&mut self, eye: Vec3) {
        *self = Self {
            start: self.start,
            ..Self::new(eye)
        };
    }

    pub(crate) fn eye(&self) -> Vec3 {
        let feet = self.previous.lerp(&self.feet, self.pending / STEP);
        feet + Vec3::z() * (EYE_HEIGHT + self.view_offset)
    }

    pub(crate) fn advance(&mut self, world: &CollisionWorld, intent: &Intent, delta: Duration) {
        let delta = delta.as_secs_f32();
        self.view_offset *= (-VIEW_RECOVERY * delta).exp();
        self.pending += delta;
        while self.pending >= STEP {
            self.pending -= STEP;
            self.previous = self.feet;
            self.step(world, intent);
        }
    }

    fn step(&mut self, world: &CollisionWorld, intent: &Intent) {
        self.accelerate(intent);
        let jumping = intent.jump && self.grounded;
        if jumping {
            self.velocity.z = JUMP_SPEED;
            self.grounded = false;
        }
        self.move_sideways(world);
        if self.grounded {
            self.follow_ground(world);
        } else {
            self.fly_through_air(world);
        }
        if self.feet.z < world.floor() - FALL_LIMIT {
            self.teleport(self.start + Vec3::z() * EYE_HEIGHT);
        }
    }

    fn accelerate(&mut self, intent: &Intent) {
        let speed = if intent.run { RUN_SPEED } else { WALK_SPEED };
        let limit = STEP
            * if self.grounded {
                GROUND_ACCELERATION
            } else {
                AIR_ACCELERATION
            };
        let current = vec3(self.velocity.x, self.velocity.y, 0.0);
        let change = intent.direction * speed - current;
        let change = change * (limit / change.norm().max(limit));
        self.velocity += change;
    }

    fn move_sideways(&mut self, world: &CollisionWorld) {
        let motion = vec3(self.velocity.x, self.velocity.y, 0.0) * STEP;
        let wanted = motion.norm();
        if wanted < 1e-6 {
            return;
        }
        let from = self.feet;
        let progress = |to: Vec3| (to - from).dot(&motion) / wanted;
        let mut to = world.resolve(BODY, from + motion);
        if self.grounded
            && progress(to) < wanted * 0.95
            && let Some(above) = climb(world, from, motion)
            && progress(above) > progress(to) + 1e-4
        {
            self.view_offset -= above.z - from.z;
            to = above;
        }
        // Never end inside something: two facing surfaces can defeat `resolve`.
        if !world.is_free(BODY, to) {
            self.velocity.x = 0.0;
            self.velocity.y = 0.0;
            return;
        }
        // Keep only the speed that was not absorbed by walls.
        let moved = (to - from) / STEP;
        let moved = vec3(moved.x, moved.y, 0.0);
        let speed = wanted / STEP;
        let moved = moved * (speed / moved.norm().max(speed));
        self.velocity.x = moved.x;
        self.velocity.y = moved.y;
        self.feet = to;
    }

    /// Stays on slopes and walks down steps instead of falling from them.
    fn follow_ground(&mut self, world: &CollisionWorld) {
        self.velocity.z = 0.0;
        match world.land(BODY, self.feet, STEP_HEIGHT) {
            Some(landing) if landing.walkable => {
                self.feet.z -= landing.distance;
                // Slopes move the view directly; steps are smoothed.
                if landing.distance > 0.1 {
                    self.view_offset += landing.distance;
                }
            }
            _ => self.grounded = false,
        }
    }

    fn fly_through_air(&mut self, world: &CollisionWorld) {
        self.velocity.z = (self.velocity.z - GRAVITY * STEP).max(-MAX_FALL_SPEED);
        let motion = self.velocity.z * STEP;
        if motion < 0.0
            && let Some(landing) = world.land(BODY, self.feet, -motion)
            && landing.walkable
        {
            self.feet.z -= landing.distance;
            self.velocity.z = 0.0;
            self.grounded = true;
            return;
        }
        let to = world.resolve(BODY, self.feet + Vec3::z() * motion);
        if !world.is_free(BODY, to) {
            self.velocity.z = 0.0;
            return;
        }
        // Ceilings stop a jump; steep slopes slow a fall.
        let moved = (to.z - self.feet.z) / STEP;
        self.velocity.z = if motion > 0.0 {
            self.velocity.z.min(moved.max(0.0))
        } else {
            self.velocity.z.max(moved.min(0.0))
        };
        self.feet = to;
    }
}

/// Moves over a low obstacle: up, sideways, and back down.
fn climb(world: &CollisionWorld, from: Vec3, motion: Vec3) -> Option<Vec3> {
    let raised = from + Vec3::z() * STEP_HEIGHT;
    if !world.is_free(BODY, raised) {
        return None;
    }
    // Reach far enough over the edge for the rounded body to rest on it.
    let reach = motion.normalize() * (BODY.radius * 0.3).max(motion.norm());
    let over = world.resolve(BODY, raised + reach);
    let landing = world.land(BODY, over, STEP_HEIGHT)?;
    let height = STEP_HEIGHT - landing.distance;
    if !landing.walkable || height < 0.02 {
        return None;
    }
    let to = raised + motion - Vec3::z() * landing.distance;
    let to = world.resolve(BODY, to);
    world.is_free(BODY, to).then_some(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collision::{Triangle, tests::quad};

    fn box_at(x: [f32; 2], y: [f32; 2], z: [f32; 2]) -> Vec<Triangle> {
        let (w, d, h) = (x[1] - x[0], y[1] - y[0], z[1] - z[0]);
        [
            quad([x[0], y[0], z[1]], [w, 0., 0.], [0., d, 0.]),
            quad([x[0], y[0], z[0]], [w, 0., 0.], [0., 0., h]),
            quad([x[0], y[1], z[0]], [w, 0., 0.], [0., 0., h]),
            quad([x[0], y[0], z[0]], [0., d, 0.], [0., 0., h]),
            quad([x[1], y[0], z[0]], [0., d, 0.], [0., 0., h]),
        ]
        .concat()
    }

    fn world(extra: impl IntoIterator<Item = Triangle>) -> CollisionWorld {
        let mut triangles = quad([-50., -50., 0.], [100., 0., 0.], [0., 100., 0.]).to_vec();
        triangles.extend(extra);
        CollisionWorld::new(triangles).unwrap()
    }

    fn standing() -> Walker {
        Walker::new(vec3(0., 0., EYE_HEIGHT + 0.01))
    }

    fn walk(walker: &mut Walker, world: &CollisionWorld, direction: [f32; 3], seconds: f32) {
        let intent = Intent {
            direction: Vec3::from(direction),
            run: false,
            jump: false,
        };
        for _ in 0..(seconds * 60.0) as usize {
            walker.advance(world, &intent, Duration::from_secs_f32(1.0 / 60.0));
        }
    }

    #[test]
    fn falls_and_stands_at_eye_height() {
        let world = world([]);
        let mut walker = Walker::new(vec3(0., 0., 6.));
        walk(&mut walker, &world, [0.; 3], 2.0);
        assert!(walker.grounded);
        assert!((walker.eye().z - EYE_HEIGHT).abs() < 0.01);
    }

    #[test]
    fn walks_at_a_steady_speed() {
        let world = world([]);
        let mut walker = standing();
        walk(&mut walker, &world, [1., 0., 0.], 2.0);
        assert!((walker.feet.x - 2.0 * WALK_SPEED).abs() < 0.4);
        assert!(walker.feet.z.abs() < 0.01);
    }

    #[test]
    fn slides_along_walls() {
        let world = world(box_at([3., 4.], [-50., 50.], [0., 4.]));
        let mut walker = standing();
        let diagonal = std::f32::consts::FRAC_1_SQRT_2;
        walk(&mut walker, &world, [diagonal, diagonal, 0.], 2.0);
        assert!((walker.feet.x - (3.0 - BODY.radius)).abs() < 0.02);
        assert!(walker.feet.y > 5.0);
    }

    #[test]
    fn climbs_and_descends_stairs() {
        let steps = (0..10).flat_map(|i| {
            let near = 2.0 + i as f32 * 0.5;
            box_at([near, 20.], [-3., 3.], [0., 0.27 * (i + 1) as f32])
        });
        let world = world(steps);
        let mut walker = standing();
        walk(&mut walker, &world, [1., 0., 0.], 3.0);
        assert!((walker.feet.z - 2.7).abs() < 0.02, "{:?}", walker.feet);
        walk(&mut walker, &world, [-1., 0., 0.], 1.0);
        for _ in 0..120 {
            walk(&mut walker, &world, [-1., 0., 0.], 1.0 / 60.0);
            assert!(walker.grounded, "left the stairs at {:?}", walker.feet);
        }
        assert!(walker.feet.z.abs() < 0.02, "{:?}", walker.feet);
    }

    #[test]
    fn tall_obstacles_need_a_jump() {
        let world = world(box_at([2., 20.], [-3., 3.], [0., 0.9]));
        let mut walker = standing();
        walk(&mut walker, &world, [1., 0., 0.], 2.0);
        assert!(walker.feet.x < 2.0 && walker.feet.z < 0.02);
        let jump = Intent {
            direction: vec3(1., 0., 0.),
            run: false,
            jump: true,
        };
        walker.advance(&world, &jump, Duration::from_secs_f32(0.02));
        walk(&mut walker, &world, [1., 0., 0.], 1.5);
        assert!(walker.feet.x > 2.5);
        assert!((walker.feet.z - 0.9).abs() < 0.02);
    }

    #[test]
    fn low_ceilings_stop_jumps_and_climbing() {
        let mut blocks = box_at([2., 20.], [-3., 3.], [0., 0.3]);
        blocks.extend(quad([-50., -50., 2.], [100., 0., 0.], [0., 100., 0.]));
        let world = world(blocks);
        let mut walker = standing();
        let intent = Intent {
            direction: vec3(1., 0., 0.),
            run: true,
            jump: true,
        };
        for _ in 0..240 {
            walker.advance(&world, &intent, Duration::from_secs_f32(1.0 / 60.0));
            assert!(walker.feet.z + BODY.height < 2.01);
        }
        assert!(walker.feet.x < 2.0);
    }

    #[test]
    fn returns_to_the_start_after_falling_out() {
        let world = world([]);
        let mut walker = standing();
        walker.feet = vec3(80., 0., 0.);
        walk(&mut walker, &world, [0.; 3], 4.0);
        assert!(walker.feet.norm() < 0.05, "{:?}", walker.feet);
    }

    #[test]
    fn the_frame_rate_does_not_change_the_path() {
        let world = world([]);
        let run = |rate: u32| {
            let mut walker = standing();
            let intent = Intent {
                direction: vec3(1., 0., 0.),
                run: true,
                jump: true,
            };
            for _ in 0..rate * 2 {
                walker.advance(
                    &world,
                    &intent,
                    Duration::from_secs_f64(1.0 / f64::from(rate)),
                );
            }
            walker.eye()
        };
        assert!((run(30) - run(240)).norm() < 0.15);
    }
}
