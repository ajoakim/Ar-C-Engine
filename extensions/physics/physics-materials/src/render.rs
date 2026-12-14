use crate::state::Look;
use engine_sdk::{Vec3, pbr_shade};

/// One sphere of a picture: its look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Swatch {
    pub look: Look,
}

/// A grid of lit spheres, `cols` per row, each in a `cell` x `cell` square, shaded with the
/// engine's CPU PBR reference (`pbr_shade`: GGX, one sun and one fill, hemispheric ambient). The
/// spheres' emission is added. Returns `(width, height, rgb)`; the encoding is a square root
/// (`+ - * /` and `sqrt` only), so the picture is the same on every platform.
pub fn render_spheres(swatches: &[Swatch], cols: u32, cell: u32) -> (u32, u32, Vec<u8>) {
    let rows = (swatches.len() as u32).div_ceil(cols.max(1));
    let (w, h) = (cols * cell, rows * cell);
    let mut rgb = vec![0_u8; (w * h * 3) as usize];
    let sun = (Vec3::new(-0.45, 0.75, 0.55).normalize(), Vec3::splat(3.2));
    let fill = (
        Vec3::new(0.7, 0.2, 0.4).normalize(),
        Vec3::new(0.5, 0.55, 0.7),
    );
    let ambient = Vec3::splat(0.5);
    let view = Vec3::Z;
    for y in 0..h {
        for x in 0..w {
            let (cx, cy) = (x / cell, y / cell);
            let i = (cy * cols + cx) as usize;
            let (u, v) = (
                (f64::from(x % cell) + 0.5) / f64::from(cell) * 2.0 - 1.0,
                1.0 - (f64::from(y % cell) + 0.5) / f64::from(cell) * 2.0,
            );
            let r = 0.86;
            let d2 = (u * u + v * v) / (r * r);
            // A dark gradient behind the spheres.
            let bg = 0.05 + 0.04 * (1.0 - f64::from(y % cell) / f64::from(cell));
            let mut c = Vec3::splat(bg as f32);
            if let Some(s) = swatches.get(i)
                && d2 <= 1.0
            {
                let nz = (1.0 - d2).sqrt();
                let n = Vec3::new((u / r) as f32, (v / r) as f32, nz as f32).normalize();
                let e = Vec3::from_array(s.look.emissive);
                c = pbr_shade(&s.look.to_pbr(), n, view, &[sun, fill], ambient) + e;
            }
            let o = ((y * w + x) * 3) as usize;
            for k in 0..3 {
                let t = c[k] / (1.0 + c[k]); // Reinhard
                rgb[o + k] = (t.max(0.0).sqrt().min(1.0) * 255.0 + 0.5) as u8;
            }
        }
    }
    (w, h, rgb)
}
