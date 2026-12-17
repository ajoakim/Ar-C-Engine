//! Phase 31 (COL-04, verification): colour from the palette only, from the CPU colour-synthesis
//! twin and from the GPU colour kernel, rendered offscreen through the lit pipeline from orbit, at
//! the limb and near the surface for the rocky, desert and ice generators and the earthlike v3
//! one, with the same meshes, camera and light; only the colour texture of each patch differs.
//! The images are written to `target/phase31/` for a visual check (palette, cpu, gpu, the
//! difference of GPU and CPU at 8x and of CPU and palette at 4x), and the numbers are asserted:
//! GPU against CPU within the per-channel tolerance, the mean colour of the synthesised image
//! close to the palette image (the detail is zero mean, nothing shifts), no step across the
//! shared border of neighbouring tiles. The level-to-level check is CPU only and lives in
//! planetary-core `gpu_colour_parity::detail_does_not_jump_between_mesh_levels`.
//!
//! The GPU kernel fills a tile array through the output the adapter chooses; the tile becomes a
//! draw texture on the GPU (no readback). GPU tests skip without an adapter; the hardware run also
//! skips on software and paravirtual adapters.

#[path = "support/review_view.rs"]
mod view;

use std::path::{Path, PathBuf};

use engine_render::{
    BufferDesc, BufferUsage, DistanceFog, DrawCommand, FramePacket, Mat3, Mat4, MeshHandle,
    PassPacket, PipelineDesc, RenderBackend, ShaderId, TextureDesc, TextureId, TileArrayDesc,
    TileOutput, VertexLayout, choose_tile_output, edge_aligned_uv, encode_indices,
    encode_lit_vertices,
};
use engine_render_wgpu::WgpuBackend;
use engine_sdk::{DVec3, Vec3};
use planetary_app::{AppSettings, relief_light};
use planetary_core::gpu_colour::{
    ColourBatch, ColourTile, RULE_VALUES, TILE_SIZE, program_tex, synth_tile,
};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::mesh::PatchMesh;
use planetary_core::{
    Archetype, CubeSphere, Edge, PatchId, PlanetProfile, PlanetTerrain, TerrainParams, Topology,
    build_patch, locate, patch_center_dir,
};
use planetary_terrain::{
    PALETTE_W, palette_rgba8_airless, palette_rgba8_desert, palette_rgba8_ice, palette_rgba8_v3,
};

const W: u32 = 480;
const H: u32 = 320;
const N: u32 = 32;
/// A pixel counts as different above this per-channel difference (GPU against CPU colour).
const CHANNEL_TOLERANCE: i32 = 4;
/// Share of pixels allowed to differ.
const MAX_BAD_FRACTION: f64 = 0.001;
/// Largest allowed per-channel change of the mean colour against the palette image.
const MEAN_SHIFT: f64 = 6.0;

struct World {
    name: &'static str,
    terrain: PlanetTerrain,
    palette: Vec<u8>,
}

fn worlds() -> Vec<World> {
    let generated = |a: Archetype| {
        let profile = PlanetProfile::from_seed(1, Some(a));
        let mut s = AppSettings::default();
        s.set_generated(&profile).expect("generated planet");
        (s.terrain.world_seed, s.terrain.terrain)
    };
    let mk = |(seed, p): (u64, TerrainParams)| PlanetTerrain::new(seed, p, N).expect("terrain");
    vec![
        World {
            name: "earthlike",
            terrain: mk((0x0007_5EED_2026_0030, TerrainParams::demo_v3())),
            palette: palette_rgba8_v3(),
        },
        World {
            name: "rocky",
            terrain: mk(generated(Archetype::RockyAirless)),
            palette: palette_rgba8_airless(1),
        },
        World {
            name: "desert",
            terrain: mk(generated(Archetype::Desert)),
            palette: palette_rgba8_desert(1),
        },
        World {
            name: "ice",
            terrain: mk(generated(Archetype::Ice)),
            palette: palette_rgba8_ice(1),
        },
    ]
}

struct Pose {
    name: &'static str,
    /// Mesh level of the patches.
    level: u8,
    /// Patches within this many patch widths of the target (None: the whole level).
    span: Option<i32>,
    /// Camera altitude over the target as a multiple of the planet radius (orbit) or metres.
    alt_radius: Option<f64>,
    alt_m: f64,
    /// Camera offset from the target along the horizon, metres (limb: far to the side).
    back_m: f64,
}

