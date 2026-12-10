//! Phase 32 (TER-02, TER-03, STRM-01): a descent on the cube topology with `gpu_gen = detail`
//! on the real backend. GPU positions and normals are scattered into the CPU meshes on the GPU
//! once their fences are ready; the picture must match the all-CPU picture within the kernel
//! tolerance, no blocking wait may happen on the render path, and some tiles must have been
//! promoted. Skips on software adapters (the HDR pipeline is not run there) and paravirtual
//! GPUs. With `ARC_DUMP_DIR` set the images are written for review.

use std::path::{Path, PathBuf};

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{Engine, EngineConfig, RenderBackend, Runtime};
use planetary_app::{AppSettings, DescentScript, PlanetaryApp, TopologyKind};
use planetary_core::{Archetype, PlanetProfile};
use planetary_terrain::GpuGen;

fn backend_or_skip(w: u32, h: u32) -> Option<WgpuBackend> {
    let b = match WgpuBackend::new_offscreen(w, h) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("SKIP gpu_stage_render: no GPU adapter ({e})");
            return None;
        }
    };
    let name = b.adapter_summary().to_lowercase();
    if b.capabilities().software || name.contains("paravirtual") {
        eprintln!(
            "SKIP gpu_stage_render: {} is a software or paravirtual adapter",
            b.adapter_summary()
        );
        return None;
    }
    if !b.capabilities().compute {
        eprintln!("SKIP gpu_stage_render: no compute; the CPU path runs");
        return None;
    }
    Some(b)
}

struct Out {
    images: Vec<Vec<u8>>,
    promoted: u64,
    cell_promoted: u64,
    cell_skipped: u64,
    fallbacks: u64,
    latencies: Vec<u32>,
    waits: u64,
}

fn run(world: Option<Archetype>, gpu: GpuGen, size: (u32, u32), capture: &[u64]) -> Option<Out> {
    let backend = backend_or_skip(size.0, size.1)?;
    let mut s = AppSettings::default();
    match world {
        None => assert!(s.set_generator(3)),
        Some(a) => s
            .set_generated(&PlanetProfile::from_seed(1, Some(a)))
            .expect("generated planet"),
    }
    s.topology = TopologyKind::Cube;
    s.terrain.settle_each_frame = true;
    s.terrain.gpu_gen = gpu;
    s.viewport_width = size.0;
    s.viewport_height = size.1;
    s.script = Some(DescentScript::fast_free_flight(s.terrain.terrain.radius));
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    let mut app = PlanetaryApp::new(s).expect("app");
    rt.setup(&mut app).expect("setup");
    let mut images = Vec::new();
    let last = *capture.last().expect("capture list");
    let mut waits = 0;
    for f in 0..=last {
        rt.frame(&mut app, 0.05).expect("frame");
        let t = rt.backend_mut().timings();
        waits = t.blocking_waits;
        if capture.contains(&f) {
            images.push(rt.backend().read_offscreen_rgba8().expect("readback"));
        }
    }
    let g = app.report().gpu.clone();
    let latencies = app.gpu_latencies();
    app.shutdown();
    Some(Out {
        images,
        promoted: g.promoted,
        cell_promoted: g.cell_promoted,
        cell_skipped: g.cell_skipped,
        fallbacks: g.fallbacks,
        latencies,
        waits,
    })
}

fn write_png(path: &Path, rgba: &[u8], w: u32, h: u32) {
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    writer.write_image_data(rgba).expect("png data");
}

fn compare(name: &str, world: Option<Archetype>) {
    let set = GpuGen {
        detail: true,
        ..GpuGen::NONE
    };
    compare_with(name, world, set, |o| o.promoted);
}

