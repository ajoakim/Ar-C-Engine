//! Integer-only terrain palette texture (x = height band, y = mask in v1; the dry-to-rock ramp in
//! v2).

pub const PALETTE_W: u32 = 64;
pub const PALETTE_H: u32 = 4;
/// Rows of the generator-v2 palette: texel row `r` is ramp value `q = r / 7`.
pub const PALETTE_H_V2: u32 = 8;
/// Rows of the debug palette (one per cell/level colour selector value).
pub const DEBUG_PALETTE_H: u32 = 16;

/// (start x, colour): sand, green, brown, grey, white.
const BANDS: [(u32, [u32; 3]); 5] = [
    (0, [214, 196, 140]),
    (3, [80, 140, 60]),
    (20, [120, 96, 64]),
    (40, [128, 128, 132]),
    (56, [245, 245, 250]),
];

fn lerp(a: u32, b: u32, num: u32, den: u32) -> u32 {
    (a * (den - num) + b * num) / den
}

fn band_color(x: u32) -> [u32; 3] {
    let mut i = 0;
    while i + 1 < BANDS.len() && x >= BANDS[i + 1].0 {
        i += 1;
    }
    if i + 1 >= BANDS.len() {
        return BANDS[BANDS.len() - 1].1;
    }
    let (x0, c0) = BANDS[i];
    let (x1, c1) = BANDS[i + 1];
    let span = x1 - x0;
    let t = x - x0;
    [
        lerp(c0[0], c1[0], t, span),
        lerp(c0[1], c1[1], t, span),
        lerp(c0[2], c1[2], t, span),
    ]
}

/// RGBA8 palette, `PALETTE_W * PALETTE_H * 4` bytes.
#[must_use]
pub fn palette_rgba8() -> Vec<u8> {
    let tan = [210u32, 180, 120];
    let lush = [60u32, 130, 50];
    let mut out = Vec::with_capacity((PALETTE_W * PALETTE_H * 4) as usize);
    for y in 0..PALETTE_H {
        for x in 0..PALETTE_W {
            let c = band_color(x);
            for k in 0..3 {
                // Dry rows tint toward tan, lush rows toward green.
                let tint = lerp(tan[k], lush[k], y, PALETTE_H - 1);
                let v = (c[k] + tint) / 2;
                out.push(u8::try_from(v.min(255)).unwrap_or(255));
            }
            out.push(255);
        }
    }
    out
}

/// Generator-v2 bands (start x, colour): sand, green, olive-brown, rock, snow. Sand to green is a
/// wide blend (14 columns) so that sub-metre height changes never flip a hard edge.
const BANDS_V2: [(u32, [i32; 3]); 5] = [
    (0, [222, 200, 140]),
    (14, [58, 128, 52]),
    (26, [128, 104, 60]),
    (42, [120, 118, 116]),
    (56, [250, 250, 255]),
];

fn band_color_v2(x: u32) -> [i32; 3] {
    let mut i = 0;
    while i + 1 < BANDS_V2.len() && x >= BANDS_V2[i + 1].0 {
        i += 1;
    }
    if i + 1 >= BANDS_V2.len() {
        return BANDS_V2[BANDS_V2.len() - 1].1;
    }
    let (x0, c0) = BANDS_V2[i];
    let (x1, c1) = BANDS_V2[i + 1];
    let span = (x1 - x0) as i32;
    let t = (x - x0) as i32;
    [
        c0[0] + (c1[0] - c0[0]) * t / span,
        c0[1] + (c1[1] - c0[1]) * t / span,
        c0[2] + (c1[2] - c0[2]) * t / span,
    ]
}