/// Orbit looks at the whole disc; limb and near place the camera relative to the radius so every
/// world gets a comparable view (`alt`, `back` are fractions of the radius for limb, metres for
/// near).
const POSES: [Pose; 3] = [
    Pose {
        name: "orbit",
        level: 2,
        span: None,
        alt_radius: Some(2.6),
        alt_m: 0.0,
        back_m: 0.0,
    },
    Pose {
        name: "limb",
        level: 4,
        span: Some(4),
        alt_radius: None,
        alt_m: 0.05,
        back_m: 0.35,
    },
    Pose {
        name: "near",
        level: 12,
        span: Some(2),
        alt_radius: None,
        alt_m: 500.0,
        back_m: 1_400.0,
    },
];

/// Direction of the steepest all-land level-9 patch among a fixed set (as `terrain_relief.rs`).
fn mountain_dir(t: &PlanetTerrain, model: &LodModel) -> DVec3 {
    let golden = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    let count = 80u32;
    let mut best = (f64::MIN, DVec3::X);
    for i in 0..count {
        let y = 1.0 - 2.0 * (f64::from(i) + 0.5) / f64::from(count);
        let r = (1.0 - y * y).sqrt();
        let a = golden * f64::from(i);
        let d = DVec3::new(a.cos() * r, y, a.sin() * r);
        let mesh = build_patch(t, model, locate(d, 9));
        if mesh.height_min <= t.params().sea_level + 1.0 {
            continue;
        }
        let mut s: Vec<f64> = (0..(N as usize + 1) * (N as usize + 1))
            .map(|k| {
                let n = mesh.vertices[k].normal;
                let p = mesh.vertices[k].position;
                let up = (mesh.origin
                    + DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])))
                .normalize();
                1.0 - DVec3::new(f64::from(n[0]), f64::from(n[1]), f64::from(n[2])).dot(up)
            })
            .collect();
        s.sort_by(f64::total_cmp);
        let p95 = s[s.len() * 95 / 100];
        if p95 > best.0 {
            best = (p95, d);
        }
    }
    best.1
}

fn ids_for(t: &PlanetTerrain, target: DVec3, pose: &Pose) -> Vec<PatchId> {
    let mut out: Vec<PatchId> = Vec::new();
    match pose.span {
        None => out.extend(PatchId::level_iter(pose.level).filter(|id| {
            // the hemisphere the camera sees (plus a margin past the limb)
            patch_center_dir(*id).dot(target) > -0.25
        })),
        Some(k) => {
            let width = std::f64::consts::FRAC_PI_2 / f64::from(1u32 << pose.level);
            let up = if target.y.abs() < 0.9 {
                DVec3::Y
            } else {
                DVec3::X
            };
            let t1 = target.cross(up).normalize();
            let t2 = target.cross(t1).normalize();
            for i in -k..=k {
                for j in -k..=k {
                    let d = (target + t1 * (f64::from(i) * width) + t2 * (f64::from(j) * width))
                        .normalize();
                    let id = locate(d, pose.level);
                    if !out.contains(&id) {
                        out.push(id);
                    }
                }
            }
        }
    }
    let _ = t;
    out
}

fn projection(fov_y: f32, aspect: f32, z_near: f32) -> Mat4 {
    let f = 1.0 / (fov_y * 0.5).tan();
    Mat4::from_cols_array(&[
        f / aspect,
        0.0,
        0.0,
        0.0,
        0.0,
        f,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        -1.0,
        0.0,
        0.0,
        z_near,
        0.0,
    ])
}

/// Sets the uv of every vertex to the position inside the colour tile (edge aligned: the border
/// vertices address the border texels); skirt vertices take the uv of the grid vertex they hang
/// from.
fn tile_uv_mesh(mesh: &PatchMesh, n: u32) -> PatchMesh {
    let mut m = mesh.clone();
    let w = n + 1;
    let uv = |i: u32, j: u32| {
        [
            edge_aligned_uv(i as f32 / n as f32, TILE_SIZE),
            edge_aligned_uv(j as f32 / n as f32, TILE_SIZE),
        ]
    };
    for j in 0..w {
        for i in 0..w {
            m.vertices[(j * w + i) as usize].uv = uv(i, j);
        }
    }
    for (e, edge) in Edge::ALL.iter().enumerate() {
        for t in 0..w {
            let (i, j) = edge.vertex(n, t);
            m.vertices[(w * w + e as u32 * w + t) as usize].uv = uv(i, j);
        }
    }
    m
}

