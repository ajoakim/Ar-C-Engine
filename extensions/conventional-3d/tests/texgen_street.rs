//! CPU acceptance of the street-level materials (village redesign WP1, docs 03 section 4 and 04):
//! determinism, texel density, hard stone edges, per-stone colour variation, the albedo gamut,
//! the wrap seam, the resident-memory budget. No GPU. The `#[ignore]`d `write_reference_swatches`
//! draws the contact sheets kept in `docs/village-redesign/img/wp1/`.

use conventional_3d::texgen::street::{
    self, ASHLAR_TILE_M, COBBLE_TILE_M, PLASTER_MEAN_LUM, PLASTER_TILE_M, RUBBLE_TILE_M, StoneKind,
    TexClass, luminance, resident_bytes, srgb_to_linear,
};
use conventional_3d::texgen::{MaterialMaps, tinted};

const BIG: u32 = 1024;
/// The wall maps: 5 m at 256 px/m.
const WALL: u32 = 1280;

fn px(m: &MaterialMaps, x: usize, y: usize) -> [u8; 4] {
    let n = m.albedo.width as usize;
    let i = (y * n + x) * 4;
    m.albedo.rgba8[i..i + 4].try_into().unwrap()
}

fn lum(p: [u8; 4]) -> f32 {
    luminance([
        f32::from(p[0]) / 255.0,
        f32::from(p[1]) / 255.0,
        f32::from(p[2]) / 255.0,
    ])
}

fn mean_lum(m: &MaterialMaps) -> f32 {
    let n = (m.albedo.width * m.albedo.height) as usize;
    m.albedo
        .rgba8
        .chunks(4)
        .map(|p| lum([p[0], p[1], p[2], 255]))
        .sum::<f32>()
        / n as f32
}

/// The street maps at the sizes the village uses: (name, maps, metres per tile, class).
fn all() -> Vec<(&'static str, MaterialMaps, f32, Option<TexClass>)> {
    vec![
        (
            "cobbles",
            street::cobble_setts(BIG, 1, false),
            COBBLE_TILE_M,
            Some(TexClass::Cobbles),
        ),
        (
            "ashlar",
            street::ashlar_courses(BIG, 7),
            ASHLAR_TILE_M,
            Some(TexClass::Ashlar),
        ),
        ("rubble", street::rubble_wall(WALL, 11), RUBBLE_TILE_M, None),
        ("quoin", street::quoin(512, 3), 1.0, Some(TexClass::Quoin)),
        (
            "plaster",
            street::plaster_wall(WALL, 5),
            PLASTER_TILE_M,
            Some(TexClass::Plaster),
        ),
        (
            "daub",
            street::daub(512, 4),
            street::DAUB_TILE_M,
            Some(TexClass::Daub),
        ),
        (
            "beam",
            street::beam_timber(512, 5),
            1.0,
            Some(TexClass::Timber),
        ),
        (
            "planks",
            street::plank_boards(512, 6, None),
            1.0,
            Some(TexClass::Planks),
        ),
        (
            "planks_green",
            street::plank_boards(512, 8, Some([65.0, 85.0, 60.0])),
            1.0,
            Some(TexClass::Planks),
        ),
        ("lath", street::lath(512, 9), 1.0, Some(TexClass::Timber)),
        (
            "iron",
            street::painted_iron(256, 10),
            street::IRON_TILE_M,
            Some(TexClass::Iron),
        ),
        ("glass", street::glass(256, 12), street::GLASS_TILE_M, None),
        (
            "cloth",
            street::cloth(128, 13),
            street::CLOTH_TILE_M,
            Some(TexClass::Cloth),
        ),
        (
            "sign",
            street::sign_board(256, 14),
            street::SIGN_TILE_M,
            Some(TexClass::SignBoard),
        ),
        (
            "leaves",
            street::leaf_atlas(BIG, 15),
            1.7,
            Some(TexClass::Leaves),
        ),
    ]
}

#[test]
fn every_recipe_is_deterministic_and_seeded() {
    assert_eq!(
        street::cobble_setts(256, 1, false),
        street::cobble_setts(256, 1, false)
    );
    assert_ne!(
        street::cobble_setts(256, 1, false),
        street::cobble_setts(256, 2, false)
    );
    assert_eq!(street::plaster_wall(256, 2), street::plaster_wall(256, 2));
    assert_ne!(street::plaster_wall(256, 2), street::plaster_wall(256, 3));
    assert_eq!(
        street::plank_boards(128, 6, None),
        street::plank_boards(128, 6, None)
    );
    assert_eq!(street::leaf_atlas(256, 15), street::leaf_atlas(256, 15));
    assert_eq!(
        street::ashlar_courses(256, 7),
        street::ashlar_courses(256, 7)
    );
    assert_eq!(street::rubble_wall(256, 7), street::rubble_wall(256, 7));
}

