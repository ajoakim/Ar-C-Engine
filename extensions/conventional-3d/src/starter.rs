//! Procedural starter material set (stone, brick, cobble, clay, gravel, plank), ADR-0060.
//!
//! Everything is generated from an integer hash with only `+ - * /` and `sqrt` on `f32`, so the
//! PNGs are reproducible; the checked-in copies under `assets/materials/` come from
//! `cargo run -p conventional-3d --example gen_materials -- --out extensions/conventional-3d/assets/materials`.
//! The maps tile seamlessly.

use std::path::Path;

/// Map edge in texels.
pub const STARTER_SIZE: u32 = 256;

/// Texel scale against the 128 px design size: pixel-unit patterns (brick, plank) and the height
/// slope of the normal maps keep their look at any `STARTER_SIZE`.
const SC: u32 = STARTER_SIZE / 128;

/// Names of the starter materials, in sheet order.
pub const STARTER_NAMES: [&str; 6] = ["stone", "brick", "cobble", "clay", "gravel", "plank"];

struct Maps {
    albedo: Vec<[u8; 3]>,
    height: Vec<f32>,
    roughness: Option<Vec<u8>>,
    ao: bool,
    ron: &'static str,
    normal_k: f32,
}

fn hash(x: u32, y: u32, seed: u32) -> u32 {
    let mut h =
        x.wrapping_mul(0x27d4_eb2d) ^ y.wrapping_mul(0x1656_67b1) ^ seed.wrapping_mul(0x9e37_79b1);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// Tileable value noise; `u`, `v` in `[0, 1)`, `px`, `py` lattice cells across the tile.
fn vnoise(u: f32, v: f32, px: u32, py: u32, seed: u32) -> f32 {
    let (x, y) = (u * px as f32, v * py as f32);
    let (xi, yi) = (x as u32, y as u32);
    let (fx, fy) = (x - xi as f32, y - yi as f32);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let c = |dx: u32, dy: u32| unit(hash((xi + dx) % px, (yi + dy) % py, seed));
    let top = c(0, 0) + (c(1, 0) - c(0, 0)) * sx;
    let bot = c(0, 1) + (c(1, 1) - c(0, 1)) * sx;
    top + (bot - top) * sy
}

fn fbm(u: f32, v: f32, base: u32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut p) = (0.0, 0.5, 0.0, base);
    for o in 0..octaves {
        sum += amp * vnoise(u, v, p, p, seed + o);
        norm += amp;
        amp *= 0.5;
        p *= 2;
    }
    sum / norm
}

