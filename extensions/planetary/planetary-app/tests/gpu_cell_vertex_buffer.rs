//! Phase 34 (CELL-03): mesh-level pair comparison of a GPU-built vertex buffer. For real cells the
//! CPU `CellMesh` gives the exact vertex bytes the uploader would send. The GPU path then writes
//! the grid vertices of a buffer seeded with sentinels: the cell kernel (uv, morph position, morph
//! uv, morph normal) through the non-blocking host and the scatter kernel, and on hardware also
//! the Phase 30 detail kernel (position and normal). The buffer is read back (a tool read, outside
//! the render path) and every 32-bit word is checked against the ledger of the layout: a word is
//! either written by the GPU and within its tolerance row of the CPU value, or declared CPU and
//! bit-identical to the CPU bytes. Skirt vertices are never written and must equal the CPU bytes.
//!
//! The cell kernel part runs on the software and the hardware adapter; the detail kernel part
//! (position, normal) needs hardware: it is skipped on WARP, whose shader compiler cannot build
//! it, and those two fields are then CPU in the ledger (printed). Procedural cells use the palette
//! layout; a dataset planet with a colour layer uses the colour layout, where the colour words
//! stay CPU in this test (the land colour is compared by `gpu_colour_draw`). Skips on paravirtual
//! adapters and without compute.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use engine_render::{
    BufferDesc, BufferUsage, FenceState, RenderBackend, ScatterSpec, VertexLayout,
    encode_lit_morph_color_vertices, encode_lit_morph_vertices,
};
use engine_render_wgpu::WgpuBackend;
use engine_sdk::{DVec3, compare_field};
use planetary_core::gpu_cell::{self, CellBatch};
use planetary_core::gpu_detail::{self, BUF_NORMAL, BUF_POS, PatchBatch};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::{
    CubeSphere, DatasetHeights, DatasetSource, DetailConfig, Face, PatchId, PlanetTerrain,
    TerrainParams, Topology, level_offset, locate,
};
use planetary_dataset::colour::{
    ColourBuildConfig, ColourLayer, build_colour_pyramid, colour_tile_from_fn,
};
use planetary_dataset::{Dataset, HeightProvider};
use planetary_terrain::{CellVertices, cell_scatter_specs, cell_vertices};

const SENTINEL: u32 = 0xA5A5_A5A5;

fn poll(b: &mut WgpuBackend, fence: engine_render::FenceId) {
    let host = b.compute_host().expect("host");
    let mut state = FenceState::Pending;
    for _ in 0..200_000 {
        state = host.fence(fence);
        if state != FenceState::Pending {
            break;
        }
        std::thread::yield_now();
    }
    assert_eq!(state, FenceState::Ready, "fence");
}

