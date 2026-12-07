//! Phase 31 (COL-01, COL-02, COL-03): the colour-detail kernel against its CPU twin per channel on
//! the software and the hardware adapter, through both outputs (packed buffer and storage
//! texture), for synthetic extreme inputs and for patches of the earthlike, rocky, desert and ice
//! generators across levels. The rule table is the one spec both sides read; a test also changes
//! a rule value and checks that GPU and CPU follow it together. GPU tests skip on a missing
//! adapter and on paravirtual ones. Nothing here edits CPU colour output.

use engine_render::{
    ComputeProgram, RenderBackend, TileArrayDesc, TileOutput, choose_tile_output, compare_field,
};
use engine_render_wgpu::WgpuBackend;
use planetary_core::gpu_colour::{
    ColourBatch, ColourTile, GPU_COLOUR_PARITY, R_K_ROCK, R_SHORE_BAND, RULE_VALUES, TILE_SIZE,
    program_tex, synth_tile,
};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::{
    CubeSphere, Face, PatchId, PlanetTerrain, TerrainParams, Topology, build_patch,
};

const SEED: u64 = 0x0031_C010_0001;
const N: u32 = 16;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Tiles with colours across every cover class, steep slopes, shorelines and texel sizes from
/// sub-centimetre to kilometres.
fn synthetic(count: usize) -> Vec<ColourTile> {
    let mut rng = Rng(SEED);
    let texels = [0.01f32, 0.3, 4.0, 60.0, 3000.0];
    (0..count)
        .map(|t| {
            let n = 4u32;
            let base = [
                rng.unit() * 120_000.0,
                rng.unit() * 120_000.0,
                rng.unit() * 120_000.0,
            ];
            let texel = texels[t % texels.len()];
            let mut verts = Vec::new();
            for j in 0..=n {
                for i in 0..=n {
                    let class = (i + j + t as u32) % 5;
                    let land = match class {
                        0 => [0.85 + 0.1 * rng.unit(), 0.86, 0.9],
                        1 => [0.75, 0.62 + 0.1 * rng.unit(), 0.35],
                        2 => [0.2, 0.35 + 0.2 * rng.unit(), 0.15],
                        3 => [0.4 + 0.1 * rng.unit(), 0.37, 0.33],
                        _ => [0.1, 0.25, 0.5 + 0.2 * rng.unit()],
                    };
                    let water = [0.05, 0.2 + 0.1 * rng.unit(), 0.5];
                    let field = [0.0, 0.45, 0.5, 0.55, 1.0][((i * 3 + j) as usize + t) % 5];
                    let scale = texel * 16.0;
                    verts.push([land[0], land[1], land[2], rng.unit()]);
                    verts.push([water[0], water[1], water[2], field]);
                    verts.push([
                        base[0] + i as f32 * scale,
                        base[1] + j as f32 * scale,
                        base[2] + (i + j) as f32 * 0.5 * scale,
                        rng.unit() * 0.15,
                    ]);
                }
            }
            ColourTile {
                id: PatchId::new(Face::PosX, 0, 0, 0).expect("id"),
                n,
                seed: (t as u32).wrapping_mul(2_654_435_761),
                texel_m: texel,
                verts,
            }
        })
        .collect()
}

/// A palette of water, sand, grass, forest, rock and snow rows (width 64) for world tiles.
fn palette() -> (Vec<u8>, u32) {
    let w = 64u32;
    let rows: [[u8; 3]; 8] = [
        [20, 70, 140],
        [210, 190, 130],
        [90, 150, 60],
        [40, 100, 50],
        [120, 110, 100],
        [100, 90, 80],
        [235, 240, 245],
        [180, 170, 150],
    ];
    let mut p = Vec::new();
    for r in rows {
        for _ in 0..w {
            p.extend_from_slice(&[r[0], r[1], r[2], 255]);
        }
    }
    (p, w)
}