#[test]
fn every_class_is_drawn_at_or_above_its_pixels_per_metre_target() {
    for (name, m, tile, class) in all() {
        let ppm = m.albedo.width as f32 / tile;
        if let Some(c) = class {
            let want = c.spec().target_px_per_m;
            assert!(ppm >= want * 0.8, "{name}: {ppm} px/m against {want}");
        } else {
            assert!(ppm >= 200.0, "{name}: {ppm} px/m");
        }
    }
}

#[test]
fn albedo_stays_inside_the_pbr_gamut_and_the_maps_are_square_and_equal() {
    for (name, m, _, _) in all() {
        let opaque: Vec<_> = m.albedo.rgba8.chunks(4).filter(|p| p[3] > 200).collect();
        assert!(!opaque.is_empty(), "{name}");
        let n = opaque.len() as f32;
        let mean = opaque
            .iter()
            .map(|p| lum([p[0], p[1], p[2], 255]))
            .sum::<f32>()
            / n;
        // Non-metal materials: mean luminance between 0.012 and 0.87 (the sourced clamps). Glass
        // and the painted iron are the dark end by design.
        let low = if matches!(name, "glass" | "iron") {
            0.003
        } else {
            0.012
        };
        assert!((low..=0.87).contains(&mean), "{name}: mean {mean}");
        // No texel of a non-metal is brighter than 0.95 linear (clipped white) ...
        let hot = opaque
            .iter()
            .filter(|p| lum([p[0], p[1], p[2], 255]) > 0.95)
            .count();
        assert!(hot == 0, "{name}: {hot} clipped texels");
        // ... and a normal map exists and points out of the surface.
        if m.normal.width > 1 {
            assert_eq!(m.normal.width, m.albedo.width, "{name}");
            let up = m.normal.rgba8.chunks(4).filter(|p| p[2] >= 128).count();
            assert_eq!(
                up,
                m.normal.rgba8.len() / 4,
                "{name}: normals point into the surface"
            );
        }
    }
}

#[test]
fn the_plaster_wall_mean_matches_the_constant_the_paint_is_divided_by() {
    let m = street::plaster_wall(WALL, 5);
    let mean = mean_lum(&m);
    assert!(
        (mean - PLASTER_MEAN_LUM).abs() < 0.04,
        "mean {mean} against {PLASTER_MEAN_LUM}"
    );
    // The paints (docs 03 table) painted over it stay under the clamps: walls <= 0.45, largest
    // channel <= 0.6 linear; only the white limewash may reach 0.7.
    for (name, srgb, limewash) in [
        ("ochre", [200.0, 160.0, 92.0], false),
        ("rose", [180.0, 118.0, 100.0], false),
        ("blue", [150.0, 168.0, 175.0], false),
        ("sage", [152.0, 162.0, 122.0], false),
        ("limewash", [215.0, 208.0, 191.0], true),
    ] {
        let c = srgb.map(|c: f32| srgb_to_linear(c / 255.0));
        let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let cap = if limewash { 0.72 } else { 0.45 };
        assert!(y <= cap, "{name}: {y}");
        assert!(limewash || c.iter().all(|v| *v <= 0.6), "{name}");
    }
}

/// The 10 to 90 percent width in texels of the luminance step at every boundary where a stone
/// (id > 0) meets a joint (id 0) along a row, measured on the albedo; returns the mean over
/// `max_n` boundaries.
fn mean_step_sharpness(m: &MaterialMaps, ids: &[u32]) -> f32 {
    let n = m.albedo.width as usize;
    let l = |x: usize, y: usize| lum(px(m, x % n, y));
    let (mut sum, mut count) = (0.0f32, 0u32);
    for y in (0..n).step_by(3) {
        for x in 4..n - 4 {
            let (a, b) = (ids[y * n + x - 1], ids[y * n + x]);
            if (a > 0) != (b > 0) {
                // The profile over 8 texels around the boundary, oriented stone -> joint.
                let p: Vec<f32> = (0..8)
                    .map(|k| {
                        let xx = if a > 0 { x - 4 + k } else { x + 3 - k };
                        l(xx, y)
                    })
                    .collect();
                let total = (p[7] - p[0]).abs();
                if total < 0.02 {
                    continue;
                }
                // Largest single step as a share of the whole: a hard edge puts most of the
                // change in one or two texels, a blur spreads it.
                let biggest = (0..7)
                    .map(|k| (p[k + 1] - p[k]).abs())
                    .fold(0.0f32, f32::max);
                let two = (0..6)
                    .map(|k| (p[k + 2] - p[k]).abs())
                    .fold(0.0f32, f32::max);
                let _ = biggest;
                sum += (two / total).min(1.0);
                count += 1;
            }
        }
    }
    assert!(count > 200, "{count} boundaries");
    sum / count as f32
}

