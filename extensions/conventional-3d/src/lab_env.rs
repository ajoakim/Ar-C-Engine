//! Image-based lighting for the lab (Phase 55, ADR-0070): a small procedural HDR environment.
//!
//! The environment is a function of direction (a three-colour vertical gradient plus up to four
//! smooth-edged lobes: softboxes and a sun), so no image file or licence is involved. Diffuse
//! lighting uses its irradiance as nine spherical-harmonic coefficients; specular lighting uses the
//! function itself at roughness 0 and four prefiltered cube maps (GGX lobe, 32 and 16 texels per
//! face) for roughness 0.25, 0.5, 0.75 and 1, linearly blended in roughness (the split-sum
//! approximation: the lobe is taken round and centred on the reflection vector). The BRDF term is
//! the analytic Lazarov fit the lab already used. Everything is built once per process on the CPU
//! from `+ - * /` and `sqrt` only (f64, no libm) and handed to the GPU as numbers, so both
//! renderers read the same data.

use std::sync::OnceLock;

use engine_sdk::Vec3;

use crate::lab::LabError;

/// Names of the built-in environments ([`EnvMode::parse`]).
pub const ENVIRONMENTS: [&str; 2] = ["studio", "daylight"];

/// Which environment lights a sheet (ADR-0070).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
pub enum EnvMode {
    /// No image-based lighting: the two-colour sky of the sheet (the default; goldens unchanged).
    #[default]
    Off,
    /// A dim room with a large warm key softbox, a cool rim strip and a low fill.
    Studio,
    /// Blue sky, pale horizon, dark ground and a sun.
    Daylight,
}

impl EnvMode {
    /// Parse `off`, `studio` or `daylight`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "off" => Some(Self::Off),
            "studio" => Some(Self::Studio),
            "daylight" => Some(Self::Daylight),
            _ => None,
        }
    }

    /// Lower-case name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Studio => "studio",
            Self::Daylight => "daylight",
        }
    }
}

/// A smooth-edged disc of light: full radiance where `dot(dir, axis) >= inner`, none below `outer`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Lobe {
    pub axis: [f32; 3],
    pub inner: f32,
    pub outer: f32,
    pub radiance: [f32; 3],
}

/// The analytic environment.
#[derive(Debug, Clone, Copy)]
pub(crate) struct EnvDef {
    pub ground: [f32; 3],
    pub horizon: [f32; 3],
    pub ceiling: [f32; 3],
    pub lobes: [Lobe; 4],
}

const NO_LOBE: Lobe = Lobe {
    axis: [0.0, 1.0, 0.0],
    inner: 2.0,
    outer: 3.0,
    radiance: [0.0; 3],
};

fn unit(v: [f32; 3]) -> [f32; 3] {
    Vec3::from(v).normalize().to_array()
}

