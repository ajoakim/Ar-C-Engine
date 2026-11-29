//! `--gpu-cull` (plan 16-02, ADR-0028): the GPU kernel against the exact `f64` CPU test, and the
//! rendered result of a descent with GPU culling against the CPU path.
//!
//! Both tests run on the hardware adapter and skip with a message on a software adapter (WARP and
//! lavapipe are not a performance reference and WARP crashes on the HDR pipeline) or when the
//! adapter cannot run compute and indirect execution. With `ARC_DUMP_DIR` set the render test
//! also writes PNGs of both runs and the absolute difference for visual review.

use std::path::{Path, PathBuf};

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{
    CullBound, CullFrame, DQuat, DVec3, Engine, EngineConfig, GpuCapabilities, RenderBackend,
    Runtime,
};
use planetary_app::{AppSettings, DescentScript, PlanetaryApp};
use planetary_core::lod::{
    HeightRange, View, cell_bound, eye_in_cone, frustum_visible, horizon_visible,
};
use planetary_core::{HexSphere, Topology};
use planetary_terrain::{cull_bound_of, cull_frame_of};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn dir(&mut self) -> DVec3 {
        loop {
            let v = DVec3::new(
                self.unit() * 2.0 - 1.0,
                self.unit() * 2.0 - 1.0,
                self.unit() * 2.0 - 1.0,
            );
            let l2 = v.x * v.x + v.y * v.y + v.z * v.z;
            if (0.01..=1.0).contains(&l2) {
                let l = l2.sqrt();
                return DVec3::new(v.x / l, v.y / l, v.z / l);
            }
        }
    }
}

fn backend_or_skip(w: u32, h: u32) -> Option<WgpuBackend> {
    let b = match WgpuBackend::new_offscreen(w, h) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("SKIP gpu_cull: no GPU adapter ({e})");
            return None;
        }
    };
    let c: GpuCapabilities = b.capabilities();
    if c.software {
        eprintln!(
            "SKIP gpu_cull: {} is a software adapter; run on a hardware adapter",
            b.adapter_summary()
        );
        return None;
    }
    if !c.gpu_cull() {
        eprintln!(
            "SKIP gpu_cull: {} lacks compute or indirect execution; the CPU path runs",
            b.adapter_summary()
        );
        return None;
    }
    Some(b)
}

const RADIUS: f64 = 6_371_000.0;
const OCCLUDER: f64 = RADIUS - 11_000.0;

/// The kernel never culls a cell the exact test keeps, and over-keeps only at the horizon edge.
#[test]
fn gpu_cull_keeps_every_cell_the_exact_cpu_test_keeps() {
    let Some(mut b) = backend_or_skip(64, 64) else {
        return;
    };
    let hex = HexSphere::new(16).expect("hex");
    let range = HeightRange {
        min: -400.0,
        max: 9000.0,
    };
    let mut rng = Rng(0x1602_F640);
    let (mut total, mut truth_kept, mut gpu_kept, mut false_culls) = (0usize, 0usize, 0usize, 0);
    // Eyes from 20 m to 12000 km, looking at a point near the surface below (so the frustum
    // matters), plus one view without a frustum.
    for (alt, frustum) in [
        (20.0, true),
        (800.0, true),
        (6_000.0, true),
        (80_000.0, true),
        (900_000.0, true),
        (12_000_000.0, true),
        (3_000.0, false),
    ] {
        let eye_dir = rng.dir();
        let eye = eye_dir * (RADIUS + alt);
        let cam = planetary_terrain::PlanetaryCamera::new(
            eye,
            planetary_terrain::CameraParams::default(),
        );
        let mut view = View::new(eye, 1080, planetary_terrain::TAN_HALF_FOV_Y).expect("view");
        // Any orientation gives a valid frustum; use a random one.
        let look = rng.dir();
        if frustum && let Some(mut cam) = cam {
            let q = DQuat::from_axis_angle(rng.dir(), rng.unit() * std::f64::consts::TAU);
            cam.set_pose(eye, q);
            view = view.with_frustum(cam.frustum_planes(16.0 / 9.0, 1.0));
        }
        let mut cells = Vec::new();
        for level in [2u8, 5, 8, 11, 14] {
            for _ in 0..300 {
                // Directions concentrated around the eye and its look target and everywhere.
                let d = match rng.next() % 3 {
                    0 => (eye_dir + rng.dir() * 0.2 * rng.unit()).normalize(),
                    1 => (look * 0.3 + eye_dir + rng.dir() * 0.4 * rng.unit()).normalize(),
                    _ => rng.dir(),
                };
                cells.push(hex.locate(d, level));
            }
        }
        let bounds: Vec<CullBound> = cells
            .iter()
            .map(|c| cull_bound_of(RADIUS, &hex.footprint(*c), range))
            .collect();
        let frame: CullFrame = cull_frame_of(&view, OCCLUDER);
        let run = b.run_cull_kernel(&frame, &bounds).expect("kernel");
        for (i, c) in cells.iter().enumerate() {
            let fp = hex.footprint(*c);
            let truth = horizon_visible(RADIUS, view.eye, &fp, range, OCCLUDER)
                && (eye_in_cone(view.eye, &fp)
                    || frustum_visible(&view, &cell_bound(RADIUS, &fp, range)));
            total += 1;
            truth_kept += usize::from(truth);
            gpu_kept += usize::from(run.visible[i]);
            if truth && !run.visible[i] {
                false_culls += 1;
            }
        }
    }
    println!(
        "{total} cells: exact CPU test kept {truth_kept}, GPU kept {gpu_kept} ({} extra at the edges), {false_culls} wrongly culled",
        gpu_kept - truth_kept.min(gpu_kept)
    );
    assert_eq!(
        false_culls, 0,
        "the kernel culled cells the exact test keeps"
    );
    // Extras are cells inside the slack of the horizon or inside the f32 padding of a plane.
    assert!(
        gpu_kept <= truth_kept + total / 50,
        "too many extra cells kept: {gpu_kept} vs {truth_kept}"
    );
}