/// One draw per mesh, each with its own texture.
fn render(
    b: &mut WgpuBackend,
    meshes: &[PatchMesh],
    textures: &[TextureId],
    eye: DVec3,
    target: DVec3,
    sun_dir: DVec3,
    z_near: f32,
) -> Vec<u8> {
    let lit = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .expect("lit pipeline");
    let fwd = (target - eye).normalize();
    let world_up = if fwd.y.abs() < 0.95 {
        DVec3::Y
    } else {
        DVec3::X
    };
    let right = fwd.cross(world_up).normalize();
    let cam_up = right.cross(fwd);
    let f32v = |v: DVec3| Vec3::new(v.x as f32, v.y as f32, v.z as f32);
    let (r, u, bk) = (f32v(right), f32v(cam_up), f32v(-fwd));
    let view = Mat4::from_cols_array(&[
        r.x, u.x, bk.x, 0.0, r.y, u.y, bk.y, 0.0, r.z, u.z, bk.z, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);
    let proj = projection(35f32.to_radians(), W as f32 / H as f32, z_near);
    let mut draws = Vec::new();
    for (m, tex) in meshes.iter().zip(textures) {
        let vb = b
            .create_buffer(
                &BufferDesc {
                    label: "vb",
                    usage: BufferUsage::Vertex,
                },
                &encode_lit_vertices(&m.vertices),
            )
            .expect("vb");
        let ib = b
            .create_buffer(
                &BufferDesc {
                    label: "ib",
                    usage: BufferUsage::Index,
                },
                &encode_indices(&m.indices),
            )
            .expect("ib");
        let mesh = MeshHandle::new(VertexLayout::PosNormalUv, vb, m.vertices.len() as u32)
            .with_indices(ib, m.indices.len() as u32);
        let model = Mat4::from_translation(f32v(m.origin - eye));
        draws.push(DrawCommand {
            blend: false,
            pipeline: lit,
            mesh,
            mvp: proj * view * model,
            model,
            normal: Mat3::IDENTITY,
            base_color: [1.0; 4],
            texture: Some(*tex),
            morph: 0.0,
        });
    }
    let mut light = relief_light(target.normalize());
    light.direction = f32v(sun_dir);
    let packet = FramePacket {
        frame_index: 0,
        light,
        fog: DistanceFog::default(),
        passes: vec![PassPacket {
            name: "main".to_string(),
            color_target: TextureId::BACKBUFFER,
            depth_target: Some(TextureId::DEPTH),
            clear_color: [0.02, 0.03, 0.08, 1.0],
            clear_depth: 0.0,
            draws,
        }],
        ..Default::default()
    };
    b.submit(&packet).expect("submit");
    b.read_offscreen_rgba8().expect("readback")
}

fn dump_dir() -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/phase31");
    std::fs::create_dir_all(&d).expect("dump dir");
    d
}

/// Fills a tile array with the GPU kernel through the adapter's output and returns its draw
/// textures (one per tile) and the tiles read back for the seam check (a test-only readback).
fn gpu_tiles(
    b: &mut WgpuBackend,
    key: u64,
    tiles: &[ColourTile],
) -> (Vec<TextureId>, Vec<Vec<u8>>, TileOutput) {
    let batch = ColourBatch::new(tiles, RULE_VALUES).expect("batch");
    let desc = TileArrayDesc {
        size: TILE_SIZE,
        layers: batch.tiles(),
    };
    b.tile_array_release(key);
    b.tile_array_create(key, desc).expect("array");
    let out = choose_tile_output(&b.capabilities());
    match out {
        TileOutput::StorageTexture => b
            .tile_array_run_texture_program(key, program_tex(), &batch.inputs(), batch.groups())
            .expect("texture kernel"),
        TileOutput::Buffer => {
            b.submit_program_resident(key, &batch.buffers(), &batch.passes(), &[3])
                .expect("buffer kernel");
            b.tile_array_copy_from_resident(key, 0, batch.tiles(), key, 3)
                .expect("copy");
        }
    }
    let textures = (0..batch.tiles())
        .map(|l| {
            b.tile_array_texture(key, l, "gpu-tile")
                .expect("draw texture")
        })
        .collect();
    let read = (0..batch.tiles())
        .map(|l| b.tile_array_read(key, l).expect("read tile"))
        .collect();
    if out == TileOutput::Buffer {
        b.program_resident_release(key);
    }
    (textures, read, out)
}

fn mean_rgb(img: &[u8]) -> [f64; 3] {
    let mut m = [0.0; 3];
    let n = (img.len() / 4) as f64;
    for p in img.as_chunks::<4>().0 {
        for c in 0..3 {
            m[c] += f64::from(p[c]) / n;
        }
    }
    m
}

