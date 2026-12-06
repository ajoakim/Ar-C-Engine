//! The F3 overlay lists GPU time per render-graph pass name (Phase 22, GRAPH-06): renders the
//! real planetary app with HDR post and the overlay on, asserts the snapshot carries the graph pass
//! names and, with `ARC_OVERLAY_PNG_DIR` set, writes a legible 1280x720 PNG to look at. Skips
//! without a hardware adapter (the HDR chain crashes WARP) or without timestamp queries.
#![cfg(feature = "debug-overlay")]

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{Engine, EngineConfig, InputEvent, KeyCode, OverlayHost, Runtime};
use planetary_app::{AppSettings, PlanetaryApp};

const W: u32 = 1280;
const H: u32 = 720;
const DT: f64 = 1.0 / 60.0;

#[test]
fn overlay_shows_gpu_time_per_graph_pass() {
    let Ok(backend) = WgpuBackend::new_offscreen(W, H) else {
        println!("overlay_pass_times: no adapter, skipped");
        return;
    };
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
    let names: Vec<&str> = snap.pass_ms.iter().map(|(n, _)| n.as_str()).collect();
    println!("overlay_pass_times: {:?}", snap.pass_ms);
    if names.is_empty() {
        println!("overlay_pass_times: no timestamp queries on this adapter, skipped");
        return;
    }
    for want in ["scene", "sky", "composite"] {
        assert!(
            names.contains(&want),
            "overlay lacks pass {want}: {names:?}"
        );
    }
    if let Ok(dir) = std::env::var("ARC_OVERLAY_PNG_DIR") {
        let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
        std::fs::create_dir_all(&dir).expect("dir");
        let file = std::fs::File::create(std::path::Path::new(&dir).join("overlay_pass_times.png"))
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
}
