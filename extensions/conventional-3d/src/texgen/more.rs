//! More procedural material families (v1.42, ADR-0155): woven cloth, leather, bare, brushed and
//! hammered metal, rust, snow, ice, mud, sand, moss, turf, thatch, ceramic tile, brick, concrete,
//! parquet and carved relief. Same rules as the rest of `texgen`: deterministic integer hashes,
//! tileable, normal map from the height field. Metal comes out in the blue channel of `orm`.

use super::{Field, MaterialMaps, fbm, hash, mix, scale, smooth, vnoise, voronoi};

fn st(a: f32, b: f32, x: f32) -> f32 {
    smooth(((x - a) / (b - a)).clamp(0.0, 1.0))
}

/// `maps` with the albedo multiplied by `k` per channel: one drawing, many colours.
#[must_use]
pub fn tinted(mut maps: MaterialMaps, k: [f32; 3]) -> MaterialMaps {
    for px in maps.albedo.rgba8.chunks_mut(4) {
        for c in 0..3 {
            px[c] = (f32::from(px[c]) * k[c]).clamp(0.0, 255.0).round() as u8;
        }
    }
    maps
}

/// Plain-weave cloth: `threads` warp and weft threads across the tile, over and under, each with
/// its own tone and a fuzz of fibres. `hue` is the thread colour.
#[must_use]
pub fn weave(size: u32, hue: [f32; 3], threads: i32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let (x, y) = (u * threads as f32, v * threads as f32);
        let (ix, iy) = (x.floor() as i32, y.floor() as i32);
        let (fx, fy) = (x - ix as f32, y - iy as f32);
        let warp_over = (ix + iy) % 2 == 0;
        // The thread on top is round across its width and crimps where it dives.
        let (across, along, id) = if warp_over {
            (fx, fy, hash(ix, 0, seed))
        } else {
            (fy, fx, hash(iy, 1, seed))
        };
        let round = (across * std::f32::consts::PI).sin();
        let crimp = (along * std::f32::consts::PI).sin();
        let fuzz = fbm(u, v, 110, 110, 2, seed ^ 3);
        *h = (0.25 + 0.5 * round * (0.6 + 0.4 * crimp) + 0.12 * fuzz).clamp(0.0, 1.0);
        let tone = 0.72 + 0.35 * id + 0.18 * (fuzz - 0.5);
        *c = scale(hue, tone * (0.65 + 0.4 * round));
        *r = 0.88;
        *ao = 0.55 + 0.45 * round * (0.7 + 0.3 * crimp);
    });
    f.finish(1.6)
}

/// Pebbled leather: round grain separated by fine creases, with a few long folds.
#[must_use]
pub fn leather(size: u32, hue: [f32; 3], seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let (d1, d2, id, _, _) = voronoi(u, v, 26, 1.0, seed);
        let edge = d2 - d1;
        let crease = 1.0 - st(0.0, 0.16, edge);
        let dome = st(0.0, 0.45, edge);
        let fold = (fbm(u, v, 3, 3, 3, seed ^ 5) * 9.0).sin().abs();
        let fold = 1.0 - st(0.0, 0.18, fold);
        let tone = 0.85 + 0.25 * hash(id.0, id.1, seed ^ 1);
        *h = (0.35 + 0.4 * dome - 0.3 * crease - 0.2 * fold).clamp(0.0, 1.0);
        *c = scale(hue, tone * (1.0 - 0.45 * crease - 0.3 * fold));
        *r = 0.5 + 0.2 * crease + 0.15 * (1.0 - dome);
        *ao = 1.0 - 0.6 * crease - 0.3 * fold;
    });
    f.finish(1.5)
}

/// Brushed metal: fine streaks along `u`. `base` is the metal's colour (its F0), `rough` its mean
/// roughness. Full metal.
#[must_use]
pub fn brushed_metal(size: u32, base: [f32; 3], rough: f32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each_metal(|u, v, h, c, r, ao, m| {
        let streak = fbm(u, v, 3, 200, 3, seed);
        let scuff = fbm(u, v, 9, 9, 3, seed ^ 7);
        *h = 0.5 + 0.1 * streak;
        *c = scale(base, 0.82 + 0.3 * streak - 0.08 * scuff);
        *r = (rough + 0.14 * (streak - 0.5) + 0.1 * scuff).clamp(0.05, 1.0);
        *ao = 1.0;
        *m = 1.0;
    });
    f.finish(0.5)
}