fn worlds() -> Vec<ColourTile> {
    let (pal, w) = palette();
    let mk = |p: TerrainParams| PlanetTerrain::new(SEED, p, N).expect("terrain");
    let mut out = Vec::new();
    for t in [
        mk(TerrainParams::demo_v3()),
        mk(TerrainParams::rocky_airless(1_737_000.0)),
        mk(TerrainParams::desert(3_390_000.0)),
        mk(TerrainParams::ice(1_560_000.0)),
    ] {
        let model = LodModel::for_topology(&t, DEFAULT_KAPPA, CubeSphere::new(N).sample_angle0());
        for (level, x, y) in [
            (1u8, 0u32, 1u32),
            (6, 20, 33),
            (12, 1500, 900),
            (18, 70_000, 5),
        ] {
            let id = PatchId::new(Face::PosY, level, x, y).expect("id");
            let mesh = build_patch(&t, &model, id);
            out.push(ColourTile::procedural(&t, id, &mesh, &pal, w));
        }
    }
    out
}

fn channels(t: &[Vec<u8>], c: usize) -> Vec<f64> {
    t.iter()
        .flat_map(|b| b.chunks(4).map(move |p| f64::from(p[c])))
        .collect()
}

fn check(label: &str, tiles: &[ColourTile], gpu: &[Vec<u8>], rules: &[f32]) -> f64 {
    let cpu: Vec<Vec<u8>> = tiles
        .iter()
        .map(|t| synth_tile(rules, t, TILE_SIZE))
        .collect();
    let mut worst = 0f64;
    for (c, tol) in GPU_COLOUR_PARITY.iter().enumerate() {
        let r = compare_field(tol, &channels(&cpu, c), &channels(gpu, c));
        println!(
            "{label} {}: max {} bad {}/{}",
            r.field, r.max_abs_diff, r.bad, r.total
        );
        assert!(r.passed, "{label}: {r:?}");
        worst = worst.max(r.max_abs_diff);
    }
    worst
}

fn adapter() -> Option<WgpuBackend> {
    let b = if std::env::var("ARC_SOFTWARE").is_ok_and(|v| v == "1") {
        WgpuBackend::new_offscreen_software(64, 64).ok()?
    } else {
        WgpuBackend::new_offscreen(64, 64).ok()?
    };
    if b.adapter_summary().to_lowercase().contains("paravirtual") || !b.program_supported(4) {
        return None;
    }
    Some(b)
}

fn run_buffer(b: &mut WgpuBackend, tiles: &[ColourTile], rules: &[f32]) -> Vec<Vec<u8>> {
    let batch = ColourBatch::new(tiles, rules).expect("batch");
    batch
        .run_blocking(|bufs, passes, read| b.run_program(bufs, passes, read))
        .expect("kernel")
        .0
}

#[test]
fn buffer_output_matches_the_cpu_twin_on_extreme_inputs_and_worlds() {
    let Some(mut b) = adapter() else {
        println!("SKIP gpu_colour_parity: no adapter");
        return;
    };
    let rules = RULE_VALUES;
    let syn = synthetic(20);
    let g = run_buffer(&mut b, &syn, rules);
    let w1 = check("synthetic", &syn, &g, rules);
    let wor = worlds();
    let g = run_buffer(&mut b, &wor, rules);
    let w2 = check("worlds", &wor, &g, rules);
    println!(
        "worst channel difference on {}: synthetic {w1}, worlds {w2}",
        b.adapter_summary()
    );
}

#[test]
fn the_kernel_follows_a_changed_rule_with_the_cpu_twin() {
    let Some(mut b) = adapter() else {
        println!("SKIP gpu_colour_parity: no adapter");
        return;
    };
    let mut rules = RULE_VALUES.to_vec();
    rules[R_K_ROCK] = 0.6;
    rules[R_SHORE_BAND] = 0.2;
    let syn = synthetic(10);
    let g = run_buffer(&mut b, &syn, &rules);
    check("changed rules", &syn, &g, &rules);
    // and the change is visible: the default spec gives other bytes
    let g0 = run_buffer(&mut b, &syn, RULE_VALUES);
    assert!(g != g0, "the changed rule had no effect");
}

