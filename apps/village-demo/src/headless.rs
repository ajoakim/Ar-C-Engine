//! Offscreen rendering of the village to pictures: the first adapter (hardware, else the software
//! one at the same size) renders frames and reads the last one back.

use std::path::Path;

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{
    App, AppControl, Engine, EngineConfig, RenderBackend, Resources, Runtime, SceneState, SdkError,
};

use crate::scene::{Options, Village};

/// A rendered frame.
pub struct Frame {
    /// RGBA8 pixels, row by row.
    pub rgba: Vec<u8>,
    /// Width and height.
    pub size: (u32, u32),
    /// Whether a software adapter drew it.
    pub software: bool,
    /// The device that drew it (adapter, driver, features, accumulator formats).
    pub device: String,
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
    render_with(opts, frames, step_s, |_| {})
}

/// The village with a change of the scene after every update (a diagnostic switches one stage
/// off, or reverses the instances, and compares).
struct Tweaked<F: FnMut(&mut SceneState)> {
    village: Village,
    tweak: F,
}

impl<F: FnMut(&mut SceneState)> App for Tweaked<F> {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        self.village.setup(res, scene)?;
        (self.tweak)(scene);
        Ok(())
    }

    fn update(&mut self, dt: f64, scene: &mut SceneState) -> AppControl {
        let control = self.village.update(dt, scene);
        (self.tweak)(scene);
        control
    }
}

/// Like `render`, with `tweak` run on the scene after the setup and after every update.
///
/// # Errors
/// No adapter, a failed setup or frame.
pub fn render_with(
    opts: Options,
    frames: u32,
    step_s: f64,
    tweak: impl FnMut(&mut SceneState),
) -> Result<(Village, Frame), SdkError> {
    let (backend, software) = backend(opts.size)?;
    render_on(backend, software, opts, frames, step_s, tweak)
}

/// Like `render_with`, on a backend the caller opened (for example one without optional device
/// features).
///
/// # Errors
/// A failed setup or frame.
pub fn render_on(
    backend: WgpuBackend,
    software: bool,
    opts: Options,
    frames: u32,
    step_s: f64,
    tweak: impl FnMut(&mut SceneState),
) -> Result<(Village, Frame), SdkError> {
    let size = opts.size;
    let mut app = Tweaked {
        village: Village::new(opts),
        tweak,
    };
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend)?;
    rt.setup(&mut app)?;
    for _ in 0..frames {
        rt.frame(&mut app, step_s)?;
    }
    let rgba = rt
        .backend()
        .read_offscreen_rgba8()
        .map_err(|e| SdkError::App(e.to_string()))?;
    let device = rt.backend().describe_device();
    Ok((
        app.village,
        Frame {
            rgba,
            size,
            software,
            device,
        },
    ))
}

/// Like `render`, but set up the way a window with a loading screen does (ADR-0157): the worker's
/// job first, then the slices one by one. The picture must be the one `render` makes.
///
/// # Errors
/// No adapter, a failed setup or frame.
pub fn render_staged(opts: Options, frames: u32, step_s: f64) -> Result<Frame, SdkError> {
    let size = opts.size;
    let (backend, software) = backend(size)?;
    let mut village = Village::new(opts);
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend)?;
    let job = village
        .load_cpu()
        .ok_or_else(|| SdkError::App("the village has no load job".into()))?;
    let mut loaded = Some(job(&engine_sdk::LoadProgress::default())?);
    for n in 0..village.setup_slices().len() as u32 {
        rt.setup_slice(&mut village, n, &mut loaded)?;
    }
    for _ in 0..frames {
        rt.frame(&mut village, step_s)?;
    }
    let rgba = rt
        .backend()
        .read_offscreen_rgba8()
        .map_err(|e| SdkError::App(e.to_string()))?;
    let device = rt.backend().describe_device();
    Ok(Frame {
        rgba,
        size,
        software,
        device,
    })
}

/// The loading screen at `fraction`, read back (what the window shows while the village loads).
///
/// # Errors
/// No adapter or a failed frame.
pub fn render_loading(size: (u32, u32), fraction: f32, stage: &str) -> Result<Frame, SdkError> {
    let (backend, software) = backend(size)?;
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend)?;
    engine_sdk::show_loading(&mut rt, fraction, stage)?;
    let rgba = rt
        .backend()
        .read_offscreen_rgba8()
        .map_err(|e| SdkError::App(e.to_string()))?;
    let device = rt.backend().describe_device();
    Ok(Frame {
        rgba,
        size,
        software,
        device,
    })
}

/// A named camera pose in the world.
#[derive(Debug, Clone)]
pub struct Pose {
    /// File stem of the picture.
    pub name: String,
    /// Eye.
    pub eye: engine_sdk::prelude::DVec3,
    /// Point looked at.
    pub target: engine_sdk::prelude::DVec3,
}