/// Hammered metal: shallow round dents, each catching the light on its own.
#[must_use]
pub fn hammered_metal(size: u32, base: [f32; 3], rough: f32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each_metal(|u, v, h, c, r, ao, m| {
        let (d1, d2, id, _, _) = voronoi(u, v, 11, 1.0, seed);
        let dent = 1.0 - st(0.0, 0.5, d1);
        let rim = 1.0 - st(0.0, 0.1, d2 - d1);
        let fine = fbm(u, v, 60, 60, 2, seed ^ 2);
        *h = (0.5 + 0.4 * dent * (0.6 + 0.4 * hash(id.0, id.1, seed ^ 9)) - 0.1 * rim)
            .clamp(0.0, 1.0);
        *c = scale(base, 0.8 + 0.25 * dent + 0.1 * fine - 0.2 * rim);
        *r = (rough + 0.08 * fine).clamp(0.05, 1.0);
        *ao = 1.0 - 0.3 * rim;
        *m = 1.0;
    });
    f.finish(2.2)
}

/// Rusted steel: bare grey metal under blooms of rust that are rough, dull and not metal.
#[must_use]
pub fn rusted_metal(size: u32, bare: [f32; 3], seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each_metal(|u, v, h, c, r, ao, m| {
        let bloom = fbm(u, v, 5, 5, 4, seed);
        let rust = st(
            0.45,
            0.6,
            bloom + 0.12 * (fbm(u, v, 30, 30, 2, seed ^ 3) - 0.5),
        );
        let pit = fbm(u, v, 40, 40, 3, seed ^ 8);
        let flake = fbm(u, v, 18, 18, 3, seed ^ 4);
        let orange = mix([0.42, 0.18, 0.07], [0.3, 0.12, 0.06], flake);
        *h = (0.6 - 0.25 * rust + 0.25 * pit * rust + 0.05 * pit).clamp(0.0, 1.0);
        *c = mix(
            scale(bare, 0.8 + 0.3 * pit),
            scale(orange, 0.7 + 0.6 * pit),
            rust,
        );
        *r = 0.3 + 0.65 * rust + 0.1 * pit;
        *ao = 1.0 - 0.45 * rust * (1.0 - pit);
        *m = 1.0 - rust;
    });
    f.finish(2.4)
}

/// Snow: soft drifts, a blue cast in the hollows and a sparkle of ice grains.
#[must_use]
pub fn snow(size: u32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let drift = fbm(u, v, 4, 4, 4, seed);
        let grain = hash((u * 256.0) as i32, (v * 256.0) as i32, seed ^ 5);
        let sparkle = st(0.96, 1.0, grain);
        *h = (0.35
            + 0.35 * drift
            + 0.25 * fbm(u, v, 14, 14, 3, seed ^ 6)
            + 0.05 * fbm(u, v, 32, 32, 2, seed ^ 2))
        .clamp(0.0, 1.0);
        let k = 0.9 + 0.1 * drift;
        *c = mix(
            [0.74 * k, 0.82 * k, 0.95 * k],
            [0.97 * k, 0.98 * k, 1.0 * k],
            drift,
        );
        *c = mix(*c, [0.95, 0.96, 0.98], sparkle * 0.6);
        *c = scale(*c, 0.88);
        *r = 0.7 - 0.45 * sparkle;
        *ao = 0.7 + 0.3 * drift;
    });
    f.finish(2.4)
}

/// Ice: clear blue-white sheet with fractures and trapped bubbles; smooth.
#[must_use]
pub fn ice(size: u32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let (d1, d2, _, _, _) = voronoi(u, v, 5, 1.0, seed);
        let crack = 1.0 - st(0.0, 0.05, d2 - d1);
        let haze = fbm(u, v, 6, 6, 4, seed ^ 1);
        let bubble = st(0.74, 0.8, fbm(u, v, 24, 24, 2, seed ^ 6));
        *h = (0.55 + 0.1 * haze - 0.3 * crack).clamp(0.0, 1.0);
        *c = mix(
            mix([0.45, 0.65, 0.8], [0.8, 0.9, 0.96], haze),
            [0.95, 0.98, 1.0],
            crack * 0.7 + bubble * 0.4,
        );
        *r = 0.08 + 0.5 * crack + 0.15 * haze;
        *ao = 1.0 - 0.3 * crack;
    });
    f.finish(0.9)
}