/// Largest per-channel difference between the right edge texels of `a` and the left edge texels
/// of `b` (tiles of neighbouring patches that share a border).
fn edge_step(a: &[u8], b: &[u8]) -> i32 {
    let s = TILE_SIZE as usize;
    (0..s)
        .flat_map(|y| (0..3).map(move |c| (y, c)))
        .map(|(y, c)| (i32::from(a[(y * s + s - 1) * 4 + c]) - i32::from(b[(y * s) * 4 + c])).abs())
        .max()
        .unwrap_or(0)
}

fn shade_diff(a: &[u8], b: &[u8], gain: i32) -> (Vec<u8>, i32, usize) {
    let mut diff = vec![0u8; a.len()];
    let (mut max_d, mut bad) = (0, 0usize);
    for (i, (pa, pb)) in a
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .enumerate()
    {
        let d = (0..3)
            .map(|c| (i32::from(pa[c]) - i32::from(pb[c])).abs())
            .max()
            .unwrap_or(0);
        max_d = max_d.max(d);
        if d > CHANNEL_TOLERANCE {
            bad += 1;
        }
        let v = (d * gain).min(255) as u8;
        diff[i * 4..i * 4 + 4].copy_from_slice(&[v, v, v, 255]);
    }
    (diff, max_d, bad)
}

/// Runs every world and pose; returns the worst bad-pixel fraction of GPU against CPU colour.
fn review(label: &str, b: &mut WgpuBackend) -> f64 {
    let mut worst = 0f64;
    for w in worlds() {
        let t = &w.terrain;
        let r = t.params().radius;
        let n = t.cells_per_edge();
        let model = LodModel::for_topology(t, DEFAULT_KAPPA, CubeSphere::new(N).sample_angle0());
        let target = mountain_dir(t, &model);
        for pose in &POSES {
            let ids = ids_for(t, target, pose);
            let meshes: Vec<PatchMesh> = ids.iter().map(|id| build_patch(t, &model, *id)).collect();
            let tiles: Vec<ColourTile> = ids
                .iter()
                .zip(&meshes)
                .map(|(id, m)| ColourTile::procedural(t, *id, m, &w.palette, PALETTE_W))
                .collect();
            let cpu_bytes: Vec<Vec<u8>> = tiles
                .iter()
                .map(|x| synth_tile(RULE_VALUES, x, TILE_SIZE))
                .collect();
            let tex_desc = TextureDesc {
                label: "tile",
                width: TILE_SIZE,
                height: TILE_SIZE,
            };
            let cpu_tex: Vec<TextureId> = cpu_bytes
                .iter()
                .map(|bytes| {
                    b.create_texture(&tex_desc, bytes)
                        .expect("cpu tile texture")
                })
                .collect();
            let (gpu_tex, gpu_bytes, out) = gpu_tiles(b, 0xC010_0001, &tiles);
            let tile_meshes: Vec<PatchMesh> = meshes.iter().map(|m| tile_uv_mesh(m, n)).collect();
            let rows = (w.palette.len() / (4 * PALETTE_W as usize)) as u32;
            let pal = b
                .create_texture(
                    &TextureDesc {
                        label: "palette",
                        width: PALETTE_W,
                        height: rows,
                    },
                    &w.palette,
                )
                .expect("palette");
            let surf = t.surface_point(target);
            let tangent = target.cross(DVec3::Y).normalize();
            let (eye, z_near) = match pose.alt_radius {
                Some(k) => (target * (r * k), (r * 0.05) as f32),
                None if pose.name == "limb" => (
                    surf + target * (pose.alt_m * r) + tangent * (pose.back_m * r),
                    (pose.alt_m * r * 0.02) as f32,
                ),
                None => (
                    surf + target * pose.alt_m + tangent * pose.back_m,
                    (pose.alt_m * 0.02).max(0.5) as f32,
                ),
            };
            let e = 18f64.to_radians();
            let sun = -(tangent * e.cos() + target * e.sin()).normalize();
            let pals = vec![pal; meshes.len()];
            let img_pal = render(b, &meshes, &pals, eye, surf, sun, z_near);
            let img_cpu = render(b, &tile_meshes, &cpu_tex, eye, surf, sun, z_near);
            let img_gpu = render(b, &tile_meshes, &gpu_tex, eye, surf, sun, z_near);
            let (diff_g, max_g, bad_g) = shade_diff(&img_cpu, &img_gpu, 8);
            let (diff_p, max_p, _) = shade_diff(&img_pal, &img_cpu, 4);
            let frac = bad_g as f64 / f64::from(W * H);
            worst = worst.max(frac);
            let (mp, mc, mg) = (mean_rgb(&img_pal), mean_rgb(&img_cpu), mean_rgb(&img_gpu));
            let shift = (0..3).map(|c| (mp[c] - mc[c]).abs()).fold(0.0, f64::max);
            // seams: neighbouring tiles that share a border (same level, next x on the same face)
            let mut seam = 0;
            for (i, a) in ids.iter().enumerate() {
                for (j, c) in ids.iter().enumerate() {
                    let (ax, ay) = a.xy();
                    let (cx, cy) = c.xy();
                    if a.face() == c.face() && a.level() == c.level() && ay == cy && cx == ax + 1 {
                        seam = seam.max(edge_step(&cpu_bytes[i], &cpu_bytes[j]));
                        seam = seam.max(edge_step(&gpu_bytes[i], &gpu_bytes[j]));
                    }
                }
            }
            println!(
                "{label}/{}/{} ({out:?}): {} patches, gpu vs cpu max {max_g} bad {frac:.5}, \
                 cpu vs palette max {max_p} mean shift {shift:.2}, tile edge step {seam}, \
                 mean pal {:?} cpu {:?} gpu {:?}",
                w.name,
                pose.name,
                ids.len(),
                mp.map(|v| v as i32),
                mc.map(|v| v as i32),
                mg.map(|v| v as i32),
            );
            let stem = format!("{label}_{}_{}", w.name, pose.name);
            let d = dump_dir();
            view::write_png(&d.join(format!("{stem}_palette.png")), &img_pal, W, H);
            view::write_png(&d.join(format!("{stem}_cpu.png")), &img_cpu, W, H);
            view::write_png(&d.join(format!("{stem}_gpu.png")), &img_gpu, W, H);
            view::write_png(
                &d.join(format!("{stem}_diff_gpu_cpu_8x.png")),
                &diff_g,
                W,
                H,
            );
            view::write_png(
                &d.join(format!("{stem}_diff_cpu_palette_4x.png")),
                &diff_p,
                W,
                H,
            );
            assert!(
                frac <= MAX_BAD_FRACTION,
                "{stem}: {frac} of the pixels differ"
            );
            assert!(
                shift <= MEAN_SHIFT,
                "{stem}: mean colour shifted by {shift}"
            );
            assert!(seam <= 3, "{stem}: step of {seam} across a tile border");
            let lit_px = img_pal
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[..3] != img_pal[..3])
                .count();
            assert!(lit_px > (W * H / 20) as usize, "{stem}: nothing rendered");
            let _ = mg;
            for t in cpu_tex.iter().chain(&gpu_tex) {
                b.destroy_texture(*t).expect("destroy");
            }
            b.destroy_texture(pal).expect("destroy palette");
        }
    }
    worst
}

