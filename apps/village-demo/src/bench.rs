//! The village benchmark: fly the shipped tour on a real adapter and write the per-series
//! min / avg / p95 / max of every frame number the profiler collects (`village --bench <file>`).
//! The frames are recorded offscreen without vsync, so the GPU pass times are the real cost of
//! each frame and the sustained rate comes from the wall time of the whole run, finished by one
//! blocking readback outside the timed frames.

use std::path::Path;
use std::time::Instant;

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{Engine, EngineConfig, FrameProfiler, Runtime, SdkError};

use crate::headless;
use crate::scene::{Options, Village};

/// Frames recorded before the numbers count (pipeline builds, first readbacks, TAA history).
const WARMUP: u32 = 60;

/// Frames between two waits for the GPU.
const SYNC_EVERY: u32 = 8;

/// The simulated step: one tour second is 60 frames.
const STEP_S: f64 = 1.0 / 60.0;

/// Fly the tour for `frames` frames and return the report text.
///
/// # Errors
/// No hardware adapter (unless `ARC_SOFTWARE=1`), or a setup or frame error.
pub fn run(mut opts: Options, frames: u32) -> Result<String, SdkError> {
    opts.tour.get_or_insert_with(crate::tour::default_tour);
    let size = opts.size;
    let (backend, software): (WgpuBackend, bool) = headless::backend(size)?;
    if software && std::env::var("ARC_SOFTWARE").is_err() {
        return Err(SdkError::App(
            "the benchmark needs a hardware adapter (set ARC_SOFTWARE=1 to time a software one)"
                .into(),
        ));
    }
    let device = backend.describe_device();
    let mut village = Village::new(opts);
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend)?;
    rt.setup(&mut village)?;
    let mut prof = FrameProfiler::new(frames as usize);
    // `ARC_BENCH_CSV=<file>`: one line per frame (tour second, wall ms, draw calls, GPU ms of the
    // newest readback and of the shadow cascades, the scene and the instanced draw), to find
    // where in the tour the slow frames are.
    let mut csv = String::from(
        "frame,tour_s,wall_ms,draws,gpu_total,cascades,local,scene,instance_draw,update,instances,submit,queue_submit,scene_encode,hdr_compile
",
    );
    let mut started = Instant::now();
    for i in 0..WARMUP + frames {
        if i == WARMUP {
            started = Instant::now();
        }
        let t = Instant::now();
        rt.frame(&mut village, STEP_S)?;
        let wall = t.elapsed().as_secs_f64() * 1.0e3;
        if i >= WARMUP {
            prof.record_frame(wall, &rt.scene().timings);
            if let Some(g) = rt.scene().timings.backend.gpu {
                let ms = |n: &str| {
                    g.passes
                        .as_slice()
                        .iter()
                        .find(|(k, _)| *k == n)
                        .map_or(0.0, |p| p.1)
                };
                let total: f64 = g.passes.as_slice().iter().map(|p| p.1).sum();
                csv.push_str(&format!(
                    "{},{:.2},{wall:.2},{},{total:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2}
",
                    i - WARMUP,
                    f64::from(i - WARMUP) * STEP_S,
                    rt.scene().timings.backend.draw_calls,
                    ms("shadow-cascades"),
                    ms("local-shadows"),
                    ms("scene"),
                    ms("instance-draw"),
                    rt.scene().timings.update_ms,
                    rt.scene().timings.instances_ms,
                    rt.scene().timings.submit_ms,
                    rt.scene().timings.backend.queue_submit_ms,
                    rt.scene().timings.backend.scene_encode_ms,
                    rt.scene().timings.backend.hdr_compile_ms
                ));
            }
        }
        if i % SYNC_EVERY == SYNC_EVERY - 1 {
            // Bound the queue (a GPU slower than the recording would otherwise run out of memory);
            // the wait is counted in the sustained time, not in a frame's record time.
            rt.backend()
                .read_offscreen_rgba8()
                .map_err(|e| SdkError::App(e.to_string()))?;
        }
    }
    let queued = started.elapsed().as_secs_f64();
    if let Ok(path) = std::env::var("ARC_BENCH_CSV") {
        std::fs::write(&path, &csv).map_err(|e| SdkError::App(format!("{path}: {e}")))?;
    }
    rt.backend()
        .read_offscreen_rgba8()
        .map_err(|e| SdkError::App(e.to_string()))?;
    let total = started.elapsed().as_secs_f64();
    let scene_line = {
        let s = rt.scene();
        let mut top: Vec<(u64, usize, u32)> = s
            .instances
            .iter()
            .map(|b| {
                let tris = b.mesh.index.map_or(0, |i| i.count) / 3;
                (u64::from(tris) * b.items.len() as u64, b.items.len(), tris)
            })
            .collect();
        top.sort_unstable_by(|a, b| b.cmp(a));
        let total: u64 = top.iter().map(|t| t.0).sum();
        let worst: Vec<String> = top
            .iter()
            .take(8)
            .map(|(t, n, per)| format!("{n} x {per} = {t}"))
            .collect();
        let mut items: Vec<u32> = s
            .items
            .iter()
            .map(|i| i.mesh.index.map_or(i.mesh.vertex_count, |x| x.count) / 3)
            .collect();
        items.sort_unstable_by(|a, b| b.cmp(a));
        let item_total: u64 = items.iter().map(|t| u64::from(*t)).sum();
        let item_top: Vec<String> = items.iter().take(8).map(u32::to_string).collect();
        let items_line = format!(
            "item triangles {item_total} (largest: {}); ",
            item_top.join(", ")
        );
        format!(
            "{items_line}scene at the end: {} items, {} instance buckets, {} instances, {total} instance              triangles (largest: {})
",
            s.items.len(),
            top.len(),
            top.iter().map(|t| t.1).sum::<usize>(),
            worst.join("; ")
        )
    };
    let setup: Vec<String> = village
        .setup_ms
        .iter()
        .map(|(n, ms)| format!("{n} {ms:.0} ms"))
        .collect();
    let sustained_ms = total * 1.0e3 / f64::from(frames);
    Ok(format!(
        "village benchmark: {frames} frames of the tour at {}x{} on {device}\n\
         record time {:.1} ms/frame, sustained (including the GPU finishing) {sustained_ms:.2} ms/frame = {:.1} fps\n\
         setup (cumulative, except the bake): {}\n\
         {scene_line}units: ms except draw calls, triangles, uploads, upload KiB and instances; \
         `gpu` rows are timestamp-query times of the pass, `cpu` rows are recording times\n\n{}",
        size.0,
        size.1,
        queued * 1.0e3 / f64::from(frames),
        1000.0 / sustained_ms,
        setup.join(", "),
        prof.text()
    ))
}

