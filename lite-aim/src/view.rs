pub const WIDTH: u32 = 1600;
pub const HEIGHT: u32 = 1080;

#[derive(Clone, Copy)]
pub struct View {
    pub aspect: f32,
    pub vfov: f32,
    pub hfov_deg: f32,
    pub pixel: [f32; 2],
}

impl View {
    pub fn new(hfov: f32, w: f32, h: f32, dpi: f32, stretch: bool) -> Self {
        let (w, h) = (w.max(1.), h.max(1.));
        let aspect = if stretch {
            WIDTH as f32 / HEIGHT as f32
        } else {
            w / h
        };
        // Keep the vertical coverage of a 16:9 game. Recomputing vfov for
        // the narrower buffer would cancel the horizontal magnification.
        let vfov = valorant_vfov_rad(hfov, if stretch { 16. / 9. } else { aspect });
        let hfov_deg = (2. * ((vfov * 0.5).tan() * aspect).atan()).to_degrees();
        let pixel = if stretch {
            [w / WIDTH as f32, h / HEIGHT as f32]
        } else {
            [1. / dpi; 2]
        };
        Self {
            aspect,
            vfov,
            hfov_deg,
            pixel,
        }
    }
}

pub fn valorant_vfov_rad(fov_x_deg: f32, aspect: f32) -> f32 {
    let half_x_rad = (fov_x_deg as f64).to_radians() * 0.5;
    let safe_aspect = (aspect.max(0.1)) as f64;
    (2.0 * (half_x_rad.tan() / safe_aspect).atan()) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretch_is_twenty_percent_wider_at_1080p() {
        let native = View::new(103., 1920., 1080., 1., false);
        let stretched = View::new(103., 1920., 1080., 1., true);
        assert_eq!(native.vfov, stretched.vfov);
        assert!((native.aspect / stretched.aspect - 1.2).abs() < 0.0001);
        assert!(stretched.hfov_deg < native.hfov_deg);
        assert_eq!(stretched.pixel, [1.2, 1.]);
        assert_eq!(native.pixel, [1., 1.]);
    }

    #[test]
    fn window_and_dpi_do_not_change_stretched_projection() {
        let small = View::new(103., 1280., 720., 1.5, true);
        let full = View::new(103., 1920., 1080., 1., true);
        assert_eq!(small.aspect, full.aspect);
        assert_eq!(small.vfov, full.vfov);
        assert_eq!(small.pixel, [0.8, 2. / 3.]);
        let native = View::new(103., 1024., 768., 2., false);
        assert_eq!(native.pixel, [0.5; 2]);
        assert!((native.hfov_deg - 103.).abs() < 0.001);
    }
}