/// Generator-v2 RGBA8 palette, `PALETTE_W * PALETTE_H_V2 * 4` bytes. Row `r` is ramp value
/// `q = r / 7`: rows 0..=3 go from lush to dry tint, rows 3..=7 blend toward rock grey with weight
/// `w = (q - 0.4) / 0.6 = (5 r - 14) / 21` (clamped at 0), reduced to 0 on the snow band so peaks
/// stay white. Integer-only.
#[must_use]
pub fn palette_rgba8_v2() -> Vec<u8> {
    let tan = [210i32, 180, 120];
    let lush = [60i32, 130, 50];
    let rock = [118i32, 116, 112];
    let mut out = Vec::with_capacity((PALETTE_W * PALETTE_H_V2 * 4) as usize);
    for y in 0..PALETTE_H_V2 {
        let ry = y as i32;
        // Lush (row 0) to dry (row 3 onwards).
        let dry = ry.min(3);
        // Rock weight over 21.
        let w = (5 * ry - 14).max(0);
        for x in 0..PALETTE_W {
            let band = band_color_v2(x);
            // Snow weight over 8 on columns 48..=56: tints and rock fade out toward the peaks.
            let snow = (x as i32 - 48).clamp(0, 8);
            for k in 0..3 {
                let tint = lush[k] + (tan[k] - lush[k]) * dry / 3;
                // A quarter tint keeps the bands strong while rows still differ.
                let tinted = band[k] + (tint - band[k]) * (8 - snow) / 32;
                // Rock shade lightens with height.
                let shade = rock[k] + (x as i32) * 40 / 63 - 20;
                let mix = w * (8 - snow) / 8;
                let v = (tinted * (21 - mix) + shade * mix) / 21;
                out.push(u8::try_from(v.clamp(0, 255)).unwrap_or(255));
            }
            out.push(255);
        }
    }
    out
}

/// Effective altitude (m) of generator-v3 palette column `x` (land columns start at 2; see
/// `planetary_core::mesh::climate_column`): `u = x / 64 = 0.03 + 0.97 e / 8000`.
fn v3_altitude_m(x: u32) -> i32 {
    ((x as i32) * 15_625 - 30_000).max(0) * 8 / 970
}

/// Generator-v3 land-cover anchors: effective altitude (m), colour at wet rows and at dry rows.
/// Warm lowlands run from desert (dry) to forest (wet), cooling through steppe and conifer to
/// tundra, bare rock and snow; the effective altitude includes a latitude term, so the same
/// ramp gives boreal forest, tundra and ice caps toward the poles.
const V3_ANCHORS: [(i32, [i32; 3], [i32; 3]); 9] = [
    (0, [70, 100, 54], [156, 136, 92]),
    (300, [62, 96, 50], [148, 130, 88]),
    (1000, [58, 90, 48], [136, 122, 82]),
    (2200, [52, 80, 50], [120, 110, 82]),
    (3300, [100, 102, 82], [116, 108, 92]),
    (3900, [112, 106, 98], [112, 106, 98]),
    (4700, [148, 146, 146], [148, 146, 146]),
    (5900, [220, 224, 234], [220, 224, 234]),
    (8000, [236, 240, 246], [236, 240, 246]),
];

/// Water colour of column 0 (shallow tint).
const V3_WATER: [i32; 3] = [36, 84, 118];

fn v3_land(e: i32, dry_num: i32) -> [i32; 3] {
    let mut i = 0;
    while i + 2 < V3_ANCHORS.len() && e >= V3_ANCHORS[i + 1].0 {
        i += 1;
    }
    let (e0, w0, d0) = V3_ANCHORS[i];
    let (e1, w1, d1) = V3_ANCHORS[i + 1];
    let t = (e - e0).clamp(0, e1 - e0);
    let span = e1 - e0;
    let mut out = [0i32; 3];
    for k in 0..3 {
        // dry_num in 0..=3 (rows 0 wet to 3 dry).
        let a = w0[k] + (d0[k] - w0[k]) * dry_num / 3;
        let b = w1[k] + (d1[k] - w1[k]) * dry_num / 3;
        out[k] = a + (b - a) * t / span;
    }
    out
}