/// Tileable Voronoi: (nearest distance, second distance, nearest cell hash), distances in cells.
fn voronoi(u: f32, v: f32, n: u32, seed: u32) -> (f32, f32, u32) {
    let (x, y) = (u * n as f32, v * n as f32);
    let (ci, cj) = (x as i32, y as i32);
    let (mut d1, mut d2, mut id) = (9.0f32, 9.0f32, 0);
    for dj in -1..=1 {
        for di in -1..=1 {
            let (i, j) = (ci + di, cj + dj);
            let (wi, wj) = (i.rem_euclid(n as i32) as u32, j.rem_euclid(n as i32) as u32);
            let h = hash(wi, wj, seed);
            let fx = i as f32 + 0.15 + 0.7 * unit(h);
            let fy = j as f32 + 0.15 + 0.7 * unit(hash(wi, wj, seed + 77));
            let d = ((x - fx) * (x - fx) + (y - fy) * (y - fy)).sqrt();
            if d < d1 {
                d2 = d1;
                d1 = d;
                id = h;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    (d1, d2, id)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn tint(base: [f32; 3], k: f32) -> [u8; 3] {
    base.map(|c| (c * k).clamp(0.0, 255.0) as u8)
}

fn build(
    f: impl Fn(f32, f32, u32, u32) -> ([u8; 3], f32, u8),
) -> (Vec<[u8; 3]>, Vec<f32>, Vec<u8>) {
    let n = STARTER_SIZE;
    let (mut a, mut h, mut r) = (Vec::new(), Vec::new(), Vec::new());
    for y in 0..n {
        for x in 0..n {
            let (c, hh, rr) = f(x as f32 / n as f32, y as f32 / n as f32, x, y);
            a.push(c);
            h.push(hh);
            r.push(rr);
        }
    }
    (a, h, r)
}

fn stone() -> Maps {
    let (albedo, height, r) = build(|u, v, _, _| {
        let n = fbm(u, v, 4, 4, 1);
        let speck = unit(hash((u * 128.0) as u32, (v * 128.0) as u32, 5));
        let k = 0.62 + 0.55 * (n - 0.5) + 0.12 * (speck - 0.5);
        (
            tint([150.0, 146.0, 138.0], k * 1.3),
            n,
            (190.0 + 60.0 * fbm(u, v, 8, 2, 9)) as u8,
        )
    });
    Maps {
        albedo,
        height,
        roughness: Some(r),
        ao: false,
        normal_k: 4.0,
        ron: "(version: 1, roughness: 1.0, height_scale: 0.5)\n",
    }
}

fn brick() -> Maps {
    let (albedo, height, r) = build(|u, v, x, y| {
        let (row, ry) = (y / (32 * SC), y % (32 * SC));
        let off = if row % 2 == 1 { 32 * SC } else { 0 };
        let (bx, col) = ((x + off) % (64 * SC), (x + off) / (64 * SC));
        let edge = bx.min(64 * SC - 1 - bx).min(ry).min(32 * SC - 1 - ry) as f32 / SC as f32;
        let id = hash(col % 2, row, 3);
        let n = fbm(u, v, 8, 3, 2);
        if edge < 2.0 {
            // Mortar.
            (
                tint([168.0, 162.0, 150.0], 0.8 + 0.4 * n),
                0.1 + 0.1 * n,
                255,
            )
        } else {
            let k = 0.8 + 0.4 * unit(id) + 0.25 * (n - 0.5);
            let round = smooth(2.0, 5.0, edge);
            (
                tint([165.0, 78.0, 56.0], k),
                0.45 + 0.4 * round + 0.15 * n,
                (200.0 + 40.0 * n) as u8,
            )
        }
    });
    Maps {
        albedo,
        height,
        roughness: Some(r),
        ao: true,
        normal_k: 5.0,
        ron: "(version: 1, roughness: 0.9, height_scale: 0.6)\n",
    }
}

fn cobble() -> Maps {
    let (albedo, height, r) = build(|u, v, _, _| {
        let (d1, d2, id) = voronoi(u, v, 5, 11);
        let gap = d2 - d1;
        let top = smooth(0.0, 0.22, gap);
        let n = fbm(u, v, 8, 3, 4);
        let k = (0.75 + 0.5 * unit(id)) * (0.55 + 0.45 * top) * (0.85 + 0.3 * n);
        (
            tint([128.0, 126.0, 122.0], k * 1.1),
            0.1 + 0.9 * top * (1.0 - 0.25 * d1),
            (170.0 + 70.0 * n) as u8,
        )
    });
    Maps {
        albedo,
        height,
        roughness: Some(r),
        ao: true,
        normal_k: 4.5,
        ron: "(version: 1, roughness: 0.95, height_scale: 0.7)\n",
    }
}

fn clay() -> Maps {
    let (albedo, height, _) = build(|u, v, _, _| {
        let n = fbm(u, v, 3, 4, 21);
        let fine = fbm(u, v, 32, 2, 22);
        (
            tint([176.0, 98.0, 62.0], 0.85 + 0.3 * n + 0.1 * (fine - 0.5)),
            0.5 + 0.5 * n * 0.6 + 0.2 * fine,
            0,
        )
    });
    Maps {
        albedo,
        height,
        roughness: None,
        ao: false,
        normal_k: 1.5,
        ron: "(version: 1, roughness: 0.7, height_scale: 0.15)\n",
    }
}

fn gravel() -> Maps {
    let (albedo, height, r) = build(|u, v, _, _| {
        let (d1, d2, id) = voronoi(u, v, 14, 31);
        let top = smooth(0.0, 0.2, d2 - d1);
        let base = match id % 3 {
            0 => [120.0, 116.0, 108.0],
            1 => [150.0, 138.0, 118.0],
            _ => [92.0, 90.0, 88.0],
        };
        let k = (0.7 + 0.6 * unit(id >> 4)) * (0.35 + 0.65 * top);
        (
            tint(base, k * 1.1),
            (1.0 - d1 * 0.9).clamp(0.0, 1.0) * (0.2 + 0.8 * top),
            235,
        )
    });
    Maps {
        albedo,
        height,
        roughness: Some(r),
        ao: true,
        normal_k: 6.0,
        ron: "(version: 1, roughness: 0.9, height_scale: 0.8)\n",
    }
}

fn plank() -> Maps {
    let (albedo, height, r) = build(|u, v, x, y| {
        let (row, ry) = (y / (32 * SC), y % (32 * SC));
        // Grain stretches along x: few cells across, many down.
        let grain = vnoise(u, v, 3, 40, 40 + row) * 0.6 + vnoise(u, v, 6, 80, 50 + row) * 0.4;
        let shift = 0.8 + 0.4 * unit(hash(row, 0, 6));
        let _ = x;
        if ry < 2 * SC {
            (tint([40.0, 26.0, 16.0], 1.0), 0.0, 255)
        } else {
            (
                tint([150.0, 98.0, 56.0], shift * (0.7 + 0.6 * grain)),
                0.75 + 0.2 * grain,
                (170.0 + 60.0 * grain) as u8,
            )
        }
    });
    Maps {
        albedo,
        height,
        roughness: Some(r),
        ao: false,
        normal_k: 3.0,
        ron: "(version: 1, roughness: 0.8, height_scale: 0.25)\n",
    }
}

fn normal_map(height: &[f32], k: f32) -> Vec<[u8; 3]> {
    let n = STARTER_SIZE as usize;
    let h = |x: usize, y: usize| height[(y % n) * n + (x % n)];
    let mut out = Vec::with_capacity(n * n);
    for y in 0..n {
        for x in 0..n {
            let dx = h(x + 1, y) - h(x + n - 1, y);
            let dy_up = h(x, y + n - 1) - h(x, y + 1);
            let (nx, ny, nz) = (-dx * k * SC as f32, -dy_up * k * SC as f32, 1.0);
            let len = (nx * nx + ny * ny + nz * nz).sqrt();
            out.push([nx, ny, nz].map(|c| ((c / len * 0.5 + 0.5) * 255.0 + 0.5) as u8));
        }
    }
    out
}

fn save<P: image::PixelWithColorType>(path: &Path, raw: &[u8]) -> Result<(), String> {
    use image::ImageEncoder;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let f = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    PngEncoder::new_with_quality(
        std::io::BufWriter::new(f),
        CompressionType::Best,
        FilterType::Adaptive,
    )
    .write_image(raw, STARTER_SIZE, STARTER_SIZE, P::COLOR_TYPE)
    .map_err(|e| format!("{}: {e}", path.display()))
}

/// Write the starter set: `<dir>/<name>.material.ron` and `<dir>/<name>/{albedo,normal,height,...}.png`.
///
/// # Errors
/// Filesystem or encoder errors as text.
pub fn write_starter_set(dir: &Path) -> Result<(), String> {
    let all = [stone(), brick(), cobble(), clay(), gravel(), plank()];
    for (name, m) in STARTER_NAMES.iter().zip(all) {
        let folder = dir.join(name);
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        std::fs::write(dir.join(format!("{name}.material.ron")), m.ron)
            .map_err(|e| e.to_string())?;
        // Licence sidecar (ADR-0066): the procedural set is original work of this repository.
        std::fs::write(
            folder.join(crate::material_file::SOURCE_FILE),
            format!(
                "(
    source_url: \"https://github.com/ajoakim/Ar-c_engine\",
    licence: \"MIT OR Apache-2.0\",
    credit: \"Ar-c engine procedural starter set\",
    pack: \"starter::{name}\",
)
"
            ),
        )
        .map_err(|e| e.to_string())?;
        let rgb = |v: &[[u8; 3]]| v.iter().flatten().copied().collect::<Vec<u8>>();
        let gray = |v: &[f32]| {
            v.iter()
                .map(|h| (h.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
                .collect::<Vec<u8>>()
        };
        save::<image::Rgb<u8>>(&folder.join("albedo.png"), &rgb(&m.albedo))?;
        save::<image::Rgb<u8>>(
            &folder.join("normal.png"),
            &rgb(&normal_map(&m.height, m.normal_k)),
        )?;
        save::<image::Luma<u8>>(&folder.join("height.png"), &gray(&m.height))?;
        if let Some(r) = &m.roughness {
            save::<image::Luma<u8>>(&folder.join("roughness.png"), r)?;
        }
        if m.ao {
            let ao: Vec<f32> = m.height.iter().map(|h| 0.45 + 0.55 * h).collect();
            save::<image::Luma<u8>>(&folder.join("ao.png"), &gray(&ao))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_set_loads_and_is_deterministic() {
        let d = std::env::temp_dir().join(format!("arc_starter_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        write_starter_set(&d).unwrap();
        for name in STARTER_NAMES {
            let m = crate::load_material_named(&d, name).unwrap();
            let a = m.albedo.as_ref().unwrap();
            assert_eq!((a.width, a.height), (STARTER_SIZE, STARTER_SIZE));
            assert!(m.normal.is_some() && m.height.is_some());
        }
        let first = std::fs::read(d.join("brick").join("albedo.png")).unwrap();
        write_starter_set(&d).unwrap();
        assert_eq!(
            first,
            std::fs::read(d.join("brick").join("albedo.png")).unwrap()
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn noise_tiles_seamlessly() {
        // Value one cell past the tile edge equals the value at the origin.
        let e = 1.0 / 4096.0;
        let (a, b) = (vnoise(0.0, 0.3, 4, 4, 1), vnoise(1.0 - e, 0.3, 4, 4, 1));
        assert!((a - b).abs() < 0.01);
    }
}