#[test]
fn storage_texture_output_equals_the_buffer_output_where_the_adapter_has_it() {
    let Some(mut b) = adapter() else {
        println!("SKIP gpu_colour_parity: no adapter");
        return;
    };
    let caps = b.capabilities();
    let tiles = synthetic(6);
    let want = run_buffer(&mut b, &tiles, RULE_VALUES);
    if choose_tile_output(&caps) != TileOutput::StorageTexture {
        println!("buffer output only on {}", caps.adapter);
        return;
    }
    let batch = ColourBatch::new(&tiles, RULE_VALUES).expect("batch");
    let desc = TileArrayDesc {
        size: TILE_SIZE,
        layers: batch.tiles(),
    };
    b.tile_array_create(5, desc).expect("array");
    let prog: &'static ComputeProgram = program_tex();
    b.tile_array_run_texture_program(5, prog, &batch.inputs(), batch.groups())
        .expect("texture kernel");
    let mut worst = 0u8;
    for (l, w) in want.iter().enumerate() {
        let mut got = Vec::new();
        for _ in 0..20 {
            got = b.tile_array_read(5, l as u32).expect("read");
            if got.len() == w.len() {
                break;
            }
        }
        for (a, c) in got.iter().zip(w) {
            worst = worst.max(a.abs_diff(*c));
        }
    }
    println!("storage texture against buffer output: max byte difference {worst}");
    assert!(worst <= 1, "texture and buffer outputs differ by {worst}");
}

/// CPU only: the detail does not jump between two mesh levels. A child patch's tile is compared
/// with the bilinear read of its parent's tile at the same ground position; the mean difference
/// with the detail on must stay within a small margin of the mean difference with the detail
/// rules zeroed (which is only the change of the vertex colours between the levels).
#[test]
fn detail_does_not_jump_between_mesh_levels() {
    use planetary_core::gpu_colour::{
        R_HUE, R_K_ROCK, R_K_SAND, R_K_SNOW, R_K_VEG, R_WATER_K, rule_words,
    };
    let (pal, w) = palette();
    let on = rule_words();
    let mut off = rule_words();
    for r in [R_K_SNOW, R_K_SAND, R_K_VEG, R_K_ROCK, R_WATER_K, R_HUE] {
        off[r] = 0.0;
    }
    let size = TILE_SIZE as usize;
    for (name, p) in [
        ("earthlike", TerrainParams::demo_v3()),
        ("rocky", TerrainParams::rocky_airless(1_737_000.0)),
        ("desert", TerrainParams::desert(3_390_000.0)),
    ] {
        let t = PlanetTerrain::new(SEED, p, N).expect("terrain");
        let model = LodModel::for_topology(&t, DEFAULT_KAPPA, CubeSphere::new(N).sample_angle0());
        for level in [8u8, 13] {
            let parent = PatchId::new(Face::PosY, level, 21, 34).expect("id");
            let pm = build_patch(&t, &model, parent);
            let ptile = ColourTile::procedural(&t, parent, &pm, &pal, w);
            let kids = parent.children().expect("children");
            let mut mean = [0f64; 2];
            for (k, kid) in kids.iter().enumerate() {
                let (cx, cy) = kid.xy();
                let (px, py) = parent.xy();
                let (a, b) = ((cx - 2 * px) as f32, (cy - 2 * py) as f32);
                let cm = build_patch(&t, &model, *kid);
                let ctile = ColourTile::procedural(&t, *kid, &cm, &pal, w);
                for (v, rules) in [&on, &off].into_iter().enumerate() {
                    let pbytes = synth_tile(rules, &ptile, TILE_SIZE);
                    let cbytes = synth_tile(rules, &ctile, TILE_SIZE);
                    let mut sum = 0f64;
                    for ty in (0..size).step_by(3) {
                        for tx in (0..size).step_by(3) {
                            let fx = (a * 63.0 + tx as f32) / 2.0;
                            let fy = (b * 63.0 + ty as f32) / 2.0;
                            let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
                            let (x1, y1) = ((x0 + 1).min(size - 1), (y0 + 1).min(size - 1));
                            let (u, vv) = (fx - x0 as f32, fy - y0 as f32);
                            for c in 0..3 {
                                let at =
                                    |x: usize, y: usize| f32::from(pbytes[(y * size + x) * 4 + c]);
                                let top = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * u;
                                let bot = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * u;
                                let pv = top + (bot - top) * vv;
                                sum += f64::from(
                                    (pv - f32::from(cbytes[(ty * size + tx) * 4 + c])).abs(),
                                );
                            }
                        }
                    }
                    mean[v] += sum / (22.0 * 22.0 * 3.0) / 4.0;
                }
                let _ = k;
            }
            println!(
                "{name} level {level}->{}: mean level jump with detail {:.2}, without {:.2}",
                level + 1,
                mean[0],
                mean[1]
            );
            assert!(
                mean[0] <= mean[1] + 1.0,
                "{name} {level}: detail jump {} vs {}",
                mean[0],
                mean[1]
            );
        }
    }
}
