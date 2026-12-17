//! PLAN 11-08 image scene: a real v3 terrain patch (a deterministic search picks a mountain
//! region) rendered through `LitTextured` with the app's directional light on the software
//! adapter (WARP / lavapipe).
//!
//! The palette is a TEST ramp (a gentle green to grey ramp by height), not the app palette, so
//! the golden pins geometry, vertex normals and light, not the app colours. Same env flags as
//! `atmosphere_ring.rs` (`ARC_REQUIRE_ADAPTER`, `ARC_UPDATE_GOLDENS`, `ARC_REQUIRE_GOLDENS`).
//!
//! The relief assertions run whenever an adapter exists, independent of any golden:
//! luminance spread over the land pixels, a control with radial (smooth sphere) normals that
//! must be much flatter, and v3 against v2.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use engine_render::{
    BufferDesc, BufferUsage, DistanceFog, DrawCommand, FramePacket, Mat3, Mat4, MeshHandle,
    PassPacket, PipelineDesc, RenderBackend, ShaderId, TextureDesc, TextureId, VertexLayout,
    encode_indices, encode_lit_vertices,
};
use engine_render_wgpu::WgpuBackend;
use engine_sdk::{DVec3, Vec3};
use planetary_app::{relief_light, sun_direction_for_target};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::mesh::PatchMesh;
use planetary_core::{CubeSphere, PlanetTerrain, TerrainParams, Topology, build_patch, locate};

const W: usize = 96;
const CHANNEL_TOLERANCE: u8 = 2;
const MAX_BAD_FRACTION: f64 = 0.005;
const SEED: u64 = 0x0007_5EED_2026_0001;
const LEVEL: u8 = 8;
const GRID_N: u32 = 16;
const SEARCH_DIRECTIONS: u32 = 1500;
const CLEAR: [f32; 4] = [0.02, 0.03, 0.08, 1.0];
/// Camera altitude above the patch centre and its pitch below the horizon.
const CAM_ALT_M: f64 = 50_000.0;
const CAM_PITCH_DEG: f64 = 35.0;
const FOV_Y_DEG: f32 = 30.0;

/// Luminance (0..255) standard deviation floor over the land pixels of the v3 render: half the
/// measured value (5.48).
const RELIEF_STD_FLOOR: f64 = 2.7;
/// The radial-normal control must have at most this share of the v3 variance.
const MAX_CONTROL_VARIANCE_RATIO: f64 = 0.5;
/// v3 luminance std must exceed v2 by this factor.
const V3_OVER_V2_FACTOR: f64 = 2.0;

fn env_flag(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v == "1")
}

fn platform_dir() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

fn golden_path(scene: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
        .join(platform_dir())
        .join(format!("{scene}.png"))
}

fn artifact_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join("target")
        .join("image-diff")
}

fn write_png(path: &Path, rgba: &[u8]) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).expect("create dir");
    }
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), W as u32, W as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    writer.write_image_data(rgba).expect("png data");
}

fn read_png(path: &Path) -> Result<(Vec<u8>, u32, u32), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let mut reader = png::Decoder::new(Cursor::new(bytes))
        .read_info()
        .map_err(|e| format!("decode {}: {e}", path.display()))?;
    let (color, depth) = reader.output_color_type();
    if color != png::ColorType::Rgba || depth != png::BitDepth::Eight {
        return Err(format!("expected RGBA8, got {color:?} {depth:?}"));
    }
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| "png too large".to_string())?;
    let mut buf = vec![0u8; size];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("decode {}: {e}", path.display()))?;
    buf.truncate(info.buffer_size());
    Ok((buf, info.width, info.height))
}

/// `(max channel delta, pixels over tolerance)`, or an error for mismatched sizes.
fn compare(actual: &[u8], golden: &[u8]) -> Result<(u8, usize), String> {
    let want = W * W * 4;
    if actual.len() != want || golden.len() != want {
        return Err(format!(
            "size mismatch: expected {want} bytes, actual {} golden {}",
            actual.len(),
            golden.len()
        ));
    }
    let mut max_delta = 0u8;
    let mut bad = 0usize;
    for (a, g) in actual
        .as_chunks::<4>()
        .0
        .iter()
        .zip(golden.as_chunks::<4>().0)
    {
        let d = (0..4).map(|c| a[c].abs_diff(g[c])).max().unwrap_or(0);
        max_delta = max_delta.max(d);
        if d > CHANNEL_TOLERANCE {
            bad += 1;
        }
    }
    Ok((max_delta, bad))
}

