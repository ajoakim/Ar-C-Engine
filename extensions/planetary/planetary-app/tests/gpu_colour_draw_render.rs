//! Phase 33 (DRAW-02, DRAW-04): a descent over the real Earth dataset (colour layer) on the cube
//! topology with `gpu_gen = colour` on the real backend. Ready colour tiles are written into the
//! land colour of the drawn meshes on the GPU; the picture is compared with the all-CPU picture
//! (the tile adds low-amplitude zero-mean detail, so the bound is on the mean colour shift and
//! on the share of strongly different pixels, not on equality) and the images are written to
//! `ARC_DUMP_DIR` for review. `ARC_SOFTWARE=1` runs it on the software adapter. Skips without the
//! local dataset; a paravirtual adapter or one without compute skips, or fails with
//! `ARC_REQUIRE_ADAPTER=1`.

use std::path::{Path, PathBuf};

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{Engine, EngineConfig, RenderBackend, Runtime};
use planetary_app::{AppSettings, DescentScript, PlanetaryApp, TopologyKind};
use planetary_core::DetailConfig;
use planetary_terrain::GpuGen;

fn dataset() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/earth/gebco-l5")
}

struct Out {
    images: Vec<Vec<u8>>,
    promoted: u64,
    skipped: u64,
    fallbacks: u64,
}

fn run(gpu: GpuGen, size: (u32, u32), capture: &[u64]) -> Option<Out> {
    let require = std::env::var("ARC_REQUIRE_ADAPTER").is_ok_and(|v| v == "1");
    let made = if std::env::var("ARC_SOFTWARE").is_ok_and(|v| v == "1") {
        WgpuBackend::new_offscreen_software(size.0, size.1)
    } else {
        WgpuBackend::new_offscreen(size.0, size.1)
    };
    let backend = match made {
        Ok(b) => b,
        Err(e) => {
            assert!(!require, "no adapter: {e}");
            eprintln!("SKIP gpu_colour_draw_render: no GPU adapter ({e})");
            return None;
        }
    };
    if backend
        .adapter_summary()
        .to_lowercase()
        .contains("paravirtual")
        || !backend.capabilities().compute
    {
        assert!(!require, "paravirtual adapter or no compute");
        eprintln!("SKIP gpu_colour_draw_render: paravirtual or no compute");
        return None;
    }
    let mut s = AppSettings {
        topology: TopologyKind::Cube,
        ..AppSettings::default()
    };
    s.terrain.settle_each_frame = true;
    s.terrain.gpu_gen = gpu;
    s.viewport_width = size.0;
    s.viewport_height = size.1;
    s.set_dataset(&dataset(), DetailConfig::default())
        .expect("dataset");
    s.script = Some(DescentScript::fast_free_flight(s.terrain.terrain.radius));
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    let mut app = PlanetaryApp::new(s).expect("app");
    rt.setup(&mut app).expect("setup");
    let mut images = Vec::new();
    for f in 0..=*capture.last().expect("capture list") {
        rt.frame(&mut app, 0.05).expect("frame");
        if capture.contains(&f) {
            images.push(rt.backend().read_offscreen_rgba8().expect("readback"));
        }
    }
    let g = app.report().gpu.clone();
    app.shutdown();
    Some(Out {
        images,
        promoted: g.colour_promoted,
        skipped: g.colour_skipped,
        fallbacks: g.fallbacks,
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

#[test]
fn gpu_colour_in_the_draw_path_looks_like_the_cpu_colour() {
    if !dataset().join("colour.idx").exists() {
        println!("SKIP gpu_colour_draw_render: no local dataset with a colour layer");
        return;
    }
    let size = (640u32, 360u32);
    let capture = [30u64, 60, 90, 120, 160, 200];
    let Some(cpu) = run(GpuGen::NONE, size, &capture) else {
        return;
    };
    let gpu_set = GpuGen {
        colour: true,
        ..GpuGen::NONE
    };
    let gpu = run(gpu_set, size, &capture).expect("gpu run");
    if gpu.promoted == 0 && std::env::var("ARC_GPU_CAPS").is_ok_and(|v| v == "none") {
        println!("SKIP gpu_colour_draw_render: ARC_GPU_CAPS=none (the CPU colours stayed)");
        return;
    }
    assert_eq!(cpu.promoted, 0);
    assert!(
        gpu.promoted > 0,
        "no colour tile reached a mesh (skipped {}, fallbacks {})",
        gpu.skipped,
        gpu.fallbacks
    );
    println!(
        "colour tiles promoted {}, skipped {}, fallbacks {}",
        gpu.promoted, gpu.skipped, gpu.fallbacks
    );
    let dump = std::env::var("ARC_DUMP_DIR").ok().map(PathBuf::from);
    if let Some(d) = &dump {
        std::fs::create_dir_all(d).expect("dump dir");
    }
    for (i, (a, b)) in cpu.images.iter().zip(&gpu.images).enumerate() {
        let (mut strong, mut sum_a, mut sum_b) = (0usize, [0f64; 3], [0f64; 3]);
        let mut diff = Vec::with_capacity(a.len());
        for (pa, pb) in a.chunks(4).zip(b.chunks(4)) {
            let d = (0..3).map(|k| pa[k].abs_diff(pb[k])).max().unwrap_or(0);
            if d > 24 {
                strong += 1;
            }
            for k in 0..3 {
                sum_a[k] += f64::from(pa[k]);
                sum_b[k] += f64::from(pb[k]);
            }
            let v = d.saturating_mul(8);
            diff.extend_from_slice(&[v, v, v, 255]);
        }
        let px = (size.0 * size.1) as f64;
        let shift = (0..3)
            .map(|k| ((sum_a[k] - sum_b[k]) / px).abs())
            .fold(0.0, f64::max);
        println!(
            "capture {i} (frame {}): {strong} pixels over 24 levels, mean colour shift {shift:.2}",
            capture[i]
        );
        if let Some(d) = &dump {
            write_png(&d.join(format!("colour_cpu_{i}.png")), a, size.0, size.1);
            write_png(&d.join(format!("colour_gpu_{i}.png")), b, size.0, size.1);
            write_png(
                &d.join(format!("colour_diff_x8_{i}.png")),
                &diff,
                size.0,
                size.1,
            );
        }
        assert!(shift < 6.0, "capture {i}: mean colour shift {shift:.2}");
        assert!(
            strong * 50 <= (size.0 * size.1) as usize,
            "capture {i}: {strong} pixels differ by more than 24 levels"
        );
    }
}
