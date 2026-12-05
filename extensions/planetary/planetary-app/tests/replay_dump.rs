//! Offscreen replay frame dump (`--dump-frames`): replays a recorded flight path on the real GPU
//! into an offscreen target and saves PNGs. Ignored by default; driven by environment variables
//! (the example prints the exact command):
//!
//! - `ARC_REPLAY_PATH`: the recorded path file (required)
//! - `ARC_DUMP_DIR`: output directory (required)
//! - `ARC_DUMP_EVERY`: save every n-th frame (default 30; the last frame is always saved)
//! - `ARC_DUMP_SIZE`: `WxH` (default 960x540)
//! - `ARC_DUMP_NOSETTLE`: set to stream asynchronously (frames then depend on timing)
//! - `ARC_DUMP_RANGE`: `from,to` frame numbers: save only frames in that range (every n-th) and stop after `to`
//! - `ARC_REPLAY_RT`: ray-tracing mode as for `--rt` (`all,denoise`, ...); needs the `raytracing` feature and
//!   a ray-query adapter
//! - `ARC_REPLAY_CASTERS`: `1` keeps frustum culling on with ray tracing and sends off-screen shadow casters
//!   to the acceleration structure only (`--rt-casters`)
//! - `ARC_REPLAY_PACK`: dataset pack directory (the Earth planet); the recorded fixed sun is applied
//!
//! Workers are awaited every frame (`settle_each_frame`) so the images show the fully streamed
//! terrain and are repeatable; this is a visual-review tool, not a timing run. Without a GPU
//! adapter the test fails with the adapter error.

use std::path::Path;

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{Engine, EngineConfig, Runtime};
use planetary_app::flight_path::DEFAULT_REPLAY_STEP;
use planetary_app::{AppSettings, FlightPath, PlanetaryApp, Replay, TopologyKind};

fn write_png(path: &Path, rgba: &[u8], w: u32, h: u32) {
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    writer.write_image_data(rgba).expect("png data");
}

#[test]
#[ignore = "needs ARC_REPLAY_PATH and ARC_DUMP_DIR and a GPU adapter"]
fn replay_dump() {
    let file = std::env::var("ARC_REPLAY_PATH").expect("set ARC_REPLAY_PATH");
    let dir = std::path::PathBuf::from(std::env::var("ARC_DUMP_DIR").expect("set ARC_DUMP_DIR"));
    let every: u64 = std::env::var("ARC_DUMP_EVERY")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|v| *v > 0)
        .unwrap_or(30);
    let (w, h) = std::env::var("ARC_DUMP_SIZE")
        .ok()
        .and_then(|v| {
            let (a, b) = v.split_once('x')?;
            Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))
        })
        .unwrap_or((960, 540));
    let text = std::fs::read_to_string(&file).expect("read path file");
    let path = FlightPath::parse(&text).expect("parse path file");
    std::fs::create_dir_all(&dir).expect("create dump dir");

    let mut s = match path.header.topology {
        TopologyKind::Hex => AppSettings::default(),
        TopologyKind::Cube => AppSettings::cube_default(),
    };
    assert!(s.set_generator(path.header.generator));
    assert!(s.set_relief_scale(path.header.relief));
    if let Ok(pack) = std::env::var("ARC_REPLAY_PACK") {
        s.set_dataset(
            Path::new(&pack),
            planetary_core::DetailConfig::recommended(),
        )
        .expect("dataset pack");
    }
    if let planetary_app::flight_path::SunMode::Fixed(v) = path.header.sun {
        s.sun = planetary_app::SunSetting::Fixed(v);
    }
    s.post = std::env::var("ARC_REPLAY_POST").is_ok_and(|v| v != "0")
        || std::env::var("ARC_REPLAY_PACK").is_ok();
    // `ARC_DUMP_NOSETTLE=1` leaves streaming asynchronous so transition glitches can show.
    s.terrain.settle_each_frame = std::env::var_os("ARC_DUMP_NOSETTLE").is_none();
    s.viewport_width = w;
    s.viewport_height = h;
    let range = std::env::var("ARC_DUMP_RANGE").ok().and_then(|v| {
        let (a, b) = v.split_once(',')?;
        Some((a.trim().parse::<u64>().ok()?, b.trim().parse::<u64>().ok()?))
    });
    let want_rt = std::env::var("ARC_REPLAY_RT")
        .ok()
        .and_then(|m| engine_sdk::RayTracingSettings::from_mode(&m));
    s.ray_tracing = want_rt;
    s.rt_casters = std::env::var("ARC_REPLAY_CASTERS").is_ok_and(|v| v == "1");
    if want_rt.is_some() && !s.rt_casters {
        s.frustum_culling = false;
    }
    let frames = path.frame_count(DEFAULT_REPLAY_STEP);
    s.replay = Some(Replay {
        path,
        step: DEFAULT_REPLAY_STEP,
    });

    let backend = if want_rt.is_some() {
        WgpuBackend::new_offscreen_ray_tracing(w, h).expect("ray-tracing offscreen backend")
    } else {
        WgpuBackend::new_offscreen(w, h).expect("offscreen backend")
    };
    println!("replay_dump adapter: {}", backend.adapter_summary());
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    let mut app = PlanetaryApp::new(s).expect("app");
    rt.setup(&mut app).expect("setup");
    let mut saved = 0;
    for f in 0..frames {
        rt.frame(&mut app, DEFAULT_REPLAY_STEP).expect("frame");
        if range.is_some_and(|(_, to)| f > to) {
            break;
        }
        let in_range = range.is_none_or(|(from, to)| (from..=to).contains(&f));
        if in_range && (f % every == 0 || f + 1 == frames) {
            let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
            let out = dir.join(format!("frame_{f:05}.png"));
            write_png(&out, &rgba, w, h);
            saved += 1;
        }
    }
    app.shutdown();
    println!(
        "replay_dump: {saved} PNGs of {frames} frames in {}",
        dir.display()
    );
    assert!(saved > 0);
}