fn adapter_or_skip() -> Option<WgpuBackend> {
    match WgpuBackend::new_offscreen_software(W as u32, W as u32) {
        Ok(b) => {
            println!("terrain_relief adapter: {}", b.adapter_summary());
            Some(b)
        }
        Err(e) => {
            assert!(
                !env_flag("ARC_REQUIRE_ADAPTER"),
                "terrain_relief: ARC_REQUIRE_ADAPTER=1 but no software adapter: {e}"
            );
            println!("SKIP terrain_relief: no software adapter: {e}");
            None
        }
    }
}

fn check_golden(scene: &str, actual: &[u8]) {
    let path = golden_path(scene);
    let exists = path.exists();
    if env_flag("ARC_UPDATE_GOLDENS") {
        write_png(&path, actual);
        println!("terrain_relief {scene}: wrote golden {}", path.display());
    } else if !exists {
        let msg = format!(
            "terrain_relief {scene}: no golden at {} (ARC_UPDATE_GOLDENS=1 creates it)",
            path.display()
        );
        assert!(!env_flag("ARC_REQUIRE_GOLDENS"), "{msg}");
        println!("SKIP {msg}");
    } else {
        let (golden, gw, gh) = read_png(&path).expect("golden decodes");
        assert_eq!((gw as usize, gh as usize), (W, W), "golden size");
        let (max_delta, bad) = compare(actual, &golden).expect("sizes match");
        let frac = bad as f64 / (W * W) as f64;
        if frac > MAX_BAD_FRACTION {
            write_png(&artifact_dir().join(format!("{scene}-actual.png")), actual);
            panic!(
                "terrain_relief {scene}: {bad} pixels differ by more than {CHANNEL_TOLERANCE} (max delta {max_delta})"
            );
        }
        println!(
            "terrain_relief {scene}: ok (max channel delta {max_delta}, {bad} over tolerance)"
        );
    }
}

// ---------------------------------------------------------------- scene

struct Scene {
    mesh: PatchMesh,
    /// Unit direction of the patch centre.
    dir: DVec3,
    radius: f64,
}

fn terrain(params: TerrainParams) -> (PlanetTerrain, LodModel) {
    let t = PlanetTerrain::new(SEED, params, GRID_N).expect("terrain");
    let cube = CubeSphere::new(GRID_N);
    let model = LodModel::for_topology(&t, DEFAULT_KAPPA, cube.sample_angle0());
    (t, model)
}

/// Fibonacci sphere direction `i` of `count`: deterministic, no RNG.
fn fib_dir(i: u32, count: u32) -> DVec3 {
    let golden = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    let y = 1.0 - 2.0 * (f64::from(i) + 0.5) / f64::from(count);
    let r = (1.0 - y * y).sqrt();
    let a = golden * f64::from(i);
    DVec3::new(a.cos() * r, y, a.sin() * r)
}

fn vertex_dir(mesh: &PatchMesh, i: usize) -> DVec3 {
    let p = mesh.vertices[i].position;
    (mesh.origin + DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))).normalize()
}

/// 95th percentile of `1 - n.radial` over the grid vertices of a patch.
fn p95_slope(mesh: &PatchMesh) -> f64 {
    let mut s: Vec<f64> = (0..mesh.vertices.len())
        .map(|i| {
            let n = mesh.vertices[i].normal;
            1.0 - DVec3::new(f64::from(n[0]), f64::from(n[1]), f64::from(n[2]))
                .dot(vertex_dir(mesh, i))
        })
        .collect();
    s.sort_by(f64::total_cmp);
    s[s.len() * 95 / 100]
}

/// The all-land level-8 patch with the highest p95 slope among a fixed set of directions.
fn mountain_direction() -> DVec3 {
    static DIR: std::sync::OnceLock<DVec3> = std::sync::OnceLock::new();
    *DIR.get_or_init(search_mountain_direction)
}

fn search_mountain_direction() -> DVec3 {
    let (t, model) = terrain(TerrainParams::demo_v3());
    let sea = t.params().sea_level;
    let mut best = (f64::MIN, DVec3::X);
    for i in 0..SEARCH_DIRECTIONS {
        let d = fib_dir(i, SEARCH_DIRECTIONS);
        let mesh = build_patch(&t, &model, locate(d, LEVEL));
        if mesh.height_min <= sea {
            continue;
        }
        let s = p95_slope(&mesh);
        if s > best.0 {
            best = (s, d);
        }
    }
    assert!(
        best.0 > 0.0,
        "no all-land patch among the search directions"
    );
    best.1
}

