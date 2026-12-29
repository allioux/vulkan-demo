use nalgebra_glm::{Mat4, vec3};

use crate::error::{RenderError, Result};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub up: [f32; 3],
    pub fov_y_radians: f32,
    pub near_plane: f32,
    pub far_plane: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    /// Column-major model matrix.
    pub model: [[f32; 4]; 4],
}

impl Camera {
    pub(crate) fn validate(&self) -> Result<()> {
        if [self.eye, self.target, self.up]
            .iter()
            .flatten()
            .any(|value| !value.is_finite())
            || !self.fov_y_radians.is_finite()
            || !self.near_plane.is_finite()
            || !self.far_plane.is_finite()
        {
            return Err(RenderError::NonFiniteCamera);
        }
        if self.fov_y_radians <= 0.0 || self.fov_y_radians >= std::f32::consts::PI {
            return Err(RenderError::InvalidCameraFieldOfView(self.fov_y_radians));
        }
        if self.near_plane <= 0.0 || self.near_plane >= self.far_plane {
            return Err(RenderError::InvalidCameraClipPlanes {
                near: self.near_plane,
                far: self.far_plane,
            });
        }

        let eye = vec3(self.eye[0], self.eye[1], self.eye[2]);
        let target = vec3(self.target[0], self.target[1], self.target[2]);
        let up = vec3(self.up[0], self.up[1], self.up[2]);
        let direction = target - eye;
        if direction.norm() <= f32::EPSILON
            || up.norm() <= f32::EPSILON
            || direction.cross(&up).norm() <= f32::EPSILON
        {
            return Err(RenderError::DegenerateCamera);
        }
        Ok(())
    }

    pub(crate) fn matrices(&self, aspect_ratio: f32) -> Result<(Mat4, Mat4)> {
        self.validate()?;
        if !aspect_ratio.is_finite() || aspect_ratio <= 0.0 {
            return Err(RenderError::InvalidCameraAspectRatio(aspect_ratio));
        }

        let view = nalgebra_glm::look_at(
            &vec3(self.eye[0], self.eye[1], self.eye[2]),
            &vec3(self.target[0], self.target[1], self.target[2]),
            &vec3(self.up[0], self.up[1], self.up[2]),
        );
        let mut projection = nalgebra_glm::perspective_rh_zo(
            aspect_ratio,
            self.fov_y_radians,
            self.near_plane,
            self.far_plane,
        );
        projection[(1, 1)] *= -1.0;
        Ok((view, projection))
    }
}

impl Transform {
    pub(crate) fn to_matrix(self) -> Mat4 {
        Mat4::from_fn(|row, column| self.model[column][row])
    }
}

#[cfg(test)]
mod tests {
    use nalgebra_glm::Vec3;

    use super::*;

    fn camera() -> Camera {
        Camera {
            eye: [2.0, 2.0, 2.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 0.0, 1.0],
            fov_y_radians: 45.0_f32.to_radians(),
            near_plane: 0.1,
            far_plane: 10.0,
        }
    }

    #[test]
    fn transform_preserves_column_major_layout() {
        let transform = Transform {
            model: std::array::from_fn(|column| {
                std::array::from_fn(|row| (column * 4 + row) as f32)
            }),
        };
        let matrix = transform.to_matrix();
        for column in 0..4 {
            for row in 0..4 {
                assert_eq!(matrix[(row, column)], transform.model[column][row]);
            }
        }
    }

    #[test]
    fn camera_matrices_use_the_existing_view_and_vulkan_clip_convention() {
        let camera = camera();
        let (view, projection) = camera.matrices(4.0 / 3.0).unwrap();
        let expected_view =
            nalgebra_glm::look_at(&vec3(2.0, 2.0, 2.0), &vec3(0.0, 0.0, 0.0), &Vec3::z());
        let mut expected_projection =
            nalgebra_glm::perspective_rh_zo(4.0 / 3.0, 45.0_f32.to_radians(), 0.1, 10.0);
        expected_projection[(1, 1)] *= -1.0;
        assert_eq!(view, expected_view);
        assert_eq!(projection, expected_projection);
    }

    #[test]
    fn camera_projection_uses_vulkan_zero_to_one_depth() {
        let camera = camera();
        let (_, projection) = camera.matrices(4.0 / 3.0).unwrap();
        let depth_at = |z| {
            let clip_z = projection[(2, 2)] * z + projection[(2, 3)];
            let clip_w = projection[(3, 2)] * z + projection[(3, 3)];
            clip_z / clip_w
        };

        assert!(depth_at(-camera.near_plane).abs() <= 1e-6);
        assert!((depth_at(-camera.far_plane) - 1.0).abs() <= 1e-6);
        assert!(depth_at(-0.15) > 0.0);
    }

    #[test]
    fn accepts_small_but_non_degenerate_camera_distances() {
        let mut small = camera();
        small.eye = [0.0; 3];
        small.target = [0.0001, 0.0, 0.0];
        small.near_plane = 0.000001;
        small.far_plane = 0.01;

        let (view, projection) = small.matrices(1.0).unwrap();
        assert!(view.iter().all(|value| value.is_finite()));
        assert!(projection.iter().all(|value| value.is_finite()));
    }

    #[test]
    fn rejects_invalid_camera_values() {
        let mut non_finite = camera();
        non_finite.eye[0] = f32::NAN;
        assert!(matches!(
            non_finite.validate(),
            Err(RenderError::NonFiniteCamera)
        ));

        let mut invalid_fov = camera();
        invalid_fov.fov_y_radians = 0.0;
        assert!(matches!(
            invalid_fov.validate(),
            Err(RenderError::InvalidCameraFieldOfView(0.0))
        ));

        let mut invalid_planes = camera();
        invalid_planes.near_plane = invalid_planes.far_plane;
        assert!(matches!(
            invalid_planes.validate(),
            Err(RenderError::InvalidCameraClipPlanes { .. })
        ));

        let mut degenerate = camera();
        degenerate.target = degenerate.eye;
        assert!(matches!(
            degenerate.validate(),
            Err(RenderError::DegenerateCamera)
        ));

        let mut zero_up = camera();
        zero_up.up = [0.0; 3];
        assert!(matches!(
            zero_up.validate(),
            Err(RenderError::DegenerateCamera)
        ));

        let mut parallel_up = camera();
        parallel_up.eye = [0.0; 3];
        parallel_up.target = [0.0, 0.0, 1.0];
        parallel_up.up = [0.0, 0.0, 2.0];
        assert!(matches!(
            parallel_up.validate(),
            Err(RenderError::DegenerateCamera)
        ));

        assert!(matches!(
            camera().matrices(0.0),
            Err(RenderError::InvalidCameraAspectRatio(0.0))
        ));
    }
}