fn words(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

fn snorm(w: u32) -> f64 {
    f64::from(w as u16 as i16) / 32767.0
}

/// GPU-written fields of a layout: (name, first word, words).
fn fields(layout: VertexLayout, chain: bool) -> Vec<(&'static str, usize, usize)> {
    let off = layout.attribute_offsets();
    let w = |a: usize| (off[a] / 4) as usize;
    let mnrm = if layout == VertexLayout::PosNormalUvMorphColor {
        11
    } else {
        5
    };
    let mut v = vec![
        ("uv", w(2), 2),
        ("morph_position", w(3), 3),
        ("morph_uv", w(4), 2),
        ("morph_normal", w(mnrm), 2),
    ];
    if chain {
        v.push(("position", w(0), 3));
        v.push(("normal", w(1), 3));
    }
    v
}

fn ledger(
    b: &mut WgpuBackend,
    label: &str,
    terrain: &PlanetTerrain,
    model: &LodModel,
    ids: &[PatchId],
) {
    let n = terrain.cells_per_edge();
    let nv = ((n + 1) * (n + 1)) as usize;
    let cube = CubeSphere::new(n);
    let summary = b.adapter_summary().to_lowercase();
    if summary.contains("paravirtual") || b.compute_host().is_none() {
        println!("SKIP gpu_cell_vertex_buffer: paravirtual adapter or no compute host");
        return;
    }
    let chain = !b.capabilities().software && !summary.contains("basic render");
    if !chain {
        println!("{label}: no hardware adapter, position and normal stay CPU in the ledger");
    }
    let batch = CellBatch::new(terrain, model, ids).expect("cell batch");
    let host = b.compute_host().expect("host");
    let f = host
        .submit(
            1,
            "dispatch:gpu_cell",
            &batch.buffers(),
            &batch.passes(),
            &[gpu_cell::BUF_OUT],
        )
        .expect("cell submit");
    poll(b, f);
    if chain {
        let detail = PatchBatch::new(terrain, ids).expect("detail batch");
        let f = b
            .compute_host()
            .expect("host")
            .submit(
                2,
                "dispatch:terrain_detail",
                &detail.buffers(),
                &detail.passes(),
                &[BUF_POS, BUF_NORMAL],
            )
            .expect("detail submit");
        poll(b, f);
    }

    let mut worst: Vec<(String, f64, usize)> = Vec::new();
    let mut note = |name: &str, d: f64, bad: usize| {
        if let Some(e) = worst.iter_mut().find(|e| e.0 == name) {
            e.1 = e.1.max(d);
            e.2 += bad;
        } else {
            worst.push((name.to_string(), d, bad));
        }
    };
    let mut layout_seen = None;
    for (k, id) in ids.iter().enumerate() {
        let mesh = cube
            .build_mesh(*id, terrain, model, false, &|| false)
            .expect("cpu mesh");
        let (layout, cpu) = match cell_vertices(&mesh) {
            CellVertices::Palette(v) => (
                VertexLayout::PosNormalUvMorph,
                words(&encode_lit_morph_vertices(&v)),
            ),
            CellVertices::Colour(v) => (
                VertexLayout::PosNormalUvMorphColor,
                words(&encode_lit_morph_color_vertices(&v)),
            ),
        };
        layout_seen = Some(layout);
        let stride = (layout.stride() / 4) as usize;
        assert_eq!(cpu.len(), mesh.vertices.len() * stride);
        let gpu_fields = fields(layout, chain);
        // Seed: the CPU bytes with every GPU-written word of the grid replaced by a sentinel.
        let mut seed = cpu.clone();
        for v in 0..nv {
            for (_, w0, c) in &gpu_fields {
                for w in 0..*c {
                    seed[v * stride + w0 + w] = SENTINEL;
                }
            }
        }
        let bytes: Vec<u8> = seed.iter().flat_map(|w| w.to_le_bytes()).collect();
        let vb = b
            .create_buffer(
                &BufferDesc {
                    label: "cell-ledger-vb",
                    usage: BufferUsage::Vertex,
                },
                &bytes,
            )
            .expect("vertex buffer");
        let host = b.compute_host().expect("host");
        for spec in cell_scatter_specs(layout, n, k as u32).expect("morph layout") {
            host.scatter(1, gpu_cell::BUF_OUT, vb, spec)
                .expect("cell scatter");
        }
        if chain {
            for (index, dst_offset) in [(BUF_POS, 0u32), (BUF_NORMAL, 3u32)] {
                host.scatter(
                    2,
                    index,
                    vb,
                    ScatterSpec {
                        count: nv as u32,
                        comps: 3,
                        dst_stride: stride as u32,
                        dst_offset,
                        src_stride: 4,
                        src_offset: k as u32 * nv as u32 * 4,
                    },
                )
                .expect("detail scatter");
            }
        }
        let got = words(&b.vertex_buffer_read(vb).expect("read back"));

        // Ledger: CPU words are bit identical (all skirts, all non-GPU words).
        let is_gpu = |v: usize, w: usize| {
            v < nv && gpu_fields.iter().any(|(_, w0, c)| w >= *w0 && w < w0 + c)
        };
        for v in 0..mesh.vertices.len() {
            for w in 0..stride {
                if !is_gpu(v, w) {
                    assert_eq!(
                        got[v * stride + w],
                        cpu[v * stride + w],
                        "{label} cell {k} vertex {v} word {w} is a CPU word"
                    );
                }
            }
        }
        // GPU words within their tolerance rows.
        let extent = mesh.vertices[..nv]
            .iter()
            .flat_map(|v| v.position)
            .fold(0.0f64, |a, x| a.max(f64::from(x.abs())));
        let cell_tol = gpu_cell::parity_table(extent);
        let det_tol = gpu_detail::parity_table(gpu_detail::grid_spacing_m(terrain, id.level()));
        for (name, w0, c) in &gpu_fields {
            let (mut a, mut g) = (Vec::new(), Vec::new());
            for v in 0..nv {
                let (cw, gw) = (&cpu[v * stride + w0..][..*c], &got[v * stride + w0..][..*c]);
                if *name == "morph_normal" {
                    assert_eq!(cw[1] >> 16, gw[1] >> 16, "{label} packed w word changed");
                    a.extend([snorm(cw[0]), snorm(cw[0] >> 16), snorm(cw[1])]);
                    g.extend([snorm(gw[0]), snorm(gw[0] >> 16), snorm(gw[1])]);
                } else {
                    a.extend(cw.iter().map(|x| f64::from(f32::from_bits(*x))));
                    g.extend(gw.iter().map(|x| f64::from(f32::from_bits(*x))));
                }
            }
            let tol = match *name {
                "uv" => cell_tol[0],
                "morph_position" => cell_tol[1],
                "morph_uv" => cell_tol[2],
                "morph_normal" => cell_tol[3],
                "position" => det_tol[1],
                _ => det_tol[2],
            };
            let r = compare_field(&tol, &a, &g);
            note(name, r.max_abs_diff, r.bad);
            assert!(r.passed, "{label} cell {k} {name}: {r:?}");
        }
    }
    let layout = layout_seen.expect("cells");
    println!(
        "{label}: whole-buffer ledger for layout {layout:?} over {} cells ({} grid vertices each):",
        ids.len(),
        nv
    );
    for (name, w0, c) in fields(layout, chain) {
        let (d, bad) = worst
            .iter()
            .find(|e| e.0 == name)
            .map_or((0.0, 0), |e| (e.1, e.2));
        println!(
            "  GPU {name:15} words {w0}..{} worst {d:.3e} bad {bad}",
            w0 + c
        );
    }
    println!(
        "  CPU every other word of the grid and all skirt vertices (bit identical, asserted){}",
        if chain {
            ""
        } else {
            "; position and normal included (no detail kernel on this adapter)"
        }
    );
    let host = b.compute_host().expect("host");
    assert!(host.release(1));
    if chain {
        assert!(host.release(2));
    }
}

fn procedural() -> (PlanetTerrain, LodModel, Vec<PatchId>) {
    let t = PlanetTerrain::new(0x0034_0003_CE11, TerrainParams::demo_v3(), 16).expect("terrain");
    let model = LodModel::for_topology(&t, DEFAULT_KAPPA, CubeSphere::new(16).sample_angle0());
    let ids = [
        (Face::PosX, 2u8, 3u32, 2u32),
        (Face::NegZ, 3, 4, 5),
        (Face::PosY, 6, 20, 33),
        (Face::NegY, 8, 101, 87),
        (Face::PosZ, 12, 1500, 901),
        (Face::PosY, 16, 40_001, 12_345),
    ]
    .iter()
    .map(|&(f, l, x, y)| PatchId::new(f, l, x, y).expect("id"))
    .collect();
    (t, model, ids)
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../planetary-dataset/tests/fixtures")
}

fn dataset_with_colour() -> (PlanetTerrain, LodModel, Vec<PatchId>) {
    let mut ds = Dataset::open(&fixture_dir()).expect("fixture");
    let t = ds.index().header().tile_intervals;
    let field = |d: DVec3| [128.0 + 100.0 * d.x, 128.0 + 90.0 * d.y, 128.0 + 80.0 * d.z];
    let src = move |id: PatchId| colour_tile_from_fn(id, t, field);
    let mut pack = Vec::new();
    let idx = build_colour_pyramid(
        &ColourBuildConfig {
            tile_intervals: t,
            finest_level: 3,
            workers: 1,
            height_manifest_hash: [0; 32],
        },
        &src,
        &mut pack,
    )
    .expect("colour build");
    ds.set_colour(ColourLayer::from_memory(&idx.to_bytes(), pack).expect("layer"))
        .expect("attach");
    let ds = Arc::new(ds);
    let n = 8;
    let source = DatasetSource {
        heights: DatasetHeights::new(ds.clone()),
        detail: DetailConfig::default(),
    };
    let terrain =
        PlanetTerrain::with_dataset(0x0034_0004_CE11, TerrainParams::demo_v3(), n, &source)
            .expect("terrain");
    let a0 = CubeSphere::new(n).sample_angle0();
    let model = LodModel::for_topology(&terrain, DEFAULT_KAPPA, a0);
    let (e, _) = level_offset(a0);
    let kmax = ds.max_sample_level();
    let mut ids = Vec::new();
    for extra in [0u8, 2, 5] {
        for s in 0..4 {
            let y = 1.0 - (f64::from(s) + 0.5) / 2.0;
            let r = (1.0 - y * y).max(0.0).sqrt();
            let a = f64::from(s) * 2.399_963_229_728_653 + f64::from(extra);
            ids.push(locate(
                DVec3::new(r * a.cos(), y, r * a.sin()),
                (kmax - e) + extra,
            ));
        }
    }
    (terrain, model, ids)
}

fn backend(software: bool) -> Option<WgpuBackend> {
    if software {
        WgpuBackend::new_offscreen_software(64, 64).ok()
    } else {
        let b = WgpuBackend::new_offscreen(64, 64).ok()?;
        if b.capabilities().software {
            return None;
        }
        Some(b)
    }
}

#[test]
fn procedural_cells_software_adapter() {
    let Some(mut b) = backend(true) else {
        println!("SKIP gpu_cell_vertex_buffer: no software adapter");
        return;
    };
    let (t, m, ids) = procedural();
    ledger(&mut b, "software/procedural", &t, &m, &ids);
}

#[test]
fn procedural_cells_hardware_whole_buffer() {
    let Some(mut b) = backend(false) else {
        println!("SKIP gpu_cell_vertex_buffer: no hardware adapter (covered by the software test)");
        return;
    };
    let (t, m, ids) = procedural();
    ledger(&mut b, "hardware/procedural", &t, &m, &ids);
}

#[test]
fn dataset_colour_cells_software_adapter() {
    let Some(mut b) = backend(true) else {
        println!("SKIP gpu_cell_vertex_buffer: no software adapter");
        return;
    };
    let (t, m, ids) = dataset_with_colour();
    ledger(&mut b, "software/dataset-colour", &t, &m, &ids);
}

#[test]
fn dataset_colour_cells_hardware_whole_buffer() {
    let Some(mut b) = backend(false) else {
        println!("SKIP gpu_cell_vertex_buffer: no hardware adapter (covered by the software test)");
        return;
    };
    let (t, m, ids) = dataset_with_colour();
    ledger(&mut b, "hardware/dataset-colour", &t, &m, &ids);
}