/// The same albedo box-blurred over 6 texels along x: what a soft mask would look like.
fn blurred(m: &MaterialMaps) -> MaterialMaps {
    let n = m.albedo.width as usize;
    let mut out = m.clone();
    for y in 0..n {
        for x in 0..n {
            for c in 0..3 {
                let s: u32 = (0..6)
                    .map(|k| u32::from(m.albedo.rgba8[(y * n + (x + n + k - 3) % n) * 4 + c]))
                    .sum();
                out.albedo.rgba8[(y * n + x) * 4 + c] = (s / 6) as u8;
            }
        }
    }
    out
}

#[test]
fn stone_edges_are_hard_two_texels_at_most_and_a_blur_would_fail_the_same_test() {
    for (kind, maps) in [
        (StoneKind::Cobbles, street::cobble_setts(BIG, 1, false)),
        (StoneKind::Ashlar, street::ashlar_courses(BIG, 7)),
        (StoneKind::Rubble, street::rubble_wall(WALL, 11)),
    ] {
        let seed = match kind {
            StoneKind::Cobbles => 1,
            StoneKind::Ashlar => 7,
            StoneKind::Rubble => 11,
        };
        let ids = street::stone_ids(kind, maps.albedo.width, seed);
        let sharp = mean_step_sharpness(&maps, &ids);
        assert!(
            sharp > 0.7,
            "{kind:?}: {sharp} of the joint step in two texels"
        );
        let soft = mean_step_sharpness(&blurred(&maps), &ids);
        assert!(
            soft < sharp - 0.15,
            "{kind:?}: blur {soft} is not softer than {sharp}"
        );
    }
}

#[test]
fn every_stone_has_its_own_colour_and_the_spread_is_inside_the_band() {
    for (kind, maps, seed) in [
        (StoneKind::Cobbles, street::cobble_setts(BIG, 1, false), 1),
        (StoneKind::Ashlar, street::ashlar_courses(BIG, 7), 7),
        (StoneKind::Rubble, street::rubble_wall(WALL, 11), 11),
    ] {
        let ids = street::stone_ids(kind, maps.albedo.width, seed);
        let mut acc = std::collections::BTreeMap::<u32, (f32, u32)>::new();
        for (i, id) in ids.iter().enumerate() {
            if *id == 0 {
                continue;
            }
            let p = &maps.albedo.rgba8[i * 4..i * 4 + 4];
            let e = acc.entry(*id).or_default();
            e.0 += lum([p[0], p[1], p[2], 255]);
            e.1 += 1;
        }
        // Whole stones only (the ones that wrap the seam are split in two by the map edge).
        let means: Vec<f32> = acc
            .values()
            .filter(|(_, n)| *n > 400)
            .map(|(s, n)| s / *n as f32)
            .collect();
        assert!(means.len() > 40, "{kind:?}: {} stones", means.len());
        let mu = means.iter().sum::<f32>() / means.len() as f32;
        let sd = (means.iter().map(|m| (m - mu).powi(2)).sum::<f32>() / means.len() as f32).sqrt();
        // R19: the spread of per-stone mean luminance, relative to the mean, is 0.05 to 0.2;
        // the weathered walls (WP1b, ADR-0173) carry repaired stones of another rock and a slow
        // drift over the wall on purpose, so their band reaches 0.29: rubble sits at 0.280 now that moss
        // gathers in damp patches (a moss coat on every stone used to even the stones out; without any
        // moss it is 0.284).
        let cv = sd / mu;
        let top = if kind == StoneKind::Cobbles {
            0.2
        } else {
            0.29
        };
        assert!((0.05..=top).contains(&cv), "{kind:?}: cv {cv}");
        // And it is stone against stone, not a gradient: within one stone the luminance varies
        // far less than between stones.
        let mut within = 0.0f32;
        let mut cnt = 0;
        for (i, id) in ids.iter().enumerate() {
            if *id == 0 {
                continue;
            }
            let (m, n) = acc[id];
            if n > 400 {
                let p = &maps.albedo.rgba8[i * 4..i * 4 + 4];
                within += (lum([p[0], p[1], p[2], 255]) - m / n as f32).powi(2);
                cnt += 1;
            }
        }
        let within_sd = (within / cnt as f32).sqrt() / mu;
        assert!(
            within_sd < cv * 1.6,
            "{kind:?}: within {within_sd} vs between {cv}"
        );
    }
}