fn scene(params: TerrainParams, dir: DVec3) -> Scene {
    let (t, model) = terrain(params);
    let mesh = build_patch(&t, &model, locate(dir, LEVEL));
    Scene {
        dir: mesh.origin.normalize(),
        mesh,
        radius: t.params().radius,
    }
}

fn palette_texture(b: &mut WgpuBackend) -> TextureId {
    // TEST palette: 16 columns (height) by 8 identical rows, a nearly flat olive, so luminance variation comes from the normals.
    let mut data = Vec::new();
    for _row in 0..8 {
        for x in 0..16u32 {
            let k = x as f32 / 15.0;
            let c = |lo: f32, hi: f32| ((lo + (hi - lo) * k) * 255.0) as u8;
            data.extend_from_slice(&[c(0.40, 0.44), c(0.46, 0.46), c(0.32, 0.36), 255]);
        }
    }
    b.create_texture(
        &TextureDesc {
            label: "test-palette",
            width: 16,
            height: 8,
        },
        &data,
    )
    .expect("palette")
}

/// Reverse-Z infinite projection (right-handed, NDC depth 0..1), as `engine_render::Camera`.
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

/// Render `s`; with `radial` every vertex normal is replaced by its radial direction.
fn render(b: &mut WgpuBackend, s: &Scene, radial: bool) -> Vec<u8> {
    let lit = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .expect("lit pipeline");
    let tex = palette_texture(b);
    let mut verts = s.mesh.vertices.clone();
    if radial {
        for (i, v) in verts.iter_mut().enumerate() {
            let d = vertex_dir(&s.mesh, i);
            v.normal = [d.x as f32, d.y as f32, d.z as f32];
        }
    }
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "vb",
                usage: BufferUsage::Vertex,
            },
            &encode_lit_vertices(&verts),
        )
        .expect("vb");
    let ib = b
        .create_buffer(
            &BufferDesc {
                label: "ib",
                usage: BufferUsage::Index,
            },
            &encode_indices(&s.mesh.indices),
        )
        .expect("ib");
    let mesh = MeshHandle::new(VertexLayout::PosNormalUv, vb, verts.len() as u32)
        .with_indices(ib, s.mesh.indices.len() as u32);

    // Camera: CAM_ALT_M above the sphere under the patch centre, pulled back towards the south
    // so it looks at the centre at CAM_PITCH_DEG below the horizon. f64 eye, f32 camera-relative.
    let up = s.dir;
    let north = (DVec3::Y - up * DVec3::Y.dot(up)).normalize();
    let back = CAM_ALT_M / CAM_PITCH_DEG.to_radians().tan();
    let target = up * (s.radius + 0.5 * (s.mesh.height_min + s.mesh.height_max));
    let side = north.cross(up).normalize();
    let eye = target + up * CAM_ALT_M - side * back;
    let fwd = (target - eye).normalize();
    let right = fwd.cross(up).normalize();
    let cam_up = right.cross(fwd);
    let f32v = |v: DVec3| Vec3::new(v.x as f32, v.y as f32, v.z as f32);
    let (r, u, bk) = (f32v(right), f32v(cam_up), f32v(-fwd));
    let view = Mat4::from_cols_array(&[
        r.x, u.x, bk.x, 0.0, r.y, u.y, bk.y, 0.0, r.z, u.z, bk.z, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);
    let model = Mat4::from_translation(f32v(s.mesh.origin - eye));
    let proj = projection(FOV_Y_DEG.to_radians(), 1.0, 100.0);

    let light = relief_light(s.dir);
    assert_eq!(light.direction, sun_direction_for_target(s.dir));
    let packet = FramePacket {
        frame_index: 0,
        light,
        fog: DistanceFog::default(),
        passes: vec![PassPacket {
            name: "main".to_string(),
            color_target: TextureId::BACKBUFFER,
            depth_target: Some(TextureId::DEPTH),
            clear_color: CLEAR,
            clear_depth: 0.0,
            draws: vec![DrawCommand {
                blend: false,
                pipeline: lit,
                mesh,
                mvp: proj * view * model,
                model,
                normal: Mat3::IDENTITY,
                base_color: [1.0; 4],
                texture: Some(tex),
                morph: 0.0,
            }],
        }],
        ..Default::default()
    };
    b.submit(&packet).expect("submit");
    let buf = b.read_offscreen_rgba8().expect("readback");
    assert_eq!(buf.len(), W * W * 4);
    buf
}