fn run_descent(
    gpu_cull: bool,
    size: (u32, u32),
    capture: &[u64],
) -> Option<(Vec<Vec<u8>>, u32, u32)> {
    let backend = backend_or_skip(size.0, size.1)?;
    let mut s = AppSettings::default();
    assert!(s.set_generator(3));
    s.terrain.settle_each_frame = true;
    s.terrain.gpu_cull = gpu_cull;
    s.viewport_width = size.0;
    s.viewport_height = size.1;
    s.script = Some(DescentScript::fast_free_flight(s.terrain.terrain.radius));
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    let mut app = PlanetaryApp::new(s).expect("app");
    rt.setup(&mut app).expect("setup");
    let mut images = Vec::new();
    let (mut max_total, mut max_visible) = (0u32, 0u32);
    let last = *capture.last().expect("capture list");
    for f in 0..=last {
        rt.frame(&mut app, 0.05).expect("frame");
        if capture.contains(&f) {
            images.push(rt.backend().read_offscreen_rgba8().expect("readback"));
        }
        let t = rt.backend_mut().timings();
        if t.cull_total > max_total {
            max_total = t.cull_total;
            max_visible = t.cull_visible;
        }
    }
    app.shutdown();
    Some((images, max_total, max_visible))
}

fn write_png(path: &Path, rgba: &[u8], w: u32, h: u32) {
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    writer.write_image_data(rgba).expect("png data");
}

/// A descent rendered with GPU culling is the same picture as with the CPU test.
#[test]
fn gpu_cull_render_matches_the_cpu_render() {
    let size = (640u32, 360u32);
    let capture = [3u64, 15, 30, 60, 100, 160];
    let Some((cpu, cpu_total, _)) = run_descent(false, size, &capture) else {
        return;
    };
    let (gpu, total, visible) = run_descent(true, size, &capture).expect("gpu run");
    assert_eq!(cpu_total, 0, "the CPU run must not use the kernel");
    assert!(
        total > 0,
        "the GPU run never ran the kernel (no cull statistics read back)"
    );
    let dump = std::env::var("ARC_DUMP_DIR").ok().map(PathBuf::from);
    if let Some(d) = &dump {
        std::fs::create_dir_all(d).expect("dump dir");
    }
    let mut worst = 0usize;
    for (i, (a, b)) in cpu.iter().zip(&gpu).enumerate() {
        let mut diff = Vec::with_capacity(a.len());
        let mut count = 0usize;
        let mut maxd = 0u8;
        for (pa, pb) in a.chunks(4).zip(b.chunks(4)) {
            let d = (0..3).map(|k| pa[k].abs_diff(pb[k])).max().unwrap_or(0);
            if d > 0 {
                count += 1;
            }
            maxd = maxd.max(d);
            let v = d.saturating_mul(8);
            diff.extend_from_slice(&[v, v, v, 255]);
        }
        println!(
            "capture {} (frame {}): {count} differing pixels of {} (max channel diff {maxd})",
            i,
            capture[i],
            size.0 * size.1
        );
        worst = worst.max(count);
        if let Some(d) = &dump {
            write_png(&d.join(format!("cpu_{i}.png")), a, size.0, size.1);
            write_png(&d.join(format!("gpu_{i}.png")), b, size.0, size.1);
            write_png(&d.join(format!("diff_x8_{i}.png")), &diff, size.0, size.1);
        }
    }
    println!("GPU run: kernel saw up to {total} draws and kept {visible} of them");
    // The only differences allowed are cells kept at the horizon edge that the exact test drops;
    // they are behind the horizon or hidden by nearer terrain, so the picture is the same.
    assert!(
        worst * 1000 <= (size.0 * size.1) as usize,
        "{worst} pixels differ in the worst capture (limit 0.1 percent)"
    );
}