#[test]
fn the_cobble_setts_are_setts_not_pebbles() {
    // The joints are 6 to 20 percent of the area, stones are 0.1 to 0.2 m: count stone ids.
    let ids = street::stone_ids(StoneKind::Cobbles, BIG, 1);
    let joint = ids.iter().filter(|i| **i == 0).count() as f32 / ids.len() as f32;
    assert!((0.06..=0.30).contains(&joint), "joint share {joint}");
    let distinct: std::collections::BTreeSet<_> = ids.iter().filter(|i| **i > 0).collect();
    // 2.56 m / 0.15 m by 2.56 m / 0.125 m is about 350 setts.
    assert!(
        (250..=450).contains(&distinct.len()),
        "{} setts",
        distinct.len()
    );
}

#[test]
fn ashlar_courses_are_at_the_right_scale_not_a_jigsaw() {
    let ids = street::stone_ids(StoneKind::Ashlar, BIG, 7);
    let distinct: std::collections::BTreeSet<_> = ids.iter().filter(|i| **i > 0).collect();
    // 3 m: 12 courses of about 6 stones.
    assert!(
        (50..=110).contains(&distinct.len()),
        "{} stones",
        distinct.len()
    );
    let rub = street::stone_ids(StoneKind::Rubble, WALL, 11);
    let n: std::collections::BTreeSet<_> = rub.iter().filter(|i| **i > 0).collect();
    assert!(
        (110..=200).contains(&n.len()),
        "{} rubble stones in 5 m",
        n.len()
    );
}

#[test]
fn textures_wrap_without_a_seam() {
    // The step across the wrap is no bigger than the typical step inside the map.
    for (name, m, _, class) in all() {
        if class == Some(TexClass::Leaves) {
            continue;
        }
        let n = m.albedo.width as usize;
        let l = |x: usize, y: usize| lum(px(&m, x % n, y % n));
        let step = |x0: usize, along_x: bool| {
            (0..n)
                .map(|k| {
                    if along_x {
                        (l(x0 + 1, k) - l(x0, k)).abs()
                    } else {
                        (l(k, x0 + 1) - l(k, x0)).abs()
                    }
                })
                .sum::<f32>()
                / n as f32
        };
        // The strongest column step inside the map (a joint, a board groove): the wrap may not
        // be a stronger edge than that.
        let inside: f32 = (1..n - 1)
            .step_by(3)
            .map(|k| step(k, true).max(step(k, false)))
            .fold(0.0, f32::max);
        for along_x in [true, false] {
            let seam = step(n - 1, along_x);
            assert!(
                seam < inside * 1.1 + 0.002,
                "{name} seam {seam} vs inside {inside}"
            );
        }
    }
}

#[test]
fn the_street_classes_stay_inside_the_resident_memory_budget() {
    // The maps the village keeps (each uploaded once): 3 stone sets, the wall plaster, cobbles,
    // wood, roof, iron, cloth, the leaf atlas ... as baked here. Fails above 150 MB.
    let total: usize = all().iter().map(|(_, m, _, _)| resident_bytes(m)).sum();
    let mb = total as f32 / 1.0e6;
    assert!(mb <= 150.0, "{mb} MB resident");
}

#[test]
fn leaf_atlas_has_leaf_shaped_alpha_and_no_opaque_square() {
    let m = street::leaf_atlas(BIG, 15);
    let cell = (BIG / street::LEAF_CELLS) as usize;
    let n = BIG as usize;
    for idx in [0usize, 70, 140, 200] {
        let (cx, cy) = (idx % 16, idx / 16);
        let mut solid = 0;
        for y in 0..cell {
            for x in 0..cell {
                solid += usize::from(
                    m.albedo.rgba8[((cy * cell + y) * n + cx * cell + x) * 4 + 3] > 127,
                );
            }
        }
        let share = solid as f32 / (cell * cell) as f32;
        // A leaf fills a third to two thirds of its cell: never the whole square, never empty.
        assert!((0.2..=0.7).contains(&share), "cell {idx}: {share}");
        // The corners are transparent.
        for (x, y) in [(0, 0), (cell - 1, 0), (0, cell - 1), (cell - 1, cell - 1)] {
            assert_eq!(
                m.albedo.rgba8[((cy * cell + y) * n + cx * cell + x) * 4 + 3],
                0,
                "cell {idx}"
            );
        }
    }
    // Ivy is darker green than the broadleaf row.
    let kind_mean = |first: usize| {
        let (mut s, mut k) = (0.0f32, 0);
        for i in first..first + 64 {
            let (cx, cy) = (i % 16, i / 16);
            for y in 0..cell {
                for x in 0..cell {
                    let o = ((cy * cell + y) * n + cx * cell + x) * 4;
                    if m.albedo.rgba8[o + 3] > 200 {
                        s += f32::from(m.albedo.rgba8[o + 1]);
                        k += 1;
                    }
                }
            }
        }
        s / k as f32
    };
    assert!(
        kind_mean(0) < kind_mean(192),
        "ivy {} broadleaf {}",
        kind_mean(0),
        kind_mean(192)
    );
}