fn def_of(mode: EnvMode) -> EnvDef {
    match mode {
        EnvMode::Off => unreachable!("no environment data for Off"),
        EnvMode::Studio => EnvDef {
            ground: [0.006, 0.0055, 0.005],
            horizon: [0.02, 0.02, 0.023],
            ceiling: [0.06, 0.063, 0.07],
            lobes: [
                Lobe {
                    axis: unit([-0.62, 0.52, 0.59]),
                    inner: 0.9,
                    outer: 0.72,
                    radiance: [1.5, 1.4, 1.2],
                },
                Lobe {
                    axis: unit([0.84, 0.18, -0.51]),
                    inner: 0.93,
                    outer: 0.8,
                    radiance: [1.2, 1.4, 1.9],
                },
                Lobe {
                    axis: unit([0.5, -0.1, 0.86]),
                    inner: 0.9,
                    outer: 0.55,
                    radiance: [0.28, 0.29, 0.33],
                },
                NO_LOBE,
            ],
        },
        EnvMode::Daylight => EnvDef {
            ground: [0.18, 0.16, 0.13],
            horizon: [0.75, 0.82, 0.92],
            ceiling: [0.22, 0.42, 0.95],
            lobes: [
                Lobe {
                    axis: unit([-0.55, 0.62, 0.56]),
                    inner: 0.992,
                    outer: 0.975,
                    radiance: [60.0, 52.0, 40.0],
                },
                NO_LOBE,
                NO_LOBE,
                NO_LOBE,
            ],
        },
    }
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp3(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a + (b - a) * t
}

/// Radiance of the environment seen along the unit vector `d`.
pub(crate) fn radiance(def: &EnvDef, d: Vec3) -> Vec3 {
    let low = lerp3(
        Vec3::from(def.ground),
        Vec3::from(def.horizon),
        smoothstep(-0.35, 0.0, d.y),
    );
    let mut c = lerp3(low, Vec3::from(def.ceiling), smoothstep(0.0, 0.9, d.y));
    for l in &def.lobes {
        c += Vec3::from(l.radiance) * smoothstep(l.outer, l.inner, d.dot(Vec3::from(l.axis)));
    }
    c
}

/// Prefiltered levels: roughness and texels per face edge.
pub(crate) const LEVELS: [(f32, usize); 4] = [(0.25, 32), (0.5, 16), (0.75, 16), (1.0, 16)];
/// Floats in one level: 6 faces of `n * n` RGB texels.
fn level_floats(n: usize) -> usize {
    6 * n * n * 3
}

/// Built environment: analytic definition, SH irradiance and prefiltered cube maps.
#[derive(Debug)]
pub(crate) struct EnvData {
    pub def: EnvDef,
    /// L00, L1-1, L10, L11, L2-2, L2-1, L20, L21, L22 (radiance projected on the SH basis).
    pub sh: [Vec3; 9],
    /// The four levels of [`LEVELS`] one after the other.
    pub cubes: Vec<f32>,
}

/// Direction through the centre of texel `(i, j)` of face `f` (not normalised).
fn texel_dir(f: usize, s: f64, t: f64) -> [f64; 3] {
    match f {
        0 => [1.0, -t, -s],
        1 => [-1.0, -t, s],
        2 => [s, 1.0, t],
        3 => [s, -1.0, -t],
        4 => [s, -t, 1.0],
        _ => [-s, -t, -1.0],
    }
}

/// Every texel of an `n`-per-edge cube: unit direction and solid angle.
fn cube_dirs(n: usize) -> Vec<([f64; 3], f64)> {
    let mut out = Vec::with_capacity(6 * n * n);
    for f in 0..6 {
        for j in 0..n {
            for i in 0..n {
                let s = (i as f64 + 0.5) / n as f64 * 2.0 - 1.0;
                let t = (j as f64 + 0.5) / n as f64 * 2.0 - 1.0;
                let d = texel_dir(f, s, t);
                let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                let omega = 4.0 / (n * n) as f64 / (len * len * len);
                out.push(([d[0] / len, d[1] / len, d[2] / len], omega));
            }
        }
    }
    out
}

impl EnvData {
    fn build(mode: EnvMode) -> Self {
        let def = def_of(mode);
        // Source samples: the analytic environment on a 32 x 32 cube.
        let src: Vec<([f64; 3], f64, [f64; 3])> = cube_dirs(32)
            .into_iter()
            .map(|(d, w)| {
                let c = radiance(&def, Vec3::new(d[0] as f32, d[1] as f32, d[2] as f32));
                (d, w, [f64::from(c.x), f64::from(c.y), f64::from(c.z)])
            })
            .collect();
        let mut sh = [[0.0f64; 3]; 9];
        for (d, w, c) in &src {
            let (x, y, z) = (d[0], d[1], d[2]);
            let basis = [
                0.282_095,
                0.488_603 * y,
                0.488_603 * z,
                0.488_603 * x,
                1.092_548 * x * y,
                1.092_548 * y * z,
                0.315_392 * (3.0 * z * z - 1.0),
                1.092_548 * x * z,
                0.546_274 * (x * x - y * y),
            ];
            for (k, b) in basis.iter().enumerate() {
                for ch in 0..3 {
                    sh[k][ch] += c[ch] * b * w;
                }
            }
        }
        let sh = sh.map(|v| Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32));

        let mut cubes = Vec::new();
        for (rough, n) in LEVELS {
            let a = f64::from(rough) * f64::from(rough);
            let a2 = a * a;
            for (d, _) in cube_dirs(n) {
                let (mut acc, mut wsum) = ([0.0f64; 3], 0.0f64);
                for (l, omega, c) in &src {
                    let nl = d[0] * l[0] + d[1] * l[1] + d[2] * l[2];
                    if nl <= 0.0 {
                        continue;
                    }
                    let nh2 = (1.0 + nl) * 0.5;
                    let den = nh2 * (a2 - 1.0) + 1.0;
                    let w = a2 / (den * den) * nl * omega;
                    wsum += w;
                    for ch in 0..3 {
                        acc[ch] += w * c[ch];
                    }
                }
                cubes.extend(acc.iter().map(|v| (v / wsum) as f32));
            }
        }
        Self { def, sh, cubes }
    }

    /// Offset in floats of prefiltered level `k` (0-based).
    fn level_offset(k: usize) -> usize {
        LEVELS[..k].iter().map(|(_, n)| level_floats(*n)).sum()
    }

    /// The numbers the GPU pass reads: the definition (41 words), the SH (27) and the cubes.
    pub(crate) fn words(&self) -> Vec<u32> {
        let mut w: Vec<f32> = Vec::new();
        w.extend(self.def.ground);
        w.extend(self.def.horizon);
        w.extend(self.def.ceiling);
        for l in &self.def.lobes {
            w.extend(l.axis);
            w.push(l.inner);
            w.push(l.outer);
            w.extend(l.radiance);
        }
        for c in &self.sh {
            w.extend(c.to_array());
        }
        w.extend(&self.cubes);
        w.into_iter().map(f32::to_bits).collect()
    }
}