/// Generator-v3 RGBA8 palette, `PALETTE_W * PALETTE_H_V2 * 4` bytes. Columns are the effective
/// altitude (altitude plus a latitude term; column 0 is water, land starts at column 2), rows the
/// ramp value `q = r / 7`: rows 0..=3 go from wet to dry (the moisture proxy), rows 3..=7 blend
/// toward bare rock on steep slopes with weight `(5 r - 14) / 21`, kept at half strength on snow
/// so steep faces show rock through the snow. All land albedos are low enough that the lit colour
/// does not clip. Integer-only.
#[must_use]
pub fn palette_rgba8_v3() -> Vec<u8> {
    let mut out = Vec::with_capacity((PALETTE_W * PALETTE_H_V2 * 4) as usize);
    for y in 0..PALETTE_H_V2 {
        let ry = y as i32;
        let dry = ry.min(3);
        let w = (5 * ry - 14).max(0);
        for x in 0..PALETTE_W {
            let c = if x == 0 {
                V3_WATER
            } else if x == 1 {
                // Water to land: shallow tint blends into the lowland colour.
                let land = v3_land(0, dry);
                [
                    (V3_WATER[0] + land[0]) / 2,
                    (V3_WATER[1] + land[1]) / 2,
                    (V3_WATER[2] + land[2]) / 2,
                ]
            } else {
                let e = v3_altitude_m(x);
                let land = v3_land(e, dry);
                let snow = ((e - 4700) * 8 / 900).clamp(0, 8);
                let mix = w * (16 - snow) / 16;
                let mut v = [0i32; 3];
                for k in 0..3 {
                    let rock = [112, 106, 100][k] + e * 30 / 8000;
                    v[k] = (land[k] * (21 - mix) + rock * mix) / 21;
                }
                v
            };
            for v in c {
                out.push(u8::try_from(v.clamp(0, 255)).unwrap_or(255));
            }
            out.push(255);
        }
    }
    out
}

/// Rocky airless RGBA8 palette, `PALETTE_W * PALETTE_H_V2 * 4` bytes (D-airless-palette). Columns
/// go from dark low ground to bright high ground and crater rims (luminance 0.07..0.55); each row
/// gets a small seeded albedo offset (+-6 per cent) and the whole palette a seeded brightness
/// (0.85..1.15). The main maria-versus-highland variation is the seeded mask shifting the column
/// (`uv_v2` in planetary-core). Exactly neutral grey (red = green = blue); integer-free
/// maths only on the offsets, so one seed always gives the same bytes.
#[must_use]
pub fn palette_rgba8_airless(seed: u64) -> Vec<u8> {
    use engine_sdk::procedural::{splitmix64, unit_f64};
    // Three seeded knots joined linearly: neighbouring rows differ by at most about 11 per cent,
    // so row boundaries never show as terraces.
    let knot = |i: u64| 0.12 * unit_f64(splitmix64(seed ^ splitmix64(0x00A1_B3D0 + i))) - 0.06;
    let bright = 0.85 + 0.3 * unit_f64(splitmix64(seed ^ 0x00B1_6471));
    let offs: Vec<f64> = (0..PALETTE_H_V2)
        .map(|r| {
            let x = f64::from(r) / 3.5;
            let (i, f) = if x < 1.0 { (0, x) } else { (1, x - 1.0) };
            knot(i) + (knot(i + 1) - knot(i)) * f
        })
        .collect();
    let mut out = Vec::with_capacity((PALETTE_W * PALETTE_H_V2 * 4) as usize);
    for off in &offs {
        for x in 0..PALETTE_W {
            let t = f64::from(x) / f64::from(PALETTE_W - 1);
            let lum = ((0.14 + 0.36 * t) * (1.0 + off) * bright).clamp(0.07, 0.55);
            let b = (lum * 255.0 + 0.5) as u8;
            out.extend_from_slice(&[b, b, b, 255]);
        }
    }
    out
}