fn luma(p: &[u8]) -> f64 {
    0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2])
}

/// Land = not the clear colour; the clear bytes are the (sRGB encoded) top-left pixel, which the
/// patch never covers (asserted by the callers through the land-pixel count).
fn is_land(img: &[u8], p: &[u8]) -> bool {
    p[..3] != img[..3]
}

/// `(land pixel count, luminance variance)` over the land pixels of `mask_img`, measured on `img`.
fn land_variance(img: &[u8], mask_img: &[u8]) -> (usize, f64) {
    let vals: Vec<f64> = img
        .as_chunks::<4>()
        .0
        .iter()
        .zip(mask_img.as_chunks::<4>().0.iter())
        .filter(|(_, m)| is_land(mask_img, *m))
        .map(|(p, _)| luma(p))
        .collect();
    let n = vals.len().max(1) as f64;
    let mean = vals.iter().sum::<f64>() / n;
    (
        vals.len(),
        vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n,
    )
}

fn v3_scene() -> Scene {
    scene(TerrainParams::demo_v3(), mountain_direction())
}

#[test]
fn relief_luminance_variance_is_visible() {
    let Some(mut b) = adapter_or_skip() else {
        return;
    };
    let img = render(&mut b, &v3_scene(), false);
    let (count, var) = land_variance(&img, &img);
    eprintln!("v3 land pixels {count}, luminance std {:.3}", var.sqrt());
    assert!(count > W * W / 4, "patch covers too little: {count}");
    assert!(var.sqrt() >= RELIEF_STD_FLOOR, "relief std {}", var.sqrt());
}

#[test]
fn normals_not_colours_make_the_relief() {
    let Some(mut b) = adapter_or_skip() else {
        return;
    };
    let s = v3_scene();
    let img = render(&mut b, &s, false);
    let ctl = render(&mut b, &s, true);
    let (_, v3) = land_variance(&img, &img);
    let (_, flat) = land_variance(&ctl, &img);
    eprintln!(
        "v3 variance {v3:.3}, radial-normal variance {flat:.3}, ratio {:.3}",
        flat / v3
    );
    assert!(
        flat <= MAX_CONTROL_VARIANCE_RATIO * v3,
        "radial {flat} vs height-derived {v3}"
    );
}

#[test]
fn v2_terrain_is_visibly_flatter_than_v3() {
    let Some(mut b) = adapter_or_skip() else {
        return;
    };
    let dir = mountain_direction();
    let v3 = render(&mut b, &scene(TerrainParams::demo_v3(), dir), false);
    let v2 = render(&mut b, &scene(TerrainParams::demo_v2(), dir), false);
    let (_, var3) = land_variance(&v3, &v3);
    let (_, var2) = land_variance(&v2, &v2);
    eprintln!("luminance std v3 {:.3}, v2 {:.3}", var3.sqrt(), var2.sqrt());
    assert!(var3.sqrt() > V3_OVER_V2_FACTOR * var2.sqrt());
}

#[test]
fn terrain_relief_golden() {
    let Some(mut b) = adapter_or_skip() else {
        return;
    };
    let img = render(&mut b, &v3_scene(), false);
    check_golden("terrain_relief_v3", &img);
}

#[test]
fn compare_detects_a_three_pixel_change() {
    let golden = vec![100u8; W * W * 4];
    let mut actual = golden.clone();
    assert_eq!(compare(&actual, &golden), Ok((0, 0)));
    for x in 0..3 {
        actual[x * 4] = 140;
    }
    let (max, bad) = compare(&actual, &golden).unwrap();
    assert_eq!((max, bad), (40, 3));
    // 3 pixels of 9216 is below the 0.5% cap on its own: the guard is the cap on larger blocks.
    for y in 0..8 {
        for x in 0..8 {
            actual[(y * W + x) * 4] = 140;
        }
    }
    let (_, bad) = compare(&actual, &golden).unwrap();
    assert!(bad as f64 / (W * W) as f64 > MAX_BAD_FRACTION);
    assert!(compare(&actual[..16], &golden).is_err());
}
