//! Phase 32 (STRM-03, STRM-04, STRM-05): the scripted descent on the real backend at a 60 Hz
//! pace, for CPU only, GPU detail and GPU detail plus colour, cold (a fresh backend, pipelines
//! compile during the run) and warm (a second app on the same backend), on the cube topology;
//! and the hex topology, which has no GPU kernel. Prints hitch count (frames over twice the
//! median), work and latency numbers and the peak resident bytes. Ignored by default (hardware
//! and about two minutes); run with
//! `cargo test --release -p planetary-app --test gpu_stream_bench -- --ignored --nocapture`.

use std::time::{Duration, Instant};

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{Engine, EngineConfig, RenderBackend, Runtime};
use planetary_app::telemetry::{hitch_count, summarize};
use planetary_app::{AppSettings, DescentScript, PlanetaryApp, TopologyKind};
use planetary_terrain::GpuGen;

const FRAME: Duration = Duration::from_micros(16_667);
const FRAMES: usize = 520;

struct Row {
    work_ms: Vec<f64>,
    period_ms: Vec<f64>,
    promoted: u64,
    colour_tiles: u64,
    cells: u64,
    cell_skipped: u64,
    fallbacks: u64,
    peak: u64,
    latency_frames: Vec<u32>,
    detail_ms: f64,
    colour_ms: f64,
    waits: u64,
}

fn settings(topology: TopologyKind, gpu: GpuGen, dataset: bool) -> AppSettings {
    let mut s = match topology {
        TopologyKind::Hex => AppSettings::default(),
        TopologyKind::Cube => AppSettings::cube_default(),
    };
    assert!(s.set_generator(3));
    if dataset {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../target/earth/gebco-l6s");
        s.set_dataset(&dir, planetary_core::DetailConfig::default())
            .expect("dataset target/earth/gebco-l6s");
    }
    s.terrain.gpu_gen = gpu;
    s.terrain.workers = 4;
    s.viewport_width = 640;
    s.viewport_height = 360;
    s.script = Some(DescentScript::orbit_to_surface(s.terrain.terrain.radius));
    s
}

fn run(rt: &mut Runtime<WgpuBackend>, topology: TopologyKind, gpu: GpuGen, dataset: bool) -> Row {
    let mut app = PlanetaryApp::new(settings(topology, gpu, dataset)).expect("app");
    rt.setup(&mut app).expect("setup");
    let waits0 = rt.backend().timings_blocking_waits();
    let (mut work, mut period) = (Vec::new(), Vec::new());
    let (mut detail_ms, mut colour_ms) = (0.0f64, 0.0f64);
    for _ in 0..FRAMES {
        let t0 = Instant::now();
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
        work.push(t0.elapsed().as_secs_f64() * 1000.0);
        let k = rt.backend_mut().timings().kernels;
        detail_ms = detail_ms.max(k.ms("dispatch:terrain_detail"));
        colour_ms = colour_ms.max(k.ms("dispatch:gpu_colour"));
        let spent = t0.elapsed();
        if spent < FRAME {
            std::thread::sleep(FRAME - spent);
        }
        period.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    let g = app.report().gpu.clone();
    let latency_frames = app.gpu_latencies();
    app.shutdown();
    Row {
        work_ms: work,
        period_ms: period,
        promoted: g.promoted,
        colour_tiles: g.colour_tiles,
        cells: g.cell_promoted,
        cell_skipped: g.cell_skipped,
        fallbacks: g.fallbacks,
        peak: g.peak_resident_bytes,
        latency_frames,
        detail_ms,
        colour_ms,
        waits: rt.backend().timings_blocking_waits() - waits0,
    }
}

fn show(label: &str, r: &Row) {
    let w = summarize(&r.work_ms);
    let lat = if r.latency_frames.is_empty() {
        "n/a".to_string()
    } else {
        let n = r.latency_frames.len() as f64;
        let mean = r.latency_frames.iter().map(|&x| f64::from(x)).sum::<f64>() / n;
        format!(
            "{mean:.1} frames ({:.0} ms) max {}",
            mean * 16.667,
            r.latency_frames.iter().max().unwrap_or(&0)
        )
    };
    println!(
        "{label:<26} hitches paced {:>2} work {:>2}  work avg {:>6.2} p95 {:>6.2} max {:>7.2} ms  promoted {:>4} colour {:>4} cells {:>4} (skipped {:>4}) fallbacks {:>3}  peak resident {:>8} B  latency {lat}  kernel detail {:.3} ms colour {:.3} ms  waits {}",
        hitch_count(&r.period_ms),
        hitch_count(&r.work_ms),
        w.avg_ms,
        w.p95_ms,
        w.max_ms,
        r.promoted,
        r.colour_tiles,
        r.cells,
        r.cell_skipped,
        r.fallbacks,
        r.peak,
        r.detail_ms,
        r.colour_ms,
        r.waits
    );
}

#[test]
#[ignore = "hardware benchmark; see the module comment"]
fn descent_hitches_and_latency() {
    let first = WgpuBackend::new_offscreen(640, 360);
    let Ok(first) = first else {
        println!("SKIP gpu_stream_bench: no adapter");
        return;
    };
    let name = first.adapter_summary();
    if first.capabilities().software || name.to_lowercase().contains("paravirtual") {
        println!("SKIP gpu_stream_bench: software or paravirtual adapter");
        return;
    }
    drop(first);
    println!("adapter {name}");
    // Rows come from GPU_BENCH_ROWS ("cube:cpu,dataset:all"; topology cube|hex, optional dataset
    // prefix, gen = --gpu-gen list or cpu) so one row runs per process and the driver can read
    // process CPU time and peak working set (the worker thread time is not otherwise reported).
    let rows = std::env::var("GPU_BENCH_ROWS").unwrap_or_else(|_| {
        "cube:cpu,cube:detail,cube:detail+colour,cube:cell,cube:all,hex:detail".into()
    });
    for spec in rows.split(',') {
        let (topo_s, gen_s) = spec.split_once(':').expect("row topo:gen");
        let (topo, dataset) = match topo_s {
            "cube" => (TopologyKind::Cube, false),
            "hex" => (TopologyKind::Hex, false),
            "dataset" => (TopologyKind::Cube, true),
            "dataset-hex" => (TopologyKind::Hex, true),
            other => panic!("topology {other}"),
        };
        let gpu = if gen_s == "cpu" {
            GpuGen::NONE
        } else {
            GpuGen::parse(&gen_s.replace('+', ",")).expect("gen list")
        };
        let backend = WgpuBackend::new_offscreen(640, 360).expect("backend");
        let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("rt");
        let cold = run(&mut rt, topo, gpu, dataset);
        show(&format!("{spec} (cold)"), &cold);
        if std::env::var("GPU_BENCH_COLD_ONLY").is_err() {
            let warm = run(&mut rt, topo, gpu, dataset);
            show(&format!("{spec} (warm)"), &warm);
        }
    }
}