/// The cached environment of `mode` (`None` for `Off`).
pub(crate) fn env_data(mode: EnvMode) -> Option<&'static EnvData> {
    static CACHE: [OnceLock<EnvData>; 2] = [OnceLock::new(), OnceLock::new()];
    let slot = match mode {
        EnvMode::Off => return None,
        EnvMode::Studio => 0,
        EnvMode::Daylight => 1,
    };
    Some(CACHE[slot].get_or_init(|| EnvData::build(mode)))
}

/// Diffuse irradiance `E(n)` (so the reflected radiance of a Lambert surface is `albedo * E / pi`).
pub(crate) fn irradiance(sh: &[Vec3; 9], n: Vec3) -> Vec3 {
    let (c1, c2, c3, c4, c5) = (0.429_043, 0.511_664, 0.743_125, 0.886_227, 0.247_708);
    let (x, y, z) = (n.x, n.y, n.z);
    sh[8] * (c1 * (x * x - y * y)) + sh[6] * (c3 * z * z) + sh[0] * c4 - sh[6] * c5
        + (sh[4] * (x * y) + sh[7] * (x * z) + sh[5] * (y * z)) * (2.0 * c1)
        + (sh[3] * x + sh[1] * y + sh[2] * z) * (2.0 * c2)
}

/// Bilinear fetch of prefiltered level `k` along `d` (any length).
fn cube_fetch(cubes: &[f32], k: usize, d: Vec3) -> Vec3 {
    let n = LEVELS[k].1;
    let (ax, ay, az) = (d.x.abs(), d.y.abs(), d.z.abs());
    let (face, sc, tc, ma) = if ax >= ay && ax >= az {
        if d.x >= 0.0 {
            (0, -d.z, -d.y, ax)
        } else {
            (1, d.z, -d.y, ax)
        }
    } else if ay >= az {
        if d.y >= 0.0 {
            (2, d.x, d.z, ay)
        } else {
            (3, d.x, -d.z, ay)
        }
    } else if d.z >= 0.0 {
        (4, d.x, -d.y, az)
    } else {
        (5, -d.x, -d.y, az)
    };
    let nf = n as f32;
    let fx = (sc / ma + 1.0) * 0.5 * nf - 0.5;
    let fy = (tc / ma + 1.0) * 0.5 * nf - 0.5;
    let (xf, yf) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - xf, fy - yf);
    let (x0, y0) = (xf as i32, yf as i32);
    let base = EnvData::level_offset(k);
    let at = |i: i32, j: i32| {
        let (i, j) = (
            i.clamp(0, n as i32 - 1) as usize,
            j.clamp(0, n as i32 - 1) as usize,
        );
        let o = base + ((face * n + j) * n + i) * 3;
        Vec3::new(cubes[o], cubes[o + 1], cubes[o + 2])
    };
    let top = lerp3(at(x0, y0), at(x0 + 1, y0), tx);
    let bot = lerp3(at(x0, y0 + 1), at(x0 + 1, y0 + 1), tx);
    lerp3(top, bot, ty)
}

