//! Phase 30 (TER-03, TER-04, verification): CPU terrain against terrain whose grid positions and
//! normals come from the GPU detail kernel, rendered offscreen through the lit pipeline from
//! orbit, at the limb and near the surface for the rocky, desert and ice generators (and the
//! earthlike v3 one), with the same colours (the CPU uv), the same camera and the same light.
//! The images are written to `target/phase30/` for a visual check, and the pixel difference is
//! asserted small. Skirt vertices keep the CPU values (the kernel produces the grid).
//!
//! The GPU only replaces `position` and `normal` of the `(n + 1)^2` grid vertices after the
//! patch was built; nothing CPU-side changes. GPU tests skip without an adapter and render on
//! the software adapter (the lit pipeline is WARP-safe).

#[path = "support/review_view.rs"]
mod view;

use std::path::{Path, PathBuf};

use engine_render::{
    BufferDesc, BufferUsage, DistanceFog, DrawCommand, FramePacket, Mat3, Mat4, MeshHandle,
    PassPacket, PipelineDesc, RenderBackend, ShaderId, TextureDesc, TextureId, VertexLayout,
    encode_indices, encode_lit_vertices,
};
use engine_render_wgpu::WgpuBackend;
use engine_sdk::{DVec3, Vec3};
use planetary_app::{AppSettings, relief_light};
use planetary_core::gpu_detail::{PatchBatch, STORAGE_BUFFERS};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::mesh::PatchMesh;
use planetary_core::{
    Archetype, CubeSphere, PatchId, PlanetProfile, PlanetTerrain, TerrainParams, Topology,
    build_patch, locate, patch_center_dir,
};
use planetary_terrain::{
    PALETTE_W, palette_rgba8_airless, palette_rgba8_desert, palette_rgba8_ice, palette_rgba8_v3,
};

const W: u32 = 480;
const H: u32 = 320;
const N: u32 = 32;
/// A pixel counts as different above this per-channel difference.
const CHANNEL_TOLERANCE: i32 = 6;
/// Share of pixels allowed to differ (grid normals and positions agree to f32 rounding).
const MAX_BAD_FRACTION: f64 = 0.002;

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

/// Replaces the grid vertices of `mesh` with the GPU grid.
fn with_gpu_grid(mesh: &PatchMesh, grid: &planetary_core::gpu_detail::PatchGrid) -> PatchMesh {
    let mut m = mesh.clone();
    for (k, (p, n)) in grid.positions.iter().zip(&grid.normals).enumerate() {
        m.vertices[k].position = *p;
        m.vertices[k].normal = *n;
    }
    m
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

fn render(
    b: &mut WgpuBackend,
    meshes: &[PatchMesh],
    palette: &[u8],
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
    let rows = (palette.len() / (4 * PALETTE_W as usize)) as u32;
    let tex = b
        .create_texture(
            &TextureDesc {
                label: "palette",
                width: PALETTE_W,
                height: rows,
            },
            palette,
        )
        .expect("palette");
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
    for m in meshes {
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
            texture: Some(tex),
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
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/phase30");
    std::fs::create_dir_all(&d).expect("dump dir");
    d
}

/// Runs every world and pose; returns the worst bad-pixel fraction.
fn review(label: &str, b: &mut WgpuBackend) -> f64 {
    let mut worst = 0f64;
    for w in worlds() {
        let t = &w.terrain;
        let r = t.params().radius;
        let model = LodModel::for_topology(t, DEFAULT_KAPPA, CubeSphere::new(N).sample_angle0());
        let target = mountain_dir(t, &model);
        for pose in &POSES {
            let ids = ids_for(t, target, pose);
            let cpu: Vec<PatchMesh> = ids.iter().map(|id| build_patch(t, &model, *id)).collect();
            let batch = PatchBatch::new(t, &ids).expect("batch");
            let (grids, run) = batch
                .run_blocking(|bufs, passes, read| b.run_program(bufs, passes, read))
                .expect("gpu run");
            let gpu: Vec<PatchMesh> = cpu
                .iter()
                .zip(&grids)
                .map(|(m, g)| with_gpu_grid(m, g))
                .collect();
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
            // Low sun from the side so slopes shade (the light travels away from the sun).
            let e = 18f64.to_radians();
            let sun = -(tangent * e.cos() + target * e.sin()).normalize();
            let a = render(b, &cpu, &w.palette, eye, surf, sun, z_near);
            let g = render(b, &gpu, &w.palette, eye, surf, sun, z_near);
            let mut bad = 0usize;
            let mut diff = vec![0u8; a.len()];
            let mut max_d = 0;
            for (i, (pa, pg)) in a
                .as_chunks::<4>()
                .0
                .iter()
                .zip(g.as_chunks::<4>().0)
                .enumerate()
            {
                let d = (0..3)
                    .map(|c| (i32::from(pa[c]) - i32::from(pg[c])).abs())
                    .max()
                    .unwrap_or(0);
                max_d = max_d.max(d);
                if d > CHANNEL_TOLERANCE {
                    bad += 1;
                }
                let v = (d * 8).min(255) as u8;
                diff[i * 4..i * 4 + 4].copy_from_slice(&[v, v, v, 255]);
            }
            let frac = bad as f64 / f64::from(W * H);
            worst = worst.max(frac);
            println!(
                "{label}/{}/{}: {} patches, gpu kernel {:?}, max channel diff {max_d}, bad {:.5}",
                w.name,
                pose.name,
                ids.len(),
                run.timing.map(|t| t.ms),
                frac
            );
            let stem = format!("{label}_{}_{}", w.name, pose.name);
            view::write_png(&dump_dir().join(format!("{stem}_cpu.png")), &a, W, H);
            view::write_png(&dump_dir().join(format!("{stem}_gpu.png")), &g, W, H);
            view::write_png(&dump_dir().join(format!("{stem}_diff8x.png")), &diff, W, H);
            assert!(
                frac <= MAX_BAD_FRACTION,
                "{stem}: {frac} of the pixels differ"
            );
            // The scene must show terrain, not an empty frame.
            let lit_px = a
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[..3] != a[..3])
                .count();
            assert!(
                lit_px > (W * H / 20) as usize,
                "{stem}: nothing rendered ({lit_px})"
            );
        }
    }
    worst
}

#[test]
fn gpu_grid_renders_like_the_cpu_grid_on_the_software_adapter() {
    let Ok(mut b) = WgpuBackend::new_offscreen_software(W, H) else {
        println!("SKIP gpu_detail_review: no software adapter");
        return;
    };
    if !b.program_supported(STORAGE_BUFFERS) {
        println!("SKIP gpu_detail_review: software adapter cannot run the kernel");
        return;
    }
    println!("software adapter: {}", b.adapter_summary());
    review("software", &mut b);
}

#[test]
fn gpu_grid_renders_like_the_cpu_grid_on_hardware() {
    let Ok(mut b) = WgpuBackend::new_offscreen(W, H) else {
        println!("SKIP gpu_detail_review: no hardware adapter");
        return;
    };
    if b.capabilities().software || b.adapter_summary().to_lowercase().contains("paravirtual") {
        println!("SKIP gpu_detail_review: software or paravirtual adapter");
        return;
    }
    if !b.program_supported(STORAGE_BUFFERS) {
        println!("SKIP gpu_detail_review: adapter cannot run the kernel");
        return;
    }
    println!("hardware adapter: {}", b.adapter_summary());
    review("hardware", &mut b);
}
