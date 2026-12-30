//! Cameras. The flat board is the same scene seen straight on, so 2D and 3D share
//! one projection and the view can glide from one to the other.

use eframe::egui::{Pos2, Rect, pos2};
use glam::{Mat3, Quat, Vec2, Vec3, vec2, vec3};

use crate::gpu::Scene;
use crate::store::Cam;

/// 1 / tan(fov / 2) for a 50 degree lens
const LENS: f32 = 2.144_507;
pub const MIN_Z: f32 = 0.004;
pub const MAX_Z: f32 = 6.0;

#[derive(Clone, Copy)]
pub struct Eye {
    pub pos: Vec3,
    pub rot: Quat,
}

impl Eye {
    /// Straight-on view equal to `screen = world * z + (x, y)`.
    pub fn flat(c: Cam, screen: Vec2) -> Eye {
        let mid = (screen * 0.5 - vec2(c.x, c.y)) / c.z;
        Eye { pos: mid.extend(-screen.y * 0.5 * LENS / c.z), rot: Quat::IDENTITY }
    }
    pub fn mix(self, to: Eye, t: f32) -> Eye {
        Eye { pos: self.pos.lerp(to.pos, t), rot: self.rot.slerp(to.rot, t) }
    }
}

#[derive(Clone, Copy)]
pub struct View {
    pub eye: Vec3,
    /// world -> camera
    pub rot: Mat3,
    pub rect: Rect,
    /// points per world unit at distance 1
    pub focal: f32,
}

impl View {
    pub fn new(eye: Eye, rect: Rect) -> View {
        View { eye: eye.pos, rot: Mat3::from_quat(eye.rot.inverse()), rect, focal: rect.height() * 0.5 * LENS }
    }
    /// Screen position and distance; None when behind the camera.
    pub fn project(&self, p: Vec3) -> Option<(Pos2, f32)> {
        let v = self.rot * (p - self.eye);
        (v.z > 1.0).then(|| {
            let c = self.rect.center();
            (pos2(c.x + v.x * self.focal / v.z, c.y + v.y * self.focal / v.z), v.z)
        })
    }
    /// Direction from the eye through a screen point.
    pub fn ray(&self, p: Pos2) -> Vec3 {
        let d = p - self.rect.center();
        self.rot.transpose() * vec3(d.x, d.y, self.focal)
    }
    pub fn scene(&self, grid: f32, srgb: bool) -> Scene {
        let row = |i| self.rot.row(i).extend(0.0).to_array();
        Scene {
            rows: [row(0), row(1), row(2)],
            proj: [LENS * self.rect.height() / self.rect.width(), LENS, grid, srgb as u32 as f32],
        }
    }
}

pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

pub fn to_world(c: Cam, p: Vec2) -> Vec2 {
    (p - vec2(c.x, c.y)) / c.z
}

/// Zooms by `k`, keeping the world point under `at` where it is.
pub fn zoom_at(c: Cam, at: Vec2, k: f32) -> Cam {
    let z = (c.z * k).clamp(MIN_Z, MAX_Z);
    let p = at - to_world(c, at) * z;
    Cam { x: p.x, y: p.y, z }
}

pub fn fit(r: crate::layout::R, screen: Vec2) -> Cam {
    let z = ((screen - 90.0).max(Vec2::splat(50.0)) / r.size.max(Vec2::ONE)).min_element().clamp(MIN_Z, 1.6);
    let p = screen * 0.5 - r.center() * z;
    Cam { x: p.x, y: p.y, z }
}

/// Between two flat cameras: zoom changes evenly and the middle of the screen moves smoothly.
pub fn glide(a: Cam, b: Cam, screen: Vec2, t: f32) -> Cam {
    let t = ease(t);
    let z = a.z * (b.z / a.z).powf(t);
    // moving in step with the visible size keeps the target from rushing past
    let k = if (b.z - a.z).abs() < 1e-5 { t } else { (1.0 / z - 1.0 / a.z) / (1.0 / b.z - 1.0 / a.z) };
    let m = to_world(a, screen * 0.5).lerp(to_world(b, screen * 0.5), k);
    let p = screen * 0.5 - m * z;
    Cam { x: p.x, y: p.y, z }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::R;

    #[test]
    fn flat_eye_matches_the_2d_camera() {
        let rect = Rect::from_min_size(pos2(200.0, 50.0), eframe::egui::vec2(1200.0, 800.0));
        let screen = vec2(1200.0, 800.0);
        for c in [Cam { x: 30.0, y: -90.0, z: 0.7 }, Cam { x: -900.0, y: 400.0, z: 0.02 }] {
            let v = View::new(Eye::flat(c, screen), rect);
            let w = vec2(512.0, 777.0);
            let (p, _) = v.project(w.extend(0.0)).unwrap();
            assert!((p.x - 200.0 - (w.x * c.z + c.x)).abs() < 0.05 && (p.y - 50.0 - (w.y * c.z + c.y)).abs() < 0.05);
            let ray = v.ray(p);
            let hit = v.eye + ray * (-v.eye.z / ray.z);
            assert!((hit.truncate() - w).length() < 0.2 / c.z);
        }
    }

    #[test]
    fn zoom_keeps_the_cursor_point() {
        let c = Cam { x: 10.0, y: 20.0, z: 0.5 };
        let at = vec2(300.0, 200.0);
        let d = zoom_at(c, at, 1.7);
        assert!((to_world(c, at) - to_world(d, at)).length() < 1e-2);
    }

    #[test]
    fn fit_and_glide_end_where_they_should() {
        let s = vec2(1000.0, 700.0);
        let r = R { min: vec2(-500.0, 100.0), size: vec2(9000.0, 2000.0) };
        let b = fit(r, s);
        assert!(to_world(b, Vec2::ZERO).cmple(r.min).all() && to_world(b, s).cmpge(r.max()).all());
        let g = glide(Cam { x: 0.0, y: 0.0, z: 1.0 }, b, s, 1.0);
        assert!((g.x - b.x).abs() < 0.5 && (g.y - b.y).abs() < 0.5 && (g.z - b.z).abs() < 1e-4);
    }
}