/// Specular environment radiance along `d` for `rough` (roughness 0 is the function itself).
pub(crate) fn specular(env: &EnvData, d: Vec3, rough: f32) -> Vec3 {
    let rf = rough.clamp(0.0, 1.0) * 4.0;
    let l = (rf.floor() as usize).min(3);
    let t = rf - l as f32;
    let level = |i: usize| {
        if i == 0 {
            radiance(&env.def, d)
        } else {
            cube_fetch(&env.cubes, i - 1, d)
        }
    };
    lerp3(level(l), level(l + 1), t)
}

/// Check a mode name for a flag or Var.
pub fn parse_env(s: &str) -> Result<EnvMode, LabError> {
    EnvMode::parse(s).ok_or(LabError::BadValue(
        "environment must be off, studio or daylight",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_lookup_inverts_the_texel_directions() {
        // Fetching along a texel centre returns that texel (the face mapping and its inverse agree).
        let n = LEVELS[1].1;
        let cubes: Vec<f32> = (0..level_floats(n)).map(|i| (i / 3) as f32).collect();
        let mut all = vec![0.0; EnvData::level_offset(1)];
        all.extend(&cubes);
        for (idx, (d, _)) in cube_dirs(n).into_iter().enumerate().step_by(37) {
            let got = cube_fetch(&all, 1, Vec3::new(d[0] as f32, d[1] as f32, d[2] as f32));
            assert!(
                (got.x - idx as f32).abs() < 0.05,
                "texel {idx} got {}",
                got.x
            );
        }
    }

    #[test]
    fn irradiance_of_a_uniform_sky_is_pi_times_radiance() {
        let def = EnvDef {
            ground: [0.5; 3],
            horizon: [0.5; 3],
            ceiling: [0.5; 3],
            lobes: [NO_LOBE; 4],
        };
        // Project by hand through the builder's path on a custom definition.
        let mut sh = [Vec3::ZERO; 9];
        sh[0] = Vec3::splat(0.5 * 4.0 * std::f32::consts::PI * 0.282_095);
        let e = irradiance(&sh, Vec3::Y);
        assert!((e.x - 0.5 * std::f32::consts::PI).abs() < 1e-3, "{}", e.x);
        assert_eq!(radiance(&def, Vec3::X), Vec3::splat(0.5));
    }

    #[test]
    fn built_environments_are_sane() {
        for mode in [EnvMode::Studio, EnvMode::Daylight] {
            let e = env_data(mode).unwrap();
            // The key softbox side is lit more than the opposite side.
            let lobe = Vec3::from(e.def.lobes[0].axis);
            assert!(irradiance(&e.sh, lobe).length() > irradiance(&e.sh, -lobe).length());
            // Rougher levels are blurrier: the peak shrinks, never grows.
            let peak = |k: usize| cube_fetch(&e.cubes, k, lobe).length();
            assert!(peak(0) >= peak(3) * 0.99, "{} {}", peak(0), peak(3));
            // Roughness 1 is nearly flat: sharp radiance differs far more than the blurred one.
            let (a, b) = (specular(e, lobe, 1.0), specular(e, -lobe, 1.0));
            assert!((a - b).length() < (specular(e, lobe, 0.0) - specular(e, -lobe, 0.0)).length());
            assert!(e.cubes.iter().all(|v| v.is_finite() && *v >= 0.0));
        }
        assert!(env_data(EnvMode::Off).is_none());
    }
}