/// Desert (Mars-like) RGBA8 palette (plains sit at column 0.5, see `DESERT_H_SPAN_M` in planetary-core), `PALETTE_W * PALETTE_H_V2 * 4` bytes. Columns run from dark
/// basalt (dry basin floors, low ground) through iron-oxide red-brown to bright orange-tan (high
/// ground and crater rims); every texel has red > green > blue. Each row gets a small seeded albedo
/// offset (+-6 per cent, three knots joined linearly, no terraces). Seeded dark-versus-bright
/// albedo patches come from the mask shifting the column (`uv_v2` in planetary-core).
#[must_use]
pub fn palette_rgba8_desert(seed: u64) -> Vec<u8> {
    use engine_sdk::procedural::{splitmix64, unit_f64};
    const BASALT0: [f64; 3] = [27.0, 25.0, 24.0];
    const IRON0: [f64; 3] = [138.0, 74.0, 54.0];
    const TAN0: [f64; 3] = [190.0, 128.0, 92.0];
    const KNEE: f64 = 0.5;
    // Seeded hue and value shift of the whole palette (rustier, more ochre, darker or paler
    // worlds); the red-green-blue order is kept (tested).
    let jit = |i: u64, w: f64| {
        1.0 + w * (2.0 * unit_f64(splitmix64(seed ^ splitmix64(0x5EED_C0DE + i))) - 1.0)
    };
    let tint = [jit(0, 0.05), jit(1, 0.09), jit(2, 0.09)];
    let value = jit(3, 0.10);
    let shift = |c: [f64; 3]| [0, 1, 2].map(|k| c[k] * tint[k] * value);
    let (basalt, iron, tan) = (
        [BASALT0[0] * value, BASALT0[1] * value, BASALT0[2] * value],
        shift(IRON0),
        shift(TAN0),
    );
    let knot = |i: u64| 0.12 * unit_f64(splitmix64(seed ^ splitmix64(0x00DE_5E47 + i))) - 0.06;
    let offs: Vec<f64> = (0..PALETTE_H_V2)
        .map(|r| {
            let x = f64::from(r) / 3.5;
            let (i, f) = if x < 1.0 { (0, x) } else { (1, x - 1.0) };
            knot(i) + (knot(i + 1) - knot(i)) * f
        })
        .collect();
    let smooth = |u: f64| u * u * (3.0 - 2.0 * u);
    let mut out = Vec::with_capacity((PALETTE_W * PALETTE_H_V2 * 4) as usize);
    for off in &offs {
        for x in 0..PALETTE_W {
            let t = f64::from(x) / f64::from(PALETTE_W - 1);
            let (a, b, u) = if t < KNEE {
                (basalt, iron, smooth(t / KNEE).powi(2))
            } else {
                (iron, tan, smooth((t - KNEE) / (1.0 - KNEE)))
            };
            let mut c = [0.0; 3];
            for k in 0..3 {
                c[k] = ((a[k] + (b[k] - a[k]) * u) * (1.0 + off)).clamp(8.0, 235.0);
            }
            // The row offset must not flip the channel order at the dark end.
            c[1] = c[1].min(c[0] - 1.0);
            c[2] = c[2].min(c[1] - 1.0);
            out.extend(c.iter().map(|v| (v + 0.5) as u8));
            out.push(255);
        }
    }
    out
}

