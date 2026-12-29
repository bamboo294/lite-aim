use macroquad::prelude::{vec3, Camera3D, Projection, Vec3};

use crate::config::{EYE_HEIGHT, VALORANT_YAW_DEG_PER_COUNT};

/// Converts a Valorant horizontal FOV (in degrees, e.g. `103.0` on 16:9)
/// to vertical FOV (in radians) using double-precision trigonometry.
pub fn valorant_vfov_rad(fov_x_deg: f32, aspect: f32) -> f32 {
    let half_x_rad = (fov_x_deg as f64).to_radians() * 0.5;
    let safe_aspect = (aspect.max(0.1)) as f64;
    (2.0 * (half_x_rad.tan() / safe_aspect).atan()) as f32
}

#[derive(Debug, Clone)]
pub struct FpsCamera {
    pub position: Vec3,
    /// Stored in `f64` to prevent floating-point drift over long aiming sessions.
    pub yaw_deg: f64,
    pub pitch_deg: f64,
}

impl Default for FpsCamera {
    fn default() -> Self {
        Self {
            position: vec3(0.0, EYE_HEIGHT, 0.0),
            yaw_deg: 0.0,
            pitch_deg: 0.0,
        }
    }
}

impl FpsCamera {
    /// Applies raw integer mouse counts using Valorant's exact `0.07` deg/count yaw scale.
    pub fn apply_raw_counts(&mut self, dx: i64, dy: i64, sensitivity: f32) {
        let scale = sensitivity as f64 * VALORANT_YAW_DEG_PER_COUNT;
        self.yaw_deg = (self.yaw_deg + dx as f64 * scale).rem_euclid(360.0);
        self.pitch_deg = (self.pitch_deg - dy as f64 * scale).clamp(-89.0, 89.0);
    }

    pub fn forward(&self) -> Vec3 {
        let yaw = self.yaw_deg.to_radians();
        let pitch = self.pitch_deg.to_radians();
        let cos_pitch = pitch.cos();
        vec3(
            (yaw.sin() * cos_pitch) as f32,
            pitch.sin() as f32,
            (-yaw.cos() * cos_pitch) as f32,
        )
        .normalize()
    }

    pub fn recenter(&mut self) {
        self.yaw_deg = 0.0;
        self.pitch_deg = 0.0;
    }

    pub fn to_macroquad_camera(&self, fov_x_deg: f32, width: f32, height: f32) -> Camera3D {
        let safe_height = height.max(1.0);
        let aspect = width.max(1.0) / safe_height;
        Camera3D {
            position: self.position,
            target: self.position + self.forward(),
            up: Vec3::Y,
            fovy: valorant_vfov_rad(fov_x_deg, aspect),
            aspect: Some(aspect),
            projection: Projection::Perspective,
            z_near: 0.05,
            z_far: 100.0,
            ..Default::default()
        }
    }
}

/// Analytic ray-sphere intersection.
/// Returns the closest non-negative distance `t` along `dir` (assumed normalized).
pub fn ray_sphere_hit(origin: Vec3, dir: Vec3, center: Vec3, radius: f32) -> Option<f32> {
    let oc = origin - center;
    let a = dir.dot(dir);
    let half_b = oc.dot(dir);
    let c = oc.dot(oc) - radius * radius;
    let discriminant = half_b * half_b - a * c;
    if discriminant < 0.0 {
        return None;
    }
    let sqrt_d = discriminant.sqrt();
    let t_near = (-half_b - sqrt_d) / a;
    if t_near >= 0.0 {
        return Some(t_near);
    }
    let t_far = (-half_b + sqrt_d) / a;
    if t_far >= 0.0 {
        return Some(t_far);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valorant_fov_103_at_16_9_is_exact() {
        let fov_y_deg = valorant_vfov_rad(103.0, 16.0 / 9.0).to_degrees();
        assert!((fov_y_deg - 70.53278).abs() < 0.001, "got {fov_y_deg}");
    }

    #[test]
    fn exact_valorant_360_turn_count() {
        let mut cam = FpsCamera::default();
        // At sens = 0.35, 1 count = 0.0245 deg => 14694 counts = 360.003 deg
        cam.apply_raw_counts(14694, 0, 0.35);
        assert!(
            (cam.yaw_deg - 0.003).abs() < 0.001,
            "expected ~0.003 after 360 turn, got {}",
            cam.yaw_deg
        );
    }

    #[test]
    fn pitch_clamps_and_yaw_scale_match_valorant() {
        let mut cam = FpsCamera::default();
        cam.apply_raw_counts(100, 0, 1.0);
        assert!((cam.yaw_deg - 7.0).abs() < 1e-9, "got {}", cam.yaw_deg);
        assert_eq!(cam.pitch_deg, 0.0);

        cam.apply_raw_counts(0, -50000, 1.0);
        assert!((cam.pitch_deg - 89.0).abs() < 1e-9);

        cam.apply_raw_counts(0, 100000, 1.0);
        assert!((cam.pitch_deg + 89.0).abs() < 1e-9);
    }

    #[test]
    fn forward_direction_matches_fps_axes() {
        let mut cam = FpsCamera::default();
        assert!((cam.forward() - vec3(0.0, 0.0, -1.0)).length() < 1e-5);

        cam.yaw_deg = 90.0;
        assert!((cam.forward() - vec3(1.0, 0.0, 0.0)).length() < 1e-5);

        cam.yaw_deg = 0.0;
        cam.pitch_deg = 45.0;
        let f = cam.forward();
        assert!(f.y > 0.7 && f.z < -0.7);
    }

    #[test]
    fn ray_sphere_intersection_cases() {
        let origin = vec3(0.0, 1.7, 0.0);
        let dir = vec3(0.0, 0.0, -1.0);

        let hit = ray_sphere_hit(origin, dir, vec3(0.0, 1.7, -10.0), 0.25);
        assert!(hit.is_some());
        assert!((hit.unwrap() - 9.75).abs() < 1e-4);

        let miss = ray_sphere_hit(origin, dir, vec3(1.0, 1.7, -10.0), 0.25);
        assert!(miss.is_none());

        let behind = ray_sphere_hit(origin, dir, vec3(0.0, 1.7, 5.0), 0.25);
        assert!(behind.is_none());
    }
}
