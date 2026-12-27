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
