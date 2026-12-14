//! Phase 33 (DRAW-03): mesh-level pair comparison of the GPU colour consumer. Real patches of a
//! procedural planet give colour tiles; the colour kernel runs through the non-blocking host, the
//! pack-scatter kernel writes the tile texel of every grid vertex into the land-colour attribute
//! of a vertex buffer of the colour layout, and the buffer is read back (a test tool, outside the
//! render path) and compared per vertex with the CPU twin (`synth_tile` sampled by
//! `pack_scatter_cpu`). Alpha bytes (the shoreline field) and every other word must be unchanged.
//! Runs on the software and the hardware adapter; skips on paravirtual adapters and without
//! compute.

use engine_render::{
    BufferDesc, BufferUsage, FenceState, PackScatterSpec, RenderBackend, VertexLayout,
    pack_scatter_cpu,
};
use engine_render_wgpu::WgpuBackend;
use engine_sdk::DVec3;
use planetary_core::gpu_colour::{
    ColourBatch, ColourTile, RULE_VALUES, TILE_SIZE, rule_words, synth_tile,
};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::mesh::PatchMesh;
use planetary_core::{CubeSphere, PlanetTerrain, TerrainParams, Topology, build_patch, locate};
use planetary_terrain::{PALETTE_W, colour_pack_spec, palette_rgba8_v3};

const N: u32 = 32;

fn check(b: &mut WgpuBackend, label: &str) {
    if b.adapter_summary().to_lowercase().contains("paravirtual") {
        println!("SKIP gpu_colour_draw: paravirtual adapter");
        return;
    }
    if b.compute_host().is_none() {
        println!("SKIP gpu_colour_draw: no compute host (the CPU colours stay)");
        return;
    }
    let terrain =
        PlanetTerrain::new(0x0007_5EED_2026_0030, TerrainParams::demo_v3(), N).expect("terrain");
    let model = LodModel::for_topology(&terrain, DEFAULT_KAPPA, CubeSphere::new(N).sample_angle0());
    let palette = palette_rgba8_v3();
    let dirs = [
        DVec3::new(0.3, 0.8, 0.5),
        DVec3::new(-0.7, 0.2, 0.6),
        DVec3::new(0.1, -0.9, -0.4),
    ];
    let ids: Vec<_> = dirs.iter().map(|d| locate(*d, 6)).collect();
    let meshes: Vec<PatchMesh> = ids
        .iter()
        .map(|id| build_patch(&terrain, &model, *id))
        .collect();
    let tiles: Vec<ColourTile> = ids
        .iter()
        .zip(&meshes)
        .map(|(id, m)| ColourTile::procedural(&terrain, *id, m, &palette, PALETTE_W))
        .collect();
    let batch = ColourBatch::new(&tiles, &rule_words()).expect("batch");

    let host = b.compute_host().expect("host");
    let fence = host
        .submit(
            1,
            "dispatch:gpu_colour",
            &batch.buffers(),
            &batch.passes(),
            &[3],
        )
        .expect("submit");
    let mut state = FenceState::Pending;
    // Polled without waiting (no wall clock in the planetary crates): yield between polls.
    for _ in 0..200_000 {
        state = host.fence(fence);
        if state != FenceState::Pending {
            break;
        }
        std::thread::yield_now();
    }
    assert_eq!(state, FenceState::Ready, "colour fence");

    let layout = VertexLayout::PosNormalUvMorphColor;
    let nv = ((N + 1) * (N + 1)) as usize;
    let stride_words = (layout.stride() / 4) as usize;
    let (mut worst, mut compared) = (0u8, 0usize);
    for (k, tile) in tiles.iter().enumerate() {
        // Seed words: distinct everywhere, alpha bytes vary, so any stray write shows.
        let seed: Vec<u32> = (0..nv * stride_words)
            .map(|i| (i as u32).wrapping_mul(0x9E37_79B1) ^ (k as u32 * 77))
            .collect();
        let bytes: Vec<u8> = seed.iter().flat_map(|w| w.to_le_bytes()).collect();
        let vb = b
            .create_buffer(
                &BufferDesc {
                    label: "colour-draw-vb",
                    usage: BufferUsage::Vertex,
                },
                &bytes,
            )
            .expect("vertex buffer");
        let spec = colour_pack_spec(layout, N, k as u32).expect("colour layout");
        b.compute_host()
            .expect("host")
            .scatter_pack(1, 3, vb, spec)
            .expect("scatter_pack");
        let got: Vec<u32> = b
            .vertex_buffer_read(vb)
            .expect("read back")
            .chunks(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();

        // The CPU twin of the whole chain: synthesised tile texels, then the nearest-texel map.
        let texels: Vec<u32> = synth_tile(RULE_VALUES, tile, TILE_SIZE)
            .chunks(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        let mut expect = seed.clone();
        let cpu_spec = PackScatterSpec {
            src_offset: 0,
            ..spec
        };
        pack_scatter_cpu(&texels, &mut expect, cpu_spec).expect("twin");
        let ca = spec.dst_offset as usize;
        for v in 0..nv {
            for w in 0..stride_words {
                let (g, e) = (got[v * stride_words + w], expect[v * stride_words + w]);
                if w == ca {
                    assert_eq!(g >> 24, e >> 24, "tile {k} vertex {v}: alpha byte changed");
                    for c in 0..3 {
                        let d = ((g >> (8 * c)) & 255).abs_diff((e >> (8 * c)) & 255) as u8;
                        worst = worst.max(d);
                    }
                    compared += 1;
                } else {
                    assert_eq!(g, e, "tile {k} vertex {v} word {w} must be untouched");
                }
            }
        }
    }
    assert!(b.compute_host().expect("host").release(1));
    println!("{label}: {compared} grid vertices compared, worst colour byte difference {worst}");
    assert!(
        worst <= 1,
        "GPU vertex colour differs from the CPU twin by {worst} levels"
    );
}

#[test]
fn gpu_colour_reaches_the_vertex_buffer_software_adapter() {
    let Ok(mut b) = WgpuBackend::new_offscreen_software(64, 64) else {
        assert!(
            !std::env::var("ARC_REQUIRE_ADAPTER").is_ok_and(|v| v == "1"),
            "no software adapter"
        );
        println!("SKIP gpu_colour_draw: no software adapter");
        return;
    };
    check(&mut b, "software");
}

#[test]
fn gpu_colour_reaches_the_vertex_buffer_hardware() {
    let Ok(mut b) = WgpuBackend::new_offscreen(64, 64) else {
        println!("SKIP gpu_colour_draw: no adapter");
        return;
    };
    if b.capabilities().software {
        println!("SKIP gpu_colour_draw: software adapter (covered by the software test)");
        return;
    }
    check(&mut b, "hardware");
}