/// Mud: dry, cracked into curling plates, or wet, a dark glossy slick with puddles.
#[must_use]
pub fn mud(size: u32, wet: bool, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let (d1, d2, id, _, _) = voronoi(u, v, 7, 1.0, seed);
        let edge = d2 - d1;
        let plate = st(0.0, 0.3, edge);
        let crack = 1.0 - st(0.0, 0.07, edge);
        let grain = fbm(u, v, 48, 48, 3, seed ^ 2);
        let lump = fbm(u, v, 7, 7, 4, seed ^ 4);
        let tone = 0.8 + 0.4 * hash(id.0, id.1, seed ^ 3) + 0.3 * (grain - 0.5);
        if wet {
            let puddle = st(0.5, 0.58, lump);
            *h = (0.5 + 0.25 * lump - 0.2 * puddle).clamp(0.0, 1.0);
            *c = scale(
                mix([0.2, 0.14, 0.09], [0.12, 0.09, 0.06], puddle),
                0.8 + 0.4 * grain,
            );
            *r = 0.45 - 0.35 * puddle + 0.1 * grain;
            *ao = 1.0;
        } else {
            *h = (0.2 + 0.7 * plate * (0.7 + 0.3 * grain) + 0.1 * lump - 0.2 * crack)
                .clamp(0.0, 1.0);
            *c = mix(scale([0.45, 0.33, 0.22], tone), [0.12, 0.09, 0.06], crack);
            *r = 0.93;
            *ao = 1.0 - 0.7 * crack;
        }
    });
    f.finish(2.0)
}

/// Sand: fine grain over soft wind ripples. `hue` is the colour of the sand.
#[must_use]
pub fn sand(size: u32, hue: [f32; 3], seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let warp = 0.06 * (fbm(u, v, 3, 3, 3, seed) - 0.5);
        let ripple = (((v + warp) * 14.0) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
        let grain = hash((u * 512.0) as i32, (v * 512.0) as i32, seed ^ 1);
        *h = (0.4 + 0.3 * ripple + 0.1 * grain).clamp(0.0, 1.0);
        *c = scale(hue, 0.85 + 0.12 * ripple + 0.15 * (grain - 0.5));
        *r = 0.95;
        *ao = 0.8 + 0.2 * ripple;
    });
    f.finish(0.8)
}

/// Moss: dense soft clumps. `hue` is the mean green.
#[must_use]
pub fn moss(size: u32, hue: [f32; 3], seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let (d1, _, id, _, _) = voronoi(u, v, 18, 1.0, seed);
        let clump = 1.0 - st(0.0, 0.7, d1);
        let fine = fbm(u, v, 90, 90, 2, seed ^ 3);
        *h = (0.3 + 0.5 * clump + 0.2 * fine).clamp(0.0, 1.0);
        let tone = 0.65 + 0.5 * hash(id.0, id.1, seed ^ 2);
        *c = scale(hue, tone * (0.55 + 0.6 * clump) * (0.9 + 0.2 * fine));
        *r = 0.96;
        *ao = 0.35 + 0.65 * clump;
    });
    f.finish(1.0)
}

/// Turf: short grass with soil showing between the blades.
#[must_use]
pub fn turf(size: u32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let blade = fbm(u, v, 160, 160, 2, seed);
        let patch = fbm(u, v, 6, 6, 3, seed ^ 5);
        let soil = st(0.62, 0.74, fbm(u, v, 12, 12, 3, seed ^ 9));
        *h = (0.35 + 0.5 * blade).clamp(0.0, 1.0);
        let grass = scale(
            mix([0.14, 0.3, 0.08], [0.3, 0.45, 0.12], patch),
            0.6 + 0.8 * blade,
        );
        *c = mix(grass, [0.2, 0.14, 0.09], soil);
        *r = 0.9;
        *ao = 0.4 + 0.6 * blade;
    });
    f.finish(1.2)
}

/// Straw thatch: dense reeds lying along a slant, in bundles.
#[must_use]
pub fn thatch(size: u32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        // Reeds run down the tile with a gentle drift; the slant is applied as a shear that wraps.
        let su = (u + 0.15 * v).rem_euclid(1.0);
        let reed = vnoise(su, v, 120, 6, seed);
        let bundle = fbm(u, v, 10, 4, 3, seed ^ 2);
        *h = (0.3 + 0.5 * reed + 0.25 * bundle).clamp(0.0, 1.0);
        *c = scale(
            mix([0.45, 0.34, 0.16], [0.72, 0.58, 0.3], reed),
            0.6 + 0.6 * bundle,
        );
        *r = 0.9;
        *ao = 0.3 + 0.7 * reed * (0.5 + 0.5 * bundle);
    });
    f.finish(1.4)
}