fn compare_with(name: &str, world: Option<Archetype>, gpu_set: GpuGen, promoted: fn(&Out) -> u64) {
    let size = (640u32, 360u32);
    let capture = [10u64, 40, 80, 120, 160, 200];
    let Some(cpu) = run(world, GpuGen::NONE, size, &capture) else {
        return;
    };
    let gpu = run(world, gpu_set, size, &capture).expect("gpu run");
    if promoted(&gpu) == 0
        && gpu.cell_skipped == 0
        && std::env::var("ARC_GPU_CAPS").is_ok_and(|v| v == "none")
    {
        println!(
            "SKIP gpu_stage_render {name}: ARC_GPU_CAPS=none (the CPU path ran, which is the point)"
        );
        return;
    }
    assert_eq!(cpu.promoted + cpu.cell_promoted, 0);
    assert!(
        promoted(&gpu) > 0 || (gpu_set.cell && gpu.cell_skipped > 0),
        "no tile was promoted (fallbacks {})",
        gpu.fallbacks
    );
    println!(
        "{name}: cell promoted {}, cell skipped {}",
        gpu.cell_promoted, gpu.cell_skipped
    );
    println!(
        "{name}: promoted {} tiles, fallbacks {}, latency frames min {:?} max {:?}",
        gpu.promoted,
        gpu.fallbacks,
        gpu.latencies.iter().min(),
        gpu.latencies.iter().max()
    );
    // The render path made no blocking wait beyond the tool readbacks of the test itself (one
    // per capture, counted before the capture's own readback in the next frame).
    assert!(
        gpu.waits <= capture.len() as u64 + 1,
        "{} blocking waits in the run",
        gpu.waits
    );
    let dump = std::env::var("ARC_DUMP_DIR").ok().map(PathBuf::from);
    if let Some(d) = &dump {
        std::fs::create_dir_all(d).expect("dump dir");
    }
    for (i, (a, b)) in cpu.images.iter().zip(&gpu.images).enumerate() {
        let (mut count, mut maxd) = (0usize, 0u8);
        let mut diff = Vec::with_capacity(a.len());
        for (pa, pb) in a.chunks(4).zip(b.chunks(4)) {
            let d = (0..3).map(|k| pa[k].abs_diff(pb[k])).max().unwrap_or(0);
            if d > 3 {
                count += 1;
            }
            maxd = maxd.max(d);
            let v = d.saturating_mul(16);
            diff.extend_from_slice(&[v, v, v, 255]);
        }
        println!(
            "{name} capture {i} (frame {}): {count} pixels over 3 levels, max channel diff {maxd}",
            capture[i]
        );
        if let Some(d) = &dump {
            write_png(&d.join(format!("{name}_cpu_{i}.png")), a, size.0, size.1);
            write_png(&d.join(format!("{name}_gpu_{i}.png")), b, size.0, size.1);
            write_png(
                &d.join(format!("{name}_diff_x16_{i}.png")),
                &diff,
                size.0,
                size.1,
            );
        }
        assert!(
            count * 2000 <= (size.0 * size.1) as usize,
            "capture {i}: {count} pixels differ by more than 3 levels (max {maxd})"
        );
    }
}

#[test]
fn gpu_detail_scatter_renders_like_the_cpu_meshes_earthlike() {
    compare("earthlike", None);
}

#[test]
fn gpu_detail_scatter_renders_like_the_cpu_meshes_rocky() {
    compare("rocky", Some(Archetype::RockyAirless));
}

#[test]
fn gpu_detail_scatter_renders_like_the_cpu_meshes_desert() {
    compare("desert", Some(Archetype::Desert));
}

#[test]
fn gpu_cell_renders_like_the_cpu_meshes_earthlike() {
    let set = GpuGen {
        cell: true,
        ..GpuGen::NONE
    };
    compare_with("cell_earthlike", None, set, |o| o.cell_promoted);
}

#[test]
fn gpu_detail_and_cell_render_like_the_cpu_meshes_earthlike() {
    let set = GpuGen {
        detail: true,
        cell: true,
        ..GpuGen::NONE
    };
    compare_with("detail_cell_earthlike", None, set, |o| {
        o.promoted.min(o.cell_promoted)
    });
}

#[test]
fn gpu_cell_skips_noise_surfaces_and_keeps_the_cpu_cells() {
    let set = GpuGen {
        cell: true,
        ..GpuGen::NONE
    };
    // Desert uv needs noise fields: every cell is counted as skipped and the picture is the CPU one.
    compare_with("cell_desert", Some(Archetype::Desert), set, |o| {
        o.cell_promoted
    });
}