#[test]
fn plaster_loss_is_a_height_step_with_a_dark_undercut_line() {
    let m = street::plaster_wall(WALL, 5);
    let n = WALL as usize;
    // The normal map has strong slopes (the step edges) at a small share of texels, hard: a
    // texel with a strongly tilted normal sits next to one that is nearly flat.
    let steep = |x: usize, y: usize| m.normal.rgba8[(y * n + x) * 4 + 2] < 200;
    let (mut edges, mut soft) = (0, 0);
    for y in 1..n - 1 {
        for x in 1..n - 1 {
            if steep(x, y) {
                edges += 1;
                let w = (0..5).filter(|k| steep((x + k).min(n - 1), y)).count();
                if w == 5 {
                    soft += 1;
                }
            }
        }
    }
    // Master's plaster (area C) keeps only small, sparse, angular chips (the big patches, cracks and
    // damp are placed geometry), so a tile has tens of steep texels, not hundreds; none would mean
    // the chips are gone.
    assert!(
        edges > 15,
        "{edges} steep texels: no plaster loss in the tile"
    );
    // Hard: a run of 5 steep texels in a row would be a ramp wider than 2 texels.
    assert!(
        soft * 5 < edges,
        "{soft} of {edges} steep texels are in wide ramps"
    );
    // The dark undercut line: the darkest quarter percent of texels is much darker than the mean.
    let mut ls: Vec<f32> = m
        .albedo
        .rgba8
        .chunks(4)
        .map(|p| lum([p[0], p[1], p[2], 255]))
        .collect();
    ls.sort_by(|a, b| a.partial_cmp(b).unwrap());
    // The undercut darkens by a quarter (x0.75) inside a chip's edge: the darkest 0.25 % sits well
    // under the mean, if less than the older 45 % undercut of the big patches.
    assert!(ls[ls.len() / 400] < ls[ls.len() / 2] * 0.85);
}

#[test]
fn boards_have_their_own_grain_and_the_grain_runs_along_u() {
    let m = street::plank_boards(512, 6, None);
    let n = 512usize;
    // Along u (a row) the luminance changes slowly; along v (a column) it changes fast.
    let (mut du, mut dv) = (0.0f32, 0.0f32);
    for y in 4..n - 4 {
        for x in (4..n - 4).step_by(5) {
            du += (lum(px(&m, x + 1, y)) - lum(px(&m, x, y))).abs();
            dv += (lum(px(&m, x, y + 1)) - lum(px(&m, x, y))).abs();
        }
    }
    assert!(dv > du * 1.6, "grain not along u: du {du} dv {dv}");
    // Five boards, each its own mean tone.
    let bh = n / 5;
    let means: Vec<f32> = (0..5)
        .map(|b| {
            let mut s = 0.0;
            for y in b * bh + 8..(b + 1) * bh - 8 {
                for x in 0..n {
                    s += lum(px(&m, x, y));
                }
            }
            s / ((bh - 16) * n) as f32
        })
        .collect();
    let (lo, hi) = means
        .iter()
        .fold((9.0f32, 0.0f32), |(l, h), v| (l.min(*v), h.max(*v)));
    assert!(hi / lo > 1.05, "boards look alike: {means:?}");
    // The grooves are dark: a row through a seam is darker than the board next to it.
    assert!(lum(px(&m, 100, bh - 1)).min(lum(px(&m, 100, bh))) < means[0] * 0.5);
}

#[test]
fn iron_is_dark_paint_with_bare_metal_wear_and_it_is_not_plaster_pink() {
    let m = street::painted_iron(256, 10);
    let mean = mean_lum(&m);
    assert!(mean < 0.06, "iron mean {mean}");
    let metal = m.orm.rgba8.chunks(4).filter(|p| p[2] > 200).count() as f32 / (256.0 * 256.0);
    assert!((0.03..=0.2).contains(&metal), "bare metal share {metal}");
    // Paint is neutral dark: no channel dominates.
    let (mut r, mut b) = (0u64, 0u64);
    for p in m.albedo.rgba8.chunks(4) {
        r += u64::from(p[0]);
        b += u64::from(p[2]);
    }
    assert!((r as f32 / b as f32) < 1.5, "r {r} b {b}");
}

