//! Offscreen renders for the demonstration scene tests: the first adapter (hardware, else the
//! software one at a smaller size), `ARC_SCENE_PNG_DIR` pictures, skip without an adapter unless
//! `ARC_REQUIRE_ADAPTER=1`.
#![allow(dead_code, clippy::result_large_err)]

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{App, Engine, EngineConfig, RenderBackend, Runtime};

/// A finished frame.
pub struct Shot {
    pub rgba: Vec<u8>,
    pub size: (u32, u32),
    pub software: bool,
}

impl Shot {
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.size.0 + x) * 4) as usize;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }

    /// Share of channels that differ from `other` by more than `tol`.
    pub fn diff_share(&self, other: &Shot, tol: u8) -> f64 {
        assert_eq!(self.size, other.size);
        let bad = self
            .rgba
            .iter()
            .zip(&other.rgba)
            .filter(|(a, b)| a.abs_diff(**b) > tol)
            .count();
        bad as f64 / self.rgba.len() as f64
    }
}

pub fn backend(
    test: &str,
    hard: (u32, u32),
    soft: (u32, u32),
) -> Option<(WgpuBackend, (u32, u32), bool)> {
    let hardware = if std::env::var("ARC_SOFTWARE").is_ok_and(|v| v == "1") {
        None
    } else {
        WgpuBackend::new_offscreen(hard.0, hard.1)
            .ok()
            .filter(|b| !b.capabilities().software)
    };
    if let Some(b) = hardware {
        return Some((b, hard, false));
    }
    let b = WgpuBackend::new_offscreen_software(soft.0, soft.1);
    if b.is_err() {
        assert!(
            std::env::var("ARC_REQUIRE_ADAPTER").as_deref() != Ok("1"),
            "{test}: no adapter"
        );
        println!("SKIP {test}: no adapter");
    }
    b.ok().map(|b| (b, soft, true))
}

pub fn write_png(name: &str, size: (u32, u32), rgba: &[u8]) {
    let Ok(dir) = std::env::var("ARC_SCENE_PNG_DIR") else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("dir");
    let file =
        std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}.png"))).expect("png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), size.0, size.1);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .expect("header")
        .write_image_data(rgba)
        .expect("data");
}

/// Set up `app`, run `frames` frames and read the picture. `make` gets the picture size.
pub fn render<A: App>(
    test: &str,
    name: &str,
    hard: (u32, u32),
    soft: (u32, u32),
    frames: u32,
    make: impl FnOnce((u32, u32)) -> A,
) -> Option<(A, Shot)> {
    let (backend, size, software) = backend(test, hard, soft)?;
    let mut app = make(size);
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    for _ in 0..frames {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
    }
    let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
    write_png(name, size, &rgba);
    Some((
        app,
        Shot {
            rgba,
            size,
            software,
        },
    ))
}