/// Ice (Europa-like) RGBA8 palette, `PALETTE_W * PALETTE_H_V2 * 4` bytes. The first third is
/// bright white-blue ice (the plains), then it warms through a faint pink-tan to a muted brown of the
/// ridge-line stains (reddish only faintly, as on Europa) at the last columns (the stain drives the column, see `ICE_STAIN_K` in
/// planetary-core). Each row gets a small seeded albedo offset (+-4 per cent, linear knots, no
/// terraces).
#[must_use]
pub fn palette_rgba8_ice(seed: u64) -> Vec<u8> {
    use engine_sdk::procedural::{splitmix64, unit_f64};
    const BLUE: [f64; 3] = [204.0, 222.0, 246.0];
    const WHITE: [f64; 3] = [246.0, 249.0, 252.0];
    const TAN: [f64; 3] = [226.0, 202.0, 188.0];
    const BROWN: [f64; 3] = [178.0, 136.0, 112.0];
    let knot = |i: u64| 0.08 * unit_f64(splitmix64(seed ^ splitmix64(0x0001_CE00 + i))) - 0.04;
    let offs: Vec<f64> = (0..PALETTE_H_V2)
        .map(|r| {
            let x = f64::from(r) / 3.5;
            let (i, f) = if x < 1.0 { (0, x) } else { (1, x - 1.0) };
            knot(i) + (knot(i + 1) - knot(i)) * f
        })
        .collect();
    let smooth = |u: f64| u * u * (3.0 - 2.0 * u);
    let mut out = Vec::with_capacity((PALETTE_W * PALETTE_H_V2 * 4) as usize);
    for off in &offs {
        for x in 0..PALETTE_W {
            let t = f64::from(x) / f64::from(PALETTE_W - 1);
            let (a, b, u) = if t < 0.3 {
                (BLUE, WHITE, smooth(t / 0.3))
            } else if t < 0.65 {
                (WHITE, TAN, smooth((t - 0.3) / 0.35))
            } else {
                (TAN, BROWN, smooth((t - 0.65) / 0.35))
            };
            for k in 0..3 {
                let v = ((a[k] + (b[k] - a[k]) * u) * (1.0 + off)).clamp(8.0, 250.0);
                out.push((v + 0.5) as u8);
            }
            out.push(255);
        }
    }
    out
}

/// Ocean colour per depth tint row of the earth palette (row `r` is the tint `q = r / 7`, see
/// `planetary_core::depth_tint`): turquoise shelf water to deep navy.
const EARTH_OCEAN: [[i32; 3]; 8] = [
    [70, 150, 168],
    [44, 118, 160],
    [30, 92, 146],
    [22, 72, 128],
    [17, 58, 112],
    [13, 46, 98],
    [10, 38, 86],
    [8, 31, 74],
];

/// Earth (dataset planet) RGBA8 palette, `PALETTE_W * PALETTE_H_V2 * 4` bytes. Land columns and
/// rows are those of [`palette_rgba8_v3`]; column 0 is open water and its rows are the depth
/// tint (shallow to deep ocean) instead of the moisture ramp; column 1 blends the shelf water
/// into the lowland colour. Integer-only.
#[must_use]
pub fn palette_rgba8_earth() -> Vec<u8> {
    let mut out = palette_rgba8_v3();
    let stride = (PALETTE_W * 4) as usize;
    for row in 0..PALETTE_H_V2 as usize {
        let water = EARTH_OCEAN[row];
        for k in 0..3 {
            out[row * stride + k] = u8::try_from(water[k]).unwrap_or(0);
        }
        // Column 1: half shelf water, half the lowland colour of column 2.
        let c2 = [
            i32::from(out[row * stride + 8]),
            i32::from(out[row * stride + 9]),
            i32::from(out[row * stride + 10]),
        ];
        for k in 0..3 {
            let shore = (EARTH_OCEAN[0][k] + c2[k]) / 2;
            out[row * stride + 4 + k] = u8::try_from(shore).unwrap_or(0);
        }
    }
    out
}

/// Integer hue ramp (6 sectors of 256 steps) to RGB at full saturation, value `v` (0..=255).
fn hue_rgb(h: u32, v: u32) -> [u32; 3] {
    let sector = (h / 256) % 6;
    let f = h % 256;
    let (r, g, b) = match sector {
        0 => (255, f, 0),
        1 => (255 - f, 255, 0),
        2 => (0, 255, f),
        3 => (0, 255 - f, 255),
        4 => (f, 0, 255),
        _ => (255, 0, 255 - f),
    };
    [r * v / 255, g * v / 255, b * v / 255]
}