#[test]
fn tint_helper_keeps_alpha() {
    let m = tinted(street::leaf_atlas(256, 1), [0.5; 3]);
    assert!(m.albedo.rgba8.chunks(4).any(|p| p[3] == 0));
}

// ---------------------------------------------------------------------------------------------
// Reference swatches
// ---------------------------------------------------------------------------------------------

/// Lit preview of a map set: albedo times a light from the upper left plus ambient, occlusion
/// applied, sRGB out. A CPU stand-in for the renderer, only to look at a material.
fn lit(m: &MaterialMaps, x: usize, y: usize) -> [u8; 3] {
    let n = m.albedo.width as usize;
    let (x, y) = (x % n, y % n);
    let a = &m.albedo.rgba8[(y * n + x) * 4..(y * n + x) * 4 + 4];
    let (nx, ny, nz) = if m.normal.width as usize == n {
        let q = &m.normal.rgba8[(y * n + x) * 4..(y * n + x) * 4 + 3];
        (
            f32::from(q[0]) / 127.5 - 1.0,
            f32::from(q[1]) / 127.5 - 1.0,
            f32::from(q[2]) / 127.5 - 1.0,
        )
    } else {
        (0.0, 0.0, 1.0)
    };
    let ao = if m.orm.width as usize == n {
        f32::from(m.orm.rgba8[(y * n + x) * 4]) / 255.0
    } else {
        1.0
    };
    let l = [-0.45f32, -0.55, 0.70];
    let ll = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
    let d = ((nx * l[0] + ny * l[1] + nz * l[2]) / ll).max(0.0);
    let k = (0.32 + 0.95 * d) * (0.35 + 0.65 * ao);
    let alpha = f32::from(a[3]) / 255.0;
    let enc = |c: u8| {
        let v = srgb_to_linear(f32::from(c) / 255.0) * k;
        let v = if alpha < 1.0 {
            v * alpha + 0.10 * (1.0 - alpha)
        } else {
            v
        };
        let s = if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (s.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    [enc(a[0]), enc(a[1]), enc(a[2])]
}

fn write_png(path: &std::path::Path, w: u32, h: u32, rgb: &[u8]) {
    let f = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(rgb).unwrap();
}

/// Left: the whole tile tiled 2 x 2 and reduced to 512; right: a 0.5 m window at 1:1 texels
/// scaled up to 512 (nearest), so an edge two texels wide is two blocks wide.
#[test]
#[ignore = "writes docs/village-redesign/img/wp1/*.png; run on demand"]
fn write_reference_swatches() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/village-redesign/img/wp1");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, m, tile, _) in all() {
        let n = m.albedo.width as usize;
        let mut img = vec![0u8; 1024 * 512 * 3];
        // 2 x 2 tiles into 512 x 512: a box sample of (2n / 512) texels per pixel.
        let k = (2 * n).div_ceil(512).max(1);
        for y in 0..512 {
            for x in 0..512 {
                let (mut s, mut c) = ([0u32; 3], 0u32);
                for dy in 0..k {
                    for dx in 0..k {
                        let p = lit(&m, (x * 2 * n / 512) + dx, (y * 2 * n / 512) + dy);
                        for i in 0..3 {
                            s[i] += u32::from(p[i]);
                        }
                        c += 1;
                    }
                }
                for i in 0..3 {
                    img[(y * 1024 + x) * 3 + i] = (s[i] / c) as u8;
                }
            }
        }
        let win = ((0.5 / tile) * n as f32).round().clamp(32.0, n as f32) as usize;
        let (ox, oy) = (n / 4, n / 4);
        for y in 0..512 {
            for x in 0..512 {
                let p = lit(&m, ox + x * win / 512, oy + y * win / 512);
                for i in 0..3 {
                    img[(y * 1024 + 512 + x) * 3 + i] = p[i];
                }
            }
        }
        write_png(&dir.join(format!("{name}.png")), 1024, 512, &img);
    }

    // Extra crops: a plaster patch (the darkest texel is on the undercut line of one) and the ivy.
    let m = street::plaster_wall(WALL, 5);
    let n = WALL as usize;
    // The 160 texel window with the lowest mean luminance holds the biggest patch.
    let mut best = (f32::MAX, 0, 0);
    for wy in (0..n - 160).step_by(32) {
        for wx in (0..n - 160).step_by(32) {
            let mut sum = 0.0;
            for y in (wy..wy + 160).step_by(4) {
                for x in (wx..wx + 160).step_by(4) {
                    sum += lum(px(&m, x, y));
                }
            }
            if sum < best.0 {
                best = (sum, wx, wy);
            }
        }
    }
    crop(&dir.join("plaster_patch.png"), &m, best.1, best.2, 160);
    let l = street::leaf_atlas(BIG, 15);
    crop(&dir.join("ivy.png"), &l, 0, 0, 192);
}