/// Glazed square tiles with grout, each tile a little different. `hue` is the glaze.
#[must_use]
pub fn ceramic_tiles(size: u32, hue: [f32; 3], cells: i32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let (x, y) = (u * cells as f32, v * cells as f32);
        let (ix, iy) = (x.floor() as i32, y.floor() as i32);
        let (fx, fy) = (x - ix as f32, y - iy as f32);
        let id = hash(ix.rem_euclid(cells), iy.rem_euclid(cells), seed);
        let edge = fx.min(1.0 - fx).min(fy.min(1.0 - fy));
        let grout = 1.0 - st(0.02, 0.06, edge);
        let craze = fbm(u, v, 70, 70, 2, seed ^ 4);
        *h = (0.75 - 0.6 * grout + 0.1 * st(0.06, 0.2, edge)).clamp(0.0, 1.0);
        let glaze = scale(hue, 0.88 + 0.2 * id + 0.06 * (craze - 0.5));
        *c = mix(glaze, [0.55, 0.54, 0.5], grout);
        *r = 0.12 + 0.7 * grout + 0.06 * craze;
        *ao = 1.0 - 0.7 * grout;
    });
    f.finish(1.0)
}

/// Running-bond brick, `hue` the mean brick colour, with grey mortar.
#[must_use]
pub fn brick(size: u32, hue: [f32; 3], seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    let (rows, cols) = (12, 6);
    f.each(|u, v, h, c, r, ao| {
        let row = (v * rows as f32).floor() as i32;
        let cu = u * cols as f32 + if row % 2 == 0 { 0.0 } else { 0.5 };
        let col = cu.floor() as i32;
        let (fu, fv) = (cu - col as f32, v * rows as f32 - row as f32);
        let id = hash(col.rem_euclid(cols), row, seed);
        let edge = (fu.min(1.0 - fu) * 0.5).min(fv.min(1.0 - fv));
        let mortar = 1.0 - st(0.04, 0.09, edge);
        let pit = fbm(u, v, 64, 64, 3, seed ^ 6);
        *h = (0.75 + 0.15 * pit + 0.05 * id - 0.6 * mortar).clamp(0.0, 1.0);
        let body = scale(hue, 0.7 + 0.6 * id + 0.25 * (pit - 0.5));
        *c = mix(body, scale([0.62, 0.6, 0.56], 0.8 + 0.4 * pit), mortar);
        *r = 0.88 + 0.08 * mortar;
        *ao = 1.0 - 0.65 * mortar;
    });
    f.finish(1.4)
}

/// Poured concrete: pores, form lines and stains.
#[must_use]
pub fn concrete(size: u32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let grain = fbm(u, v, 50, 50, 3, seed);
        let stain = fbm(u, v, 4, 4, 4, seed ^ 3);
        let pore = st(0.7, 0.8, fbm(u, v, 40, 40, 2, seed ^ 8));
        let form = 1.0 - st(0.0, 0.015, ((v * 3.0).fract() - 0.5).abs() - 0.485 + 0.015);
        *h = (0.55 + 0.2 * grain - 0.3 * pore - 0.1 * form).clamp(0.0, 1.0);
        *c = scale(
            [0.5, 0.5, 0.48],
            0.72 + 0.4 * grain + 0.25 * (stain - 0.5) - 0.35 * pore,
        );
        *r = 0.88 + 0.1 * pore;
        *ao = 1.0 - 0.5 * pore - 0.2 * form;
    });
    f.finish(1.2)
}

/// Parquet: oak blocks laid in alternating directions, grain along each block. `hue` the wood.
#[must_use]
pub fn parquet(size: u32, hue: [f32; 3], seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    let cells = 4;
    f.each(|u, v, h, c, r, ao| {
        let (x, y) = (u * cells as f32, v * cells as f32);
        let (ix, iy) = (x.floor() as i32, y.floor() as i32);
        let (fx, fy) = (x - ix as f32, y - iy as f32);
        let across = (ix + iy) % 2 == 0;
        let (a, b) = if across { (fy, fx) } else { (fx, fy) };
        let id = hash(ix.rem_euclid(cells), iy.rem_euclid(cells), seed);
        // Slats of the block run along b; grain along b too.
        let slat = (a * 4.0).fract();
        let seam = 1.0 - st(0.0, 0.06, slat.min(1.0 - slat));
        let grain = fbm(a * 3.0 + id, b * 0.4, 18, 3, 3, seed ^ 2);
        let edge = fx.min(1.0 - fx).min(fy.min(1.0 - fy));
        let gap = 1.0 - st(0.01, 0.035, edge);
        *h = (0.6 + 0.2 * grain - 0.5 * seam - 0.5 * gap).clamp(0.0, 1.0);
        *c = mix(
            scale(hue, 0.7 + 0.5 * grain + 0.25 * id),
            [0.05, 0.03, 0.02],
            (seam * 0.6).max(gap),
        );
        *r = 0.45 + 0.2 * grain;
        *ao = 1.0 - 0.6 * seam - 0.6 * gap;
    });
    f.finish(0.9)
}