/// Debug RGBA8 palette, `PALETTE_W * DEBUG_PALETTE_H * 4` bytes: 16 rows of distinct hues, the
/// columns shade each hue by height (dark at the low end, bright at the high end).
#[must_use]
pub fn debug_palette_rgba8() -> Vec<u8> {
    let mut out = Vec::with_capacity((PALETTE_W * DEBUG_PALETTE_H * 4) as usize);
    for y in 0..DEBUG_PALETTE_H {
        // 16 hues spread over 1536 steps; the stride 7 keeps neighbouring rows far apart.
        let hue = (y * 7 % DEBUG_PALETTE_H) * (6 * 256) / DEBUG_PALETTE_H;
        for x in 0..PALETTE_W {
            let v = 110 + 145 * x / (PALETTE_W - 1);
            for c in hue_rgb(hue, v) {
                out.push(u8::try_from(c.min(255)).unwrap_or(255));
            }
            out.push(255);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length() {
        assert_eq!(palette_rgba8().len(), 64 * 4 * 4);
    }

    #[test]
    fn debug_length_opaque_and_rows_distinct() {
        let p = debug_palette_rgba8();
        assert_eq!(p.len(), (PALETTE_W * DEBUG_PALETTE_H * 4) as usize);
        assert!(p.chunks(4).all(|c| c[3] == 255));
        let row = |y: usize| p[y * PALETTE_W as usize * 4..][..4].to_vec();
        for a in 0..DEBUG_PALETTE_H as usize {
            for b in a + 1..DEBUG_PALETTE_H as usize {
                assert_ne!(row(a), row(b), "rows {a} and {b}");
            }
        }
    }

    #[test]
    fn opaque() {
        assert!(palette_rgba8().chunks(4).all(|p| p[3] == 255));
    }

    fn fnv(bytes: &[u8]) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    #[test]
    fn palette_v1_unchanged() {
        // Recorded from the plan 24 palette (`palette_rgba8`), which v2 must not touch.
        assert_eq!(palette_rgba8().len(), 64 * 4 * 4);
        assert_eq!(fnv(&palette_rgba8()), PALETTE_V1_FNV);
        assert_eq!(fnv(&debug_palette_rgba8()), DEBUG_PALETTE_FNV);
    }

    const PALETTE_V1_FNV: u64 = 1_864_388_963_668_788_041;
    const DEBUG_PALETTE_FNV: u64 = 9_034_359_614_131_302_828;

    fn px(p: &[u8], row: u32, x: u32) -> [i32; 3] {
        let o = ((row * PALETTE_W + x) * 4) as usize;
        [i32::from(p[o]), i32::from(p[o + 1]), i32::from(p[o + 2])]
    }

    fn dist(a: [i32; 3], b: [i32; 3]) -> i32 {
        (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()
    }

    #[test]
    fn v2_length_and_opaque() {
        let p = palette_rgba8_v2();
        assert_eq!(p.len(), (PALETTE_W * 8 * 4) as usize);
        assert!(p.chunks(4).all(|c| c[3] == 255));
    }

    #[test]
    fn v2_band_contrast() {
        let p = palette_rgba8_v2();
        let cols = [0u32, 3, 20, 40, 56];
        let colours: Vec<_> = cols.iter().map(|&x| px(&p, 0, x)).collect();
        for i in 0..colours.len() {
            for j in i + 1..colours.len() {
                assert_ne!(colours[i], colours[j]);
            }
        }
        for i in 0..colours.len() - 1 {
            let d = dist(colours[i], colours[i + 1]);
            assert!(d >= 40, "columns {} and {}: {d}", cols[i], cols[i + 1]);
        }
    }

    #[test]
    fn v2_rock_row_differs_and_snow_stays_white() {
        let p = palette_rgba8_v2();
        for x in [3u32, 20] {
            assert!(dist(px(&p, 0, x), px(&p, 7, x)) >= 40, "column {x}");
        }
        assert_eq!(px(&p, 7, 56), px(&p, 0, 56));
        let snow = px(&p, 7, 63);
        assert!(snow.iter().all(|c| *c >= 245), "{snow:?}");
        // Row 7 on the rock band is grey (channels within 10 of each other).
        let g = px(&p, 7, 40);
        assert!(
            (g[0] - g[2]).abs() <= 10 && (g[0] - g[1]).abs() <= 10,
            "{g:?}"
        );
    }

    #[test]
    fn v2_sand_green_edge_is_a_wide_blend() {
        let p = palette_rgba8_v2();
        for row in 0..PALETTE_H_V2 {
            for x in 0..8 {
                let d = dist(px(&p, row, x), px(&p, row, x + 1));
                assert!(d <= 24, "row {row} columns {x}/{}: {d}", x + 1);
            }
        }
    }

    #[test]
    fn v2_rows_progress_from_lush_to_rock() {
        let p = palette_rgba8_v2();
        // Every ramp step on a land column changes the colour visibly.
        for row in 0..PALETTE_H_V2 - 1 {
            let d = dist(px(&p, row, 20), px(&p, row + 1, 20));
            assert!(d >= 8, "rows {row}/{}: {d}", row + 1);
        }
    }

    #[test]
    fn earth_palette_keeps_land_and_ramps_the_ocean() {
        let e = palette_rgba8_earth();
        let v3 = palette_rgba8_v3();
        assert_eq!(e.len(), v3.len());
        // Land columns (2..) are exactly the v3 land palette.
        for row in 0..PALETTE_H_V2 {
            for x in 2..PALETTE_W {
                assert_eq!(px(&e, row, x), px(&v3, row, x), "row {row} column {x}");
            }
        }
        // Water column: blue-dominant and darkening with depth, shallowest row clearly cyan.
        let mut prev = i32::MAX;
        for row in 0..PALETTE_H_V2 {
            let w = px(&e, row, 0);
            assert!(w[2] > w[0] + 40, "row {row}: {w:?}");
            let lum = w[0] + w[1] + w[2];
            assert!(lum < prev, "row {row} not darker than the row above");
            prev = lum;
        }
        let shallow = px(&e, 0, 0);
        assert!(shallow[1] > 130, "{shallow:?}");
        assert!(e.chunks(4).all(|c| c[3] == 255));
    }

    #[test]
    fn v3_length_opaque_and_no_edge_wrap_white() {
        let p = palette_rgba8_v3();
        assert_eq!(p.len(), (PALETTE_W * PALETTE_H_V2 * 4) as usize);
        assert!(p.chunks(4).all(|c| c[3] == 255));
        // The sampler repeats: the water column must not sit next to white (the 11-06F flats were
        // water blended with snow across the texture edge); column 0 is a water blue, column 63 snow.
        for row in 0..PALETTE_H_V2 {
            let w = px(&p, row, 0);
            assert!(w[2] > w[0] + 40, "water column row {row}: {w:?}");
        }
    }

    #[test]
    fn v3_land_never_clips_under_the_relief_light() {
        // Relief light: ambient 0.18 + intensity 1.8 at the most favourable normal (about 2.0);
        // only the snow columns may exceed 1.0 there. Everything below the snow line keeps every
        // channel below 0.62 of full scale so the lit colour is not a cream or white wash.
        let p = palette_rgba8_v3();
        for row in 0..PALETTE_H_V2 {
            for x in 1..38u32 {
                let c = px(&p, row, x);
                assert!(c.iter().all(|v| *v <= 158), "row {row} column {x}: {c:?}");
            }
        }
    }

    #[test]
    fn v3_ramp_runs_from_land_cover_to_rock_to_snow() {
        let p = palette_rgba8_v3();
        // Dry lowland is tan, wet lowland green, snow white, steep rock grey.
        let dry = px(&p, 3, 4);
        let wet = px(&p, 0, 4);
        assert!(
            dry[0] > dry[2] + 40 && wet[1] > wet[0] + 15,
            "{dry:?} {wet:?}"
        );
        let snow = px(&p, 0, 62);
        assert!(snow.iter().all(|c| *c >= 215), "{snow:?}");
        let rock = px(&p, 7, 10);
        assert!((rock[0] - rock[2]).abs() <= 30, "{rock:?}");
        // Neighbouring columns never jump by more than a soft transition.
        for row in 0..PALETTE_H_V2 {
            for x in 2..PALETTE_W - 1 {
                assert!(
                    dist(px(&p, row, x), px(&p, row, x + 1)) <= 60,
                    "row {row} column {x}"
                );
            }
        }
    }
}