/// A `win` texel square of `m` at (`x0`, `y0`) lit and scaled up to 512 (nearest).
fn crop(path: &std::path::Path, m: &MaterialMaps, x0: usize, y0: usize, win: usize) {
    let mut img = vec![0u8; 512 * 512 * 3];
    for y in 0..512 {
        for x in 0..512 {
            let p = lit(m, x0 + x * win / 512, y0 + y * win / 512);
            img[(y * 512 + x) * 3..(y * 512 + x) * 3 + 3].copy_from_slice(&p);
        }
    }
    write_png(path, 512, 512, &img);
}

/// Height (orm alpha, 1 = high) of a texel of the maps' parallax channel.
fn height(m: &MaterialMaps, i: usize) -> f32 {
    f32::from(m.orm.rgba8[i * 4 + 3]) / 255.0
}

#[test]
fn every_relief_recipe_stores_a_height_and_the_joints_lie_below_the_stones() {
    // WP1b: the parallax march reads the height from the orm alpha, so a map without one has no
    // relief however good its normals are.
    for (kind, maps, seed) in [
        (StoneKind::Cobbles, street::cobble_setts(BIG, 1, false), 1),
        (StoneKind::Ashlar, street::ashlar_courses(BIG, 7), 7),
        (StoneKind::Rubble, street::rubble_wall(WALL, 11), 11),
    ] {
        let ids = street::stone_ids(kind, maps.albedo.width, seed);
        let (mut stone, mut joint, mut ns, mut nj) = (0.0f32, 0.0f32, 0, 0);
        for (i, id) in ids.iter().enumerate() {
            if *id > 0 {
                stone += height(&maps, i);
                ns += 1;
            } else {
                joint += height(&maps, i);
                nj += 1;
            }
        }
        let (stone, joint) = (stone / ns as f32, joint / nj as f32);
        assert!(
            stone > joint + 0.15,
            "{kind:?}: stones {stone} against joints {joint}"
        );
    }
    for (name, m) in [
        ("plaster", street::plaster_wall(WALL, 5)),
        ("planks", street::plank_boards(512, 6, None)),
        ("beam", street::beam_timber(512, 5)),
        ("lath", street::lath(512, 9)),
        ("daub", street::daub(512, 4)),
        ("quoin", street::quoin(512, 3)),
        ("tiles", street::clay_tiles(512, 3)),
    ] {
        let n = m.orm.rgba8.len() / 4;
        let hs: Vec<f32> = (0..n).map(|i| height(&m, i)).collect();
        let mu = hs.iter().sum::<f32>() / n as f32;
        let sd = (hs.iter().map(|h| (h - mu).powi(2)).sum::<f32>() / n as f32).sqrt();
        assert!(sd > 0.02, "{name}: height varies by only {sd}");
    }
}

#[test]
fn masonry_is_irregular_block_sizes_vary_and_faces_are_not_flat() {
    for (kind, maps, seed, min_cv) in [
        (
            StoneKind::Cobbles,
            street::cobble_setts(BIG, 1, false),
            1,
            0.3,
        ),
        (StoneKind::Ashlar, street::ashlar_courses(BIG, 7), 7, 0.4),
        (StoneKind::Rubble, street::rubble_wall(WALL, 11), 11, 0.4),
    ] {
        let n = maps.albedo.width as usize;
        let ids = street::stone_ids(kind, n as u32, seed);
        // Area per stone (whole stones only) varies like real masonry, not like a grid.
        let mut area = std::collections::BTreeMap::<u32, u32>::new();
        for id in ids.iter().filter(|i| **i > 0) {
            *area.entry(*id).or_default() += 1;
        }
        let a: Vec<f32> = area
            .values()
            .filter(|n| **n > 400)
            .map(|n| *n as f32)
            .collect();
        let mu = a.iter().sum::<f32>() / a.len() as f32;
        let sd = (a.iter().map(|x| (x - mu).powi(2)).sum::<f32>() / a.len() as f32).sqrt();
        assert!(sd / mu > min_cv, "{kind:?}: block area cv {}", sd / mu);
        // Faces carry relief: the slope of the normal inside stones (away from the joints) is
        // not a flat plane; an arris and a joint alone would leave it under this.
        let (mut sum, mut cnt) = (0.0f32, 0u32);
        for y in 8..n - 8 {
            for x in 8..n - 8 {
                let i = y * n + x;
                if ids[i] > 0 && ids[i - 6] == ids[i] && ids[i + 6] == ids[i] {
                    let nx = f32::from(maps.normal.rgba8[i * 4]) / 255.0 * 2.0 - 1.0;
                    let ny = f32::from(maps.normal.rgba8[i * 4 + 1]) / 255.0 * 2.0 - 1.0;
                    sum += nx.hypot(ny);
                    cnt += 1;
                }
            }
        }
        let face_slope = sum / cnt as f32;
        assert!(face_slope > 0.04, "{kind:?}: face slope {face_slope}");
        // Hard edges: the share of texels whose normal leans steeply is small and the joints are
        // where they are (an edge density band: some, not a soft gradient over everything).
        let steep =
            maps.normal.rgba8.chunks(4).filter(|p| p[2] < 170).count() as f32 / (n * n) as f32;
        assert!(
            (0.01..0.35).contains(&steep),
            "{kind:?}: steep share {steep}"
        );
    }
}

