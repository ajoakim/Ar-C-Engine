//! Offscreen render of the real planetary F1 settings menu (and the F3 overlay beside it), so the
//! layout can be looked at without a window. Set `ARC_SETTINGS_PNG_DIR` to also write the PNGs.
//! Skips with a printed line when no GPU adapter exists. The post-on render is skipped on a
//! software adapter (the HDR chain crashes WARP).
#![cfg(feature = "debug-overlay")]

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{Engine, EngineConfig, InputEvent, KeyCode, OverlayHost, Runtime};
use planetary_app::{AppSettings, PlanetaryApp};

const W: u32 = 1280;
const H: u32 = 720;
const DT: f64 = 1.0 / 60.0;

fn write_png(dir: &str, name: &str, rgba: &[u8]) {
    std::fs::create_dir_all(dir).expect("png dir");
    let file = std::fs::File::create(std::path::Path::new(dir).join(name)).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), W, H);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().expect("png header");
    w.write_image_data(rgba).expect("png data");
}

fn key(k: KeyCode) -> InputEvent {
    InputEvent::KeyPressed {
        key: k,
        repeat: false,
    }
}

/// Renders 20 frames (egui fades windows in over ~5); `None` when no adapter. Second value: the adapter is a software one.
fn render(post: bool, menu: bool, f3: bool) -> Option<(Vec<u8>, bool)> {
    let backend = match WgpuBackend::new_offscreen(W, H) {
        Ok(b) => b,
        Err(e) => {
            println!("settings_menu_png: no adapter, skipped ({e})");
            return None;
        }
    };
    let summary = backend.adapter_summary().to_lowercase();
    let software = ["warp", "basic render", "llvmpipe", "lavapipe", "software"]
        .iter()
        .any(|s| summary.contains(s));
    println!("settings_menu_png adapter: {summary} (software: {software})");
    if post && software {
        println!("settings_menu_png: post-on render skipped on a software adapter");
        return None;
    }
    let mut s = AppSettings {
        post,
        viewport_width: W,
        viewport_height: H,
        ..AppSettings::default()
    };
    s.terrain.settle_each_frame = true;
    s.terrain.cells_per_edge = 8;
    s.terrain.lod.max_level = 6;
    let mut app = PlanetaryApp::new(s).expect("app");
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    if menu {
        rt.handle_input(&mut app, &key(KeyCode::F1));
    }
    if f3 {
        rt.handle_input(&mut app, &key(KeyCode::F3));
    }
    let mut host = OverlayHost::default();
    for _ in 0..20 {
        rt.frame_with(&mut app, DT, |b, a| host.stage(b, a, 1.0, DT))
            .expect("frame");
    }
    let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
    app.shutdown();
    Some((rgba, software))
}

fn differing_pixels(a: &[u8], b: &[u8]) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .filter(|(x, y)| x != y)
        .count()
}

#[test]
fn real_planetary_menu_renders() {
    let dir = std::env::var("ARC_SETTINGS_PNG_DIR").ok();
    let Some((closed, _)) = render(false, false, false) else {
        return;
    };
    let (open, _) = render(false, true, true).expect("second render");
    let diff = differing_pixels(&closed, &open);
    println!("settings_menu_png: {diff} pixels differ with the menu open");
    assert!(diff > 5_000, "menu not drawn: {diff}");
    if let Some(d) = &dir {
        write_png(d, "settings_menu_closed.png", &closed);
        write_png(d, "settings_menu.png", &open);
    }
    if let Some((post, _)) = render(true, true, true)
        && let Some(d) = &dir
    {
        write_png(d, "settings_menu_post.png", &post);
    }
}
