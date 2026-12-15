//! Offscreen rendering of the village to pictures: the first adapter (hardware, else the software
//! one at the same size) renders frames and reads the last one back.

use std::path::Path;

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{Engine, EngineConfig, RenderBackend, Runtime, SdkError};

use crate::scene::{Options, Village};

/// A rendered frame.
pub struct Frame {
    /// RGBA8 pixels, row by row.
    pub rgba: Vec<u8>,
    /// Width and height.
    pub size: (u32, u32),
    /// Whether a software adapter drew it.
    pub software: bool,
}

/// Open the offscreen backend: hardware first, else software (`ARC_SOFTWARE=1` forces software).
///
/// # Errors
/// No adapter.
pub fn backend(size: (u32, u32)) -> Result<(WgpuBackend, bool), SdkError> {
    let hardware = if std::env::var("ARC_SOFTWARE").is_ok_and(|v| v == "1") {
        None
    } else {
        WgpuBackend::new_offscreen(size.0, size.1)
            .ok()
            .filter(|b| !b.capabilities().software)
    };
    if let Some(b) = hardware {
        return Ok((b, false));
    }
    let b = WgpuBackend::new_offscreen_software(size.0, size.1)
        .map_err(|e| SdkError::App(format!("no adapter: {e}")))?;
    Ok((b, true))
}

/// Run `frames` frames of a village with a fixed step and read the last picture.
///
/// # Errors
/// No adapter, a failed setup or frame.
pub fn render(opts: Options, frames: u32, step_s: f64) -> Result<(Village, Frame), SdkError> {
    let (backend, software) = backend(opts.size)?;
    let size = opts.size;
    let mut app = Village::new(opts);
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend)?;
    rt.setup(&mut app)?;
    for _ in 0..frames {
        rt.frame(&mut app, step_s)?;
    }
    let rgba = rt
        .backend()
        .read_offscreen_rgba8()
        .map_err(|e| SdkError::App(e.to_string()))?;
    Ok((
        app,
        Frame {
            rgba,
            size,
            software,
        },
    ))
}

/// Write a frame as PNG.
///
/// # Errors
/// The file cannot be written.
pub fn write_png(path: &Path, frame: &Frame) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), frame.size.0, frame.size.1);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .and_then(|mut w| w.write_image_data(&frame.rgba))
        .map_err(|e| e.to_string())
}