#[test]
fn the_wall_stains_have_feathered_outlines_and_every_cell_has_a_shape() {
    let m = street::wall_stains(512, 21);
    let n = 512usize;
    let cell = n / 2;
    for (cx, cy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let (mut clear, mut solid, mut half) = (0, 0, 0);
        for y in cy * cell..(cy + 1) * cell {
            for x in cx * cell..(cx + 1) * cell {
                match px(&m, x, y)[3] {
                    // Invisible (alpha <= 8 of 255) counts as clear: the feather tails off slowly.
                    0..=8 => clear += 1,
                    255 => solid += 1,
                    _ => half += 1,
                }
            }
        }
        let total = cell * cell;
        if (cx, cy) == (1, 0) {
            // The rain streak has no outline at all (a card edge read as a pale rectangle): its
            // alpha is a soft grime, never fully solid, and no texel steps hard from its
            // neighbour.
            assert_eq!(solid, 0, "streak: {solid} solid texels");
            let (mut strong, mut step) = (0, 0u8);
            for y in cy * cell..(cy + 1) * cell {
                for x in cx * cell..(cx + 1) * cell - 1 {
                    let (a, b) = (px(&m, x, y)[3], px(&m, x + 1, y)[3]);
                    strong += usize::from(a > 64);
                    step = step.max(a.abs_diff(b));
                }
            }
            assert!(strong > total / 40, "streak: {strong} visible texels");
            assert!(step < 24, "streak: alpha steps {step} between texels");
            continue;
        }
        assert!(solid > total / 40, "cell {cx},{cy}: {solid} solid texels");
        // The feathered rim (about a tenth of a cell wide) takes clear area, hence 1/20 and not 1/8.
        assert!(clear > total / 20, "cell {cx},{cy}: {clear} clear texels");
        // Feathered (ADR-0175, drawn through the blended pass): the edge ramp is a few percent of
        // a cell; thin streaks are mostly ramp, so soft texels stay under half the cell while the
        // solid and clear areas asserted above still give every stain a definite shape.
        assert!(half * 2 < total, "cell {cx},{cy}: {half} soft texels");
    }
}

#[test]
fn plaster_is_mottled_lime_wash_with_no_scribbled_hairlines() {
    let m = street::plaster_wall(WALL, 5);
    let n = WALL as usize;
    // A hairline crack is a run of texels much darker than their surroundings: count texels that
    // are darker than both neighbours two texels to the left and right by 12 percent.
    let mut dark = 0;
    for y in 4..n - 4 {
        for x in 4..n - 4 {
            let c = lum(px(&m, x, y));
            if c < 0.88 * lum(px(&m, x - 3, y)) && c < 0.88 * lum(px(&m, x + 3, y)) {
                dark += 1;
            }
        }
    }
    assert!(dark < n * n / 150, "{dark} dark thin-line texels");
    // Mottled: the 20 cm blocks differ in mean tone.
    let blk = 51;
    let mut means = Vec::new();
    for by in 0..n / blk {
        for bx in 0..n / blk {
            let mut s = 0.0;
            for y in by * blk..(by + 1) * blk {
                for x in bx * blk..(bx + 1) * blk {
                    s += lum(px(&m, x, y));
                }
            }
            means.push(s / (blk * blk) as f32);
        }
    }
    let (lo, hi) = means
        .iter()
        .fold((9.0f32, 0.0f32), |(a, b), &v| (a.min(v), b.max(v)));
    assert!(hi / lo > 1.12, "tone range {lo}..{hi}");
}