/// Render one frame per pose in a single session (one set-up for all of them): the camera is put
/// at each pose, `frames` frames settle the temporal filters, and the last is read back. Depth of
/// field is off, as in a flown window.
///
/// # Errors
/// No adapter, a failed setup or frame.
pub fn render_poses(
    mut opts: Options,
    poses: &[Pose],
    frames: u32,
    step_s: f64,
) -> Result<Vec<(String, Frame)>, SdkError> {
    use std::cell::Cell;
    use std::rc::Rc;
    opts.dof = 0.0;
    let size = opts.size;
    let (backend, software) = backend(size)?;
    let at = Rc::new(Cell::new(None));
    let cur = Rc::clone(&at);
    let mut app = Tweaked {
        village: Village::new(opts),
        tweak: move |scene: &mut SceneState| {
            if let Some((e, t)) = cur.get()
                && let Ok(p) = engine_sdk::prelude::WorldPos::new(scene.frames.root(), e)
            {
                scene.camera.position = p;
                scene.camera.orientation = crate::scene::look_at(e, t);
            }
        },
    };
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend)?;
    rt.setup(&mut app)?;
    let device = rt.backend().describe_device();
    let mut out = Vec::new();
    for p in poses {
        at.set(Some((p.eye, p.target)));
        for _ in 0..frames {
            rt.frame(&mut app, step_s)?;
        }
        let rgba = rt
            .backend()
            .read_offscreen_rgba8()
            .map_err(|e| SdkError::App(e.to_string()))?;
        out.push((
            p.name.clone(),
            Frame {
                rgba,
                size,
                software,
                device: device.clone(),
            },
        ));
    }
    Ok(out)
}

/// One differing pixel: position, left value, right value.
pub type Mismatch = ((u32, u32), [u8; 4], [u8; 4]);

/// How two frames of the same size differ (Phase 112).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    /// Channels (of RGBA, all pixels) that differ.
    pub channels: usize,
    /// Pixels with at least one differing channel.
    pub pixels: usize,
    /// All channels compared.
    pub total: usize,
    /// Largest absolute difference of one channel.
    pub max_delta: u8,
    /// Bounding box of the differing pixels, `(x0, y0, x1, y1)` inclusive.
    pub bbox: Option<(u32, u32, u32, u32)>,
    /// The first differing pixels in reading order: position, left value, right value.
    pub first: Vec<Mismatch>,
}

impl Diff {
    /// Whether the frames are the same bits.
    #[must_use]
    pub fn is_same(&self) -> bool {
        self.channels == 0
    }
}

impl std::fmt::Display for Diff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} of {} channels in {} pixels differ, max delta {}, box {:?}, first {:?}",
            self.channels, self.total, self.pixels, self.max_delta, self.bbox, self.first
        )
    }
}

/// Compare two frames of the same size.
#[must_use]
pub fn compare(a: &Frame, b: &Frame) -> Diff {
    let mut d = Diff {
        channels: 0,
        pixels: 0,
        total: a.rgba.len().min(b.rgba.len()),
        max_delta: 0,
        bbox: None,
        first: Vec::new(),
    };
    let w = a.size.0.max(1) as usize;
    for (i, (p, q)) in a
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.rgba.as_chunks::<4>().0)
        .enumerate()
    {
        let n = p.iter().zip(q).filter(|(x, y)| x != y).count();
        if n == 0 {
            continue;
        }
        let (x, y) = ((i % w) as u32, (i / w) as u32);
        d.channels += n;
        d.pixels += 1;
        d.max_delta = p
            .iter()
            .zip(q)
            .map(|(x, y)| x.abs_diff(*y))
            .fold(d.max_delta, u8::max);
        d.bbox = Some(d.bbox.map_or((x, y, x, y), |(x0, y0, x1, y1)| {
            (x0.min(x), y0.min(y), x1.max(x), y1.max(y))
        }));
        if d.first.len() < 8 {
            d.first
                .push(((x, y), [p[0], p[1], p[2], p[3]], [q[0], q[1], q[2], q[3]]));
        }
    }
    d
}

/// Write `name_a.png`, `name_b.png` and `name_diff.png` (the difference times 16, so one level
/// shows) into `dir`, for a CI artifact.
///
/// # Errors
/// A file cannot be written.
pub fn write_pair(dir: &Path, name: &str, a: &Frame, b: &Frame) -> Result<(), String> {
    write_png(&dir.join(format!("{name}_a.png")), a)?;
    write_png(&dir.join(format!("{name}_b.png")), b)?;
    let rgba = a
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.rgba.as_chunks::<4>().0)
        .flat_map(|(p, q)| {
            let e = |i: usize| p[i].abs_diff(q[i]).saturating_mul(16);
            [e(0), e(1), e(2), 255]
        })
        .collect();
    let diff = Frame {
        rgba,
        size: a.size,
        software: a.software,
        device: String::new(),
    };
    write_png(&dir.join(format!("{name}_diff.png")), &diff)
}

/// Where the repeat tests put the pictures of a mismatch: `ARC_SCENE_PNG_DIR`, else
/// `target/image-diff/village` (the directory CI uploads).
#[must_use]
pub fn artifact_dir() -> std::path::PathBuf {
    std::env::var("ARC_SCENE_PNG_DIR").map_or_else(
        |_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/image-diff/village"),
        std::path::PathBuf::from,
    )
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

/// Panic unless the two frames are the same bits; the message says how they differ, and both
/// pictures and their difference go to [`artifact_dir`] for the CI artifact.
///
/// # Panics
/// When the frames differ.
pub fn assert_same(a: &Frame, b: &Frame, what: &str) {
    let d = compare(a, b);
    if d.is_same() {
        return;
    }
    let saved = write_pair(&artifact_dir(), &format!("repeat_{what}"), a, b);
    panic!(
        "{what} repeats: {d}
device: {}
pictures: {saved:?} in {}",
        a.device,
        artifact_dir().display()
    );
}
