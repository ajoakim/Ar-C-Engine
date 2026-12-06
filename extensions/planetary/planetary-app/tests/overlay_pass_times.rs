//! The F3 overlay lists GPU time per render-graph pass name (Phase 22, GRAPH-06): renders the
//! real planetary app with HDR post and the overlay on, asserts the snapshot carries the graph pass
//! names and, with `ARC_OVERLAY_PNG_DIR` set, writes a legible 1280x720 PNG to look at. Skips
//! without a hardware adapter (the HDR chain crashes WARP). Phase 23 adds the capability lines,
//! the per-dispatch rows (`dispatch:cull`) and, on a device opened with no optional feature, the
//! CPU-timer rows with their notice.
#![cfg(feature = "debug-overlay")]

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{Engine, EngineConfig, InputEvent, KeyCode, OverlayHost, Runtime};
use planetary_app::{AppSettings, PlanetaryApp};

const W: u32 = 1280;
const H: u32 = 720;
const DT: f64 = 1.0 / 60.0;

/// Renders the overlay on `backend` and returns the snapshot; writes `<name>.png` to
/// `ARC_OVERLAY_PNG_DIR` when set.
fn run(backend: WgpuBackend, name: &str) -> Option<engine_sdk::DiagnosticsSnapshot> {
    if backend.adapter_summary().to_lowercase().contains("cpu") {
        println!("{name}: software adapter, skipped (the HDR chain crashes WARP)");
        return None;
    }
    let mut s = AppSettings {
        post: true,
        viewport_width: W,
        viewport_height: H,
        ..AppSettings::default()
    };
    s.terrain.settle_each_frame = true;
    s.terrain.cells_per_edge = 8;
    s.terrain.lod.max_level = 6;
    s.terrain.gpu_cull = true;
    let mut app = PlanetaryApp::new(s).expect("app");
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    rt.handle_input(
        &mut app,
        &InputEvent::KeyPressed {
            key: KeyCode::F3,
            repeat: false,
        },
    );
    let mut host = OverlayHost::default();
    // Timestamp readback lags a few frames; egui fades the window in over ~5.
    for _ in 0..40 {
        rt.frame_with(&mut app, DT, |b, a| host.stage(b, a, 1.0, DT))
            .expect("frame");
    }
    let snap = app.diagnostics_snapshot();
    println!("{name}: notes {:#?}", snap.notes);
    println!("{name}: {:?} {:?}", snap.pass_clock, snap.pass_ms);
    if let Ok(dir) = std::env::var("ARC_OVERLAY_PNG_DIR") {
        let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
        std::fs::create_dir_all(&dir).expect("dir");
        let file = std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}.png")))
            .expect("png");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), W, H);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .expect("header")
            .write_image_data(&rgba)
            .expect("data");
    }
    app.shutdown();
    Some(snap)
}

#[test]
fn overlay_shows_capabilities_and_gpu_time_per_pass_and_dispatch() {
    let Ok(backend) = WgpuBackend::new_offscreen(W, H) else {
        println!("overlay_pass_times: no adapter, skipped");
        return;
    };
    let Some(snap) = run(backend, "overlay_pass_times") else {
        return;
    };
    assert!(
        snap.notes.iter().any(|n| n.starts_with("adapter:")),
        "{:?}",
        snap.notes
    );
    if snap.notes.iter().any(|n| n.starts_with("timing:")) {
        println!("overlay_pass_times: no timestamp queries on this adapter, CPU timers shown");
        return;
    }
    let names: Vec<&str> = snap.pass_ms.iter().map(|(n, _)| n.as_str()).collect();
    for want in [
        "scene",
        "sky",
        "composite",
        "cull",
        "dispatch:cull",
        "overlay",
    ] {
        assert!(names.contains(&want), "overlay lacks {want}: {names:?}");
    }
}

#[test]
fn overlay_falls_back_to_cpu_timers_with_a_notice_on_the_all_off_device() {
    let Ok(backend) = WgpuBackend::new_offscreen_no_optional(W, H) else {
        println!("overlay_cpu_timers: no adapter, skipped");
        return;
    };
    let Some(snap) = run(backend, "overlay_cpu_timers") else {
        return;
    };
    assert_eq!(snap.pass_clock, engine_sdk::PassClock::Cpu);
    assert!(
        snap.notes
            .iter()
            .any(|n| n.starts_with("timing: CPU timers"))
    );
    let names: Vec<&str> = snap.pass_ms.iter().map(|(n, _)| n.as_str()).collect();
    for want in ["scene", "sky", "composite"] {
        assert!(
            names.contains(&want),
            "overlay lacks CPU row {want}: {names:?}"
        );
    }
}