#[test]
fn gpu_colour_renders_like_the_cpu_colour_on_the_software_adapter() {
    let Ok(mut b) = WgpuBackend::new_offscreen_software(W, H) else {
        assert!(
            !std::env::var("ARC_REQUIRE_ADAPTER").is_ok_and(|v| v == "1"),
            "no software adapter"
        );
        println!("SKIP gpu_colour_review: no software adapter");
        return;
    };
    if !b.program_supported(planetary_core::gpu_colour::STORAGE_BUFFERS) {
        assert!(
            !std::env::var("ARC_REQUIRE_ADAPTER").is_ok_and(|v| v == "1"),
            "software adapter cannot run the kernel"
        );
        println!("SKIP gpu_colour_review: software adapter cannot run the kernel");
        return;
    }
    println!("software adapter: {}", b.adapter_summary());
    review("software", &mut b);
}

#[test]
fn gpu_colour_renders_like_the_cpu_colour_on_hardware() {
    let Ok(mut b) = WgpuBackend::new_offscreen(W, H) else {
        println!("SKIP gpu_colour_review: no hardware adapter");
        return;
    };
    if b.capabilities().software || b.adapter_summary().to_lowercase().contains("paravirtual") {
        println!("SKIP gpu_colour_review: software or paravirtual adapter");
        return;
    }
    if !b.program_supported(planetary_core::gpu_colour::STORAGE_BUFFERS) {
        println!("SKIP gpu_colour_review: adapter cannot run the kernel");
        return;
    }
    println!("hardware adapter: {}", b.adapter_summary());
    review("hardware", &mut b);
}