/// Write the report to `path`.
///
/// # Errors
/// The benchmark fails or the file does not write.
pub fn run_to(opts: Options, frames: u32, path: &Path) -> Result<String, SdkError> {
    let text = run(opts, frames)?;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| SdkError::App(e.to_string()))?;
    }
    std::fs::write(path, &text).map_err(|e| SdkError::App(format!("{}: {e}", path.display())))?;
    Ok(text)
}

/// What a walk measured: the frame times of the CPU recording and of the GPU separately, and the
/// slowest frames with where on the path they were.
pub struct WalkReport {
    /// Wall time of `Runtime::frame` per frame (the CPU recording, including any wait the queue
    /// forces), in milliseconds.
    pub cpu: crate::qa::Stats,
    /// GPU time of the frame (timestamp queries, summed over the passes), milliseconds; empty
    /// without timestamp queries.
    pub gpu: crate::qa::Stats,
    /// The larger of the two per frame, which is what a pipelined renderer's frame takes.
    pub frame: crate::qa::Stats,
    /// Bytes uploaded to the GPU per frame, in KiB (`max` is the worst burst).
    pub upload_kib: crate::qa::Stats,
    /// The report text.
    pub text: String,
}

/// Walk a path (`Tour` file, usually `assets/walk.ron`) offscreen on a hardware adapter
/// (`ARC_SOFTWARE=1` allows a software one) for `frames` frames (the whole path when `None`), one
/// 60th of a second per frame, and report avg / p95 / p99 / max of the CPU and GPU frame times,
/// the frames over 1.5 times `budget_ms`, and the slowest frames with their place on the path.
/// `ARC_WALK_CSV=<file>` writes one line per frame.
///
/// # Errors
/// No hardware adapter, or a setup or frame error.
pub fn walk(
    mut opts: Options,
    path: &Path,
    frames: Option<u32>,
    budget_ms: f64,
) -> Result<WalkReport, SdkError> {
    use crate::qa::Stats;
    let tour = crate::tour::Tour::load(path).map_err(SdkError::App)?;
    let frames = frames.unwrap_or_else(|| (tour.duration() * 60.0).ceil() as u32);
    opts.tour = Some(path.to_path_buf());
    let (backend, software) = headless::backend(opts.size)?;
    if software && std::env::var("ARC_SOFTWARE").is_err() {
        return Err(SdkError::App(
            "the walk needs a hardware adapter (set ARC_SOFTWARE=1 to time a software one)".into(),
        ));
    }
    let device = backend.describe_device();
    let mut village = Village::new(opts);
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend)?;
    rt.setup(&mut village)?;
    // (frame, cpu ms, gpu ms, draws, uploads, upload KiB)
    let mut rows: Vec<(u32, f64, f64, u32, u32, f64)> = Vec::new();
    let mut csv = String::from(
        "frame,t,cpu_ms,gpu_ms,draws,uploads,upload_kib,x,z,hdr_compile_ms,queue_submit_ms,instances_ms,update_ms\n",
    );
    for i in 0..WARMUP + frames {
        let t = Instant::now();
        rt.frame(&mut village, STEP_S)?;
        let cpu = t.elapsed().as_secs_f64() * 1.0e3;
        if i >= WARMUP {
            let b = &rt.scene().timings.backend;
            let gpu = b
                .gpu
                .map_or(0.0, |g| g.passes.as_slice().iter().map(|p| p.1).sum());
            let e = rt.scene().camera.position.local();
            let f = i - WARMUP;
            rows.push((
                f,
                cpu,
                gpu,
                b.draw_calls,
                b.uploads,
                b.upload_bytes as f64 / 1024.0,
            ));
            csv.push_str(&format!(
                "{f},{:.2},{cpu:.2},{gpu:.2},{},{},{:.1},{:.1},{:.1},{:.2},{:.2},{:.2},{:.2}\n",
                f64::from(f) * STEP_S,
                b.draw_calls,
                b.uploads,
                b.upload_bytes as f64 / 1024.0,
                e.x,
                e.z,
                b.hdr_compile_ms,
                b.queue_submit_ms,
                rt.scene().timings.instances_ms,
                rt.scene().timings.update_ms
            ));
        }
        if i % SYNC_EVERY == SYNC_EVERY - 1 {
            rt.backend()
                .read_offscreen_rgba8()
                .map_err(|e| SdkError::App(e.to_string()))?;
        }
    }
    if let Ok(p) = std::env::var("ARC_WALK_CSV") {
        std::fs::write(&p, &csv).map_err(|e| SdkError::App(format!("{p}: {e}")))?;
    }
    let cpu: Vec<f64> = rows.iter().map(|r| r.1).collect();
    let gpu: Vec<f64> = rows.iter().map(|r| r.2).filter(|g| *g > 0.0).collect();
    let both: Vec<f64> = rows.iter().map(|r| r.1.max(r.2)).collect();
    let kib: Vec<f64> = rows.iter().map(|r| r.5).collect();
    let upload_s = Stats::of(&kib, budget_ms);
    let (cpu_s, gpu_s, frame_s) = (
        Stats::of(&cpu, budget_ms),
        Stats::of(&gpu, budget_ms),
        Stats::of(&both, budget_ms),
    );
    let mut worst = rows.clone();
    worst.sort_by(|a, b| b.1.max(b.2).total_cmp(&a.1.max(a.2)));
    let worst: Vec<String> = worst
        .iter()
        .take(6)
        .map(|r| {
            format!(
                "frame {} (t {:.1} s): cpu {:.1} gpu {:.1} ms, {} draws, {} uploads {:.0} KiB",
                r.0,
                f64::from(r.0) * STEP_S,
                r.1,
                r.2,
                r.3,
                r.4,
                r.5
            )
        })
        .collect();
    let up_avg = rows.iter().map(|r| f64::from(r.4)).sum::<f64>() / rows.len().max(1) as f64;
    let kib_avg = rows.iter().map(|r| r.5).sum::<f64>() / rows.len().max(1) as f64;
    let text = format!(
        "village walk: {frames} frames of {} at {}x{} on {device}, budget {budget_ms:.1} ms\n\
         cpu   {cpu_s}\ngpu   {gpu_s}\nframe {frame_s}\n\
         uploads per frame: avg {up_avg:.1} calls, {kib_avg:.0} KiB, p99 {:.0}, max {:.0} KiB\n\
         slowest:\n  {}\n",
        path.display(),
        village.opts.size.0,
        village.opts.size.1,
        upload_s.p99,
        upload_s.max,
        worst.join("\n  ")
    );
    Ok(WalkReport {
        cpu: cpu_s,
        gpu: gpu_s,
        frame: frame_s,
        upload_kib: upload_s,
        text,
    })
}