/// Carved stone: a 3 x 3 field of eight-petal rosettes cut into the face.
#[must_use]
pub fn carved_relief(size: u32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    let cells = 3;
    f.each(|u, v, h, c, r, ao| {
        let (x, y) = (u * cells as f32, v * cells as f32);
        let (fx, fy) = (x - x.floor() - 0.5, y - y.floor() - 0.5);
        let rad = (fx * fx + fy * fy).sqrt() * 2.0;
        let ang = fy.atan2(fx);
        let petal =
            ((ang * 8.0).cos() * 0.5 + 0.5) * (1.0 - st(0.35, 0.9, rad)) * st(0.08, 0.2, rad);
        let ring = 1.0 - st(0.0, 0.05, (rad - 0.95).abs());
        let hub = 1.0 - st(0.05, 0.12, rad);
        let grain = fbm(u, v, 80, 80, 3, seed);
        let wear = fbm(u, v, 5, 5, 3, seed ^ 4);
        *h = (0.35 + 0.45 * petal.max(hub) + 0.2 * ring + 0.06 * grain).clamp(0.0, 1.0);
        let stone = mix([0.52, 0.49, 0.44], [0.62, 0.57, 0.5], wear);
        *c = scale(stone, 0.75 + 0.35 * grain + 0.2 * (*h - 0.5));
        *r = 0.85;
        *ao = 0.55 + 0.45 * (*h).min(1.0);
    });
    f.finish(1.6)
}

/// Boards of weathered wood under a coat of paint that has chipped away along the seams and in
/// patches. `paint` is the colour of the paint.
#[must_use]
pub fn painted_wood(size: u32, paint: [f32; 3], seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let board = (u * 4.0).floor();
        let fu = u * 4.0 - board;
        let id = hash(board as i32, 0, seed);
        let seam = 1.0 - st(0.0, 0.05, fu.min(1.0 - fu));
        let grain = fbm(u + id, v, 30, 3, 4, seed ^ 2);
        let streak = vnoise(u, v, 5, 120, seed ^ 3);
        // The paint is gone in patches, more along the seams.
        let wear = fbm(u, v, 5, 5, 4, seed ^ 4) + 0.35 * seam + 0.1 * (grain - 0.5);
        let bare = st(0.62, 0.7, wear);
        let wood = scale(
            mix([0.36, 0.27, 0.19], [0.5, 0.4, 0.3], grain),
            0.8 + 0.4 * id,
        );
        let coat = scale(paint, 0.88 + 0.2 * streak);
        *h = (0.5 + 0.15 * (1.0 - bare) + 0.2 * grain - 0.4 * seam).clamp(0.0, 1.0);
        *c = mix(
            mix(coat, scale(coat, 0.75), seam * 0.6),
            mix(wood, [0.2, 0.17, 0.14], seam),
            bare,
        );
        *r = 0.5 + 0.4 * bare + 0.1 * streak;
        *ao = 1.0 - 0.6 * seam;
    });
    f.finish(1.2)
}

/// A dirt track: packed earth with two wheel ruts, scattered pebbles and dry grass.
#[must_use]
pub fn dirt_path(size: u32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let rut_band = ((u * 2.0).fract() - 0.5).abs();
        let rut = 1.0 - st(0.08, 0.2, (rut_band - 0.25).abs());
        let lump = fbm(u, v, 8, 8, 4, seed);
        let grain = fbm(u, v, 80, 80, 3, seed ^ 2);
        let (d1, _, id, _, _) = voronoi(u, v, 16, 1.0, seed ^ 5);
        let pebble = (1.0 - st(0.0, 0.28, d1)) * st(0.55, 0.65, hash(id.0, id.1, seed ^ 6));
        let grass = st(0.68, 0.78, fbm(u, v, 14, 14, 3, seed ^ 9));
        *h = (0.55 + 0.2 * lump - 0.25 * rut + 0.1 * grain + 0.35 * pebble).clamp(0.0, 1.0);
        let dirt = scale(
            mix([0.4, 0.3, 0.2], [0.5, 0.4, 0.28], lump),
            0.8 + 0.4 * grain - 0.15 * rut,
        );
        let stone = scale([0.5, 0.48, 0.44], 0.7 + 0.5 * hash(id.0, id.1, seed ^ 7));
        *c = mix(mix(dirt, [0.45, 0.4, 0.17], grass * 0.7), stone, pebble);
        *r = 0.92 - 0.1 * pebble;
        *ao = 1.0 - 0.4 * rut - 0.2 * pebble;
    });
    f.finish(1.8)
}
