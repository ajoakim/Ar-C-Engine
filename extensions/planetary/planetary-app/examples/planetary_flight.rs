//! Planetary reference app: orbit-to-surface flight over streamed terrain, SDK only.
//!
//! Controls: WASD/arrows move (A/D strafe), E/Space up, Q/Ctrl down (along the camera up axis in
//! free mode), Z/X roll left/right, F toggles free-flight / planet-aligned, Shift boost, hold
//! right mouse button to look, Esc quits. Free-flight (full 6DOF, quaternion orientation, roll
//! about the view axis) is the default; F levels the horizon and switches to planet-aligned
//! flight (planet-up yaw, vertical thrust along planet up, pitch clamped near the surface).
//! The sun is the real one for a dataset planet: it and the moon stand where they do in the sky at the current UTC
//! time (`--sun utc`, advancing in real time; `--utc <ISO-8601>` and `--time-scale <x>` set the start and the speed).
//! `--sun follow` is the headlight sun (fixed 35 degree elevation, no day/night cycle) that follows the camera,
//! so the ground under the camera is always lit; scripted descents keep the fixed sun. `--descent`/`--ascent` scripted flights are always planet-aligned and ignore these keys. With `--features debug-overlay` (windowed), F3
//! toggles a read-only overlay: LOD histograms, streaming queue, memory and upload budgets,
//! frame and prepare times.
//!
//! Recommended: `cargo run --release -p planetary-app --example planetary_flight -- --descent --perf-log flight.csv`
//!
//! Usage: `planetary_flight [--topology <hex|cube>] [--generator <1|2|3>] [--relief <scale>] [--bathymetry-scale <scale>] [--debug-cells] [--headless <frames>] [--descent] [--ascent] [--frames <n>]
//! [--perf-log <file.csv>] [--record-path <file>] [--replay-path <file>] [--replay-step <s>] [--dump-frames <dir>] [--dump-every <n>] [--no-console] [--bench-descent] [--budget-ms <ms>] [--strict]`
//!
//! `--generator <1|2|3>` selects the terrain generator version (default: 3, demo_v3; 2 is demo_v2); any other
//! value is a usage error.
//!
//! `--relief <scale>` sets the relief exaggeration of generator v3 (default 1.0, the calibrated
//! Earth-like relief): it multiplies the ridge, hills and mountains amplitudes and nothing else,
//! so mountains read clearly at 2 or 3. A non-finite value or one outside 0.1..=8.0 is a usage
//! error; generators 1 and 2 ignore it. The startup line prints `relief scale`. Supported range
//! for the 8 ms descent gate: see the planetary-app README and ADR-0020.
//!
//! `--bathymetry-scale <scale>` (dataset planets only, default 1.0, range 0.1..=10.0) multiplies the
//! depth at which the ocean tint reaches full strength (6000 m at 1.0); colour only, water stays
//! flat and `--relief` keeps applying to land only.
//!
//! `--dataset <dir>` loads a baked dataset pack (`index.bin` and `tiles.pack`, written by
//! `planetary-bake`) and replaces the procedural terrain by it: real heights, flat water with a
//! depth tint, the same streaming and LOD path, both topologies. It cannot be combined with
//! `--generator`; `--relief` still applies to land. `--dataset-detail <metres>` sets the cap of the
//! invented zero-mean fine detail on mesh levels finer than the data (default 120 m, on; 0 is off).
//!
//! `--planet-seed <n>` / `--archetype <name>` start a generated planet (`rocky-airless` is the only
//! implemented archetype so far): the seed alone picks a weighted archetype, the archetype alone uses seed 1.
//! Radius, world seed and terrain come from the profile; both flags conflict with `--dataset` and
//! `--generator`. An airless planet has no atmosphere, haze or clouds (black sky with stars, sharp
//! terminator). Offscreen review images: see `docs/planet-review-routine.md`.
//!
//! `--topology` selects the planet: `hex` (default, icosahedral hexagonal cells, 16 cells per
//! cell edge) or `cube` (cube-sphere reference, 32 cells per edge); any other value is a usage
//! error. `--debug-cells` colours every cell by level and id so hexes visibly give way to their
//! parts while descending.
//!
//! `--present-mode <fifo|mailbox|immediate|auto>` selects the surface present mode (default
//! fifo; an unsupported mode falls back to fifo with a warning) and `--frame-latency <1|2|3>`
//! the maximum frames in flight (default 2); other values are usage errors. `--no-haze` turns
//! the altitude haze off and `--no-atmosphere` keeps the plain haze but drops the sun-tinted sky
//! and the limb ring (ADR-0019). `--no-post` turns the HDR chain off (plan 15-01: scene-referred Rgba16Float target, black space
//! with stars, bloom, ACES filmic tone mapping); `--exposure <ev>` sets its exposure in stops
//! (default -0.7); `--sun <follow|fixed:x,y,z|subsolar:lat,lon>` fixes the sun (`fixed` is the
//! direction towards the sun in world axes, `subsolar` the point where it stands overhead) so the
//! planet shows a day side, a terminator and a night side; `cycle[:minutes]` turns the planet once
//! per that many real minutes (default 24); `utc` is the real-time sky (ADR-0027), the default for
//! a dataset planet (`auto`; a procedural planet with the HDR chain gets a fixed sun, without it the
//! headlight `follow` sun). `--always-reselect` runs the LOD selection every frame instead of reusing a
//! selection that provably still holds (same result, only slower; for comparisons). The startup line prints the generator version, topology, sun elevation at the camera, the adapter, requested and active mode,
//! supported modes, latency and monitor refresh rate; the window title shows altitude, speed
//! and level.
//!
//! `--shadows` turns on cascaded sun shadows near the ground (default off; the app only feeds the
//! generic shadow settings, see ADR-0037) and `--shadow-altitude <m>` sets the altitude above the
//! surface at which they have faded out (default 5000, must be positive).
//!
//! `--diagnostics` turns on the per-frame churn counters (drawn cells appearing, disappearing,
//! flip-flopping, cull toggles, overlaps) in the perf log, the console line and `--out`.
//! `--retain-frames <n>` sets how many frames a split cell that is culled stays split (default 8,
//! 0 switches the retention off to compare).
//!
//! `--lookahead <seconds>` sets the longest horizon (default 3, 0 turns it off; off by default for
//! `--bench-descent` and `--headless`) of the velocity lookahead: the terrain also selects for the
//! camera pose predicted that far ahead (horizon from speed and acceleration) and requests the
//! cells only that pose needs at the lowest priority. `--upload-kb <kib>` caps the bytes uploaded
//! to the GPU per frame (default 384 for flights, 0 unlimited) so bursts of finished cells spread over frames.
//!
//! `--headless` runs on the null backend with `settle_each_frame` enabled so the smoke run
//! is deterministic (workers are awaited every frame); the windowed run never blocks.
//! `--frames <n>` exits after n frames; `--perf-log` writes one CSV row per frame;
//! `--bench-descent` runs the scripted descent headless at the production defaults and prints
//! per-altitude-band frame-time statistics with PASS/FAIL against `--budget-ms` (default 16.7).
//!
//! `--bench-stream` runs the windowed-realistic streaming harness headless: workers run freely
//! (no settle unless `--settle`), the script advances by a simulated 1/30 s per frame, and each
//! frame is paced by `--frame-ms` (default 33) of real time spent spinning so workers get the
//! time a window frame would give them. `--fast` uses the fast free-flight descent instead of
//! the scripted one. `--frames <n>` bounds the run (default descent frames plus 300 hover);
//! `--out` writes the per-frame CSV. Streaming caps adapt to the measured frame cost by default;
//! `--no-adaptive` keeps the fixed caps (ordering stays nearest-first). It prints lag at the camera, frames-to-detail and the
//! upload-versus-demand throughput ratio.
//!
//! `--record-path <file>` records the flown camera path (one sample per frame: sim time, position,
//! orientation, plus a header with the generator, relief, topology and sun) and writes it when the
//! flight ends (Esc, window close or `--frames`). It works for free flight and for `--descent` /
//! `--ascent`. `--replay-path <file>` replays that path deterministically: the camera follows the
//! recorded poses at a fixed sim step per frame (`--replay-step <seconds>`, default 1/30, never the
//! real frame time), windowed or with `--bench-stream` (workers paced by `--frame-ms`; frame count
//! defaults to the path length), and combines with `--perf-log`. The header supplies the default
//! `--generator`, `--relief` and `--topology`; an explicit flag overrides it with a printed
//! warning. A windowed replay advances one step per rendered frame, so it plays at step times
//! frames per second of sim speed; the camera sequence per frame is still identical on every run.
//!
//! `--dump-frames <dir>` (with `--dump-every <n>`, default 30) saves PNGs of replayed frames. The
//! SDK-only example cannot own an offscreen GPU target, so the dump runs as the ignored test
//! `replay_dump` (`ARC_REPLAY_PATH`, `ARC_DUMP_DIR`, `ARC_DUMP_EVERY`); passing `--dump-frames`
//! here prints that exact command and exits.
//!
//! Record: `cargo run --release -p planetary-app --example planetary_flight -- --generator 3 --record-path flight.path`
//! Replay: `cargo run --release -p planetary-app --example planetary_flight -- --replay-path flight.path --perf-log replay.csv`
//!
//! Use `cargo run --release -p planetary-app --example planetary_flight -- --descent` for
//! flights; debug builds are several times slower.
#![allow(clippy::result_large_err)]

use engine_sdk::{
    AppConfig, Engine, EngineConfig, FrameLatency, NullBackend, PresentConfig, Runtime, SdkError,
    WindowConfig, run_app,
};
use planetary_app::flight_path::DEFAULT_REPLAY_STEP;
use planetary_app::lookahead::LookaheadParams;
use planetary_app::stream_bench::{analyze, csv, report_text, run_stream};
use planetary_app::{
    ALTITUDE_BANDS, AppSettings, DescentScript, FlightPath, PlanetaryApp, Replay, TopologyKind,
    WallClock, band_of, spin_for_ms, summarize,
};

/// Default `--upload-kb` of a flight: about six cells of the default hex planet.
const DEFAULT_UPLOAD_KB: u64 = 384;

const USAGE: &str = "usage: planetary_flight [--topology <hex|cube>] [--debug-cells] [--headless <frames>] [--descent] [--ascent] [--frames <n>] [--perf-log <file.csv>] [--record-path <file>] [--replay-path <file>] [--replay-step <s>] [--dump-frames <dir>] [--dump-every <n>] [--no-console] [--bench-descent] [--budget-ms <ms>] [--strict] [--bench-stream] [--fast] [--settle] [--no-adaptive] [--frame-ms <ms>] [--out <file.csv>] [--diagnostics] [--retain-frames <n>] [--present-mode <fifo|mailbox|immediate|auto>] [--frame-latency <1|2|3>] [--no-haze] [--no-atmosphere] [--always-reselect] [--generator <1|2|3>] [--relief <scale>] [--bathymetry-scale <scale>] [--lookahead <seconds>] [--upload-kb <kib>] [--workers <n>] [--dataset <dir>] [--dataset-detail <metres>] [--planet-seed <n>] [--archetype <rocky-airless|desert|ice>] [--target <lat,lon>] [--no-post] [--no-clouds] [--cloud-quality <low|medium|high>] [--cloud-map <file.pgm>] [--exposure <ev>] [--no-auto-exposure] [--sun-glare <scale>] [--sun-size <scale>] [--sun-streaks] [--gpu-cull] [--gpu-gen <decode,detail,colour,cell|all|none>] [--gpu-batch <tiles>] [--gpu-upload-kb <kib>] [--rt <shadows|ao|reflections|all>] [--rt-casters] [--no-orbit-detail] [--shadows] [--shadow-altitude <m>] [--sun <auto|utc|follow|fixed:x,y,z|subsolar:lat,lon|cycle[:minutes]>] [--utc <YYYY-MM-DDThh:mm:ssZ>] [--time-scale <x>]";

#[derive(Default, Clone, Copy)]
struct BandMax {
    nodes: u32,
    wanted: usize,
    drawn: usize,
    held: usize,
    pending: usize,
}

fn bench(
    mut settings: AppSettings,
    topology: TopologyKind,
    n: u64,
    budget: f64,
    strict: bool,
) -> Result<(), SdkError> {
    if settings.script.is_none() {
        settings.script = Some(DescentScript::orbit_to_surface(
            settings.terrain.terrain.radius,
        ));
    }
    let mut app = PlanetaryApp::with_clock(settings, Box::new(WallClock::new()))?;
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new())?;
    rt.setup(&mut app)?;
    let nb = ALTITUDE_BANDS.len();
    let mut times: Vec<Vec<f64>> = vec![Vec::new(); nb];
    let mut maxes = vec![BandMax::default(); nb];
    for _ in 0..n {
        rt.frame(&mut app, 1.0 / 60.0)?;
        if let Some(s) = app.telemetry().last() {
            let b = band_of(s.altitude_m);
            times[b].push(s.frame_ms);
            let m = &mut maxes[b];
            m.nodes = m.nodes.max(s.nodes_visited);
            m.wanted = m.wanted.max(s.wanted_leaves);
            m.drawn = m.drawn.max(s.drawn_leaves);
            m.held = m.held.max(s.held_meshes);
            m.pending = m.pending.max(s.pending);
        }
    }
    println!(
        "build: {}, topology: {}",
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        topology.name()
    );
    println!(
        "band | frames | avg ms | p95 ms | max ms | fps | stalls(>100 ms) | max nodes | max wanted | max drawn | max held | max pending"
    );
    let mut failed = Vec::new();
    for (i, (label, _, _)) in ALTITUDE_BANDS.iter().enumerate() {
        let t = &times[i];
        if t.is_empty() {
            println!("{label} | 0 | - | - | - | - | - | - | - | - | - | -");
            continue;
        }
        let s = summarize(t);
        let stalls = t.iter().filter(|&&x| x > 100.0).count();
        let m = maxes[i];
        println!(
            "{label} | {} | {:.2} | {:.2} | {:.2} | {:.1} | {stalls} | {} | {} | {} | {} | {}",
            s.count,
            s.avg_ms,
            s.p95_ms,
            s.max_ms,
            s.fps,
            m.nodes,
            m.wanted,
            m.drawn,
            m.held,
            m.pending
        );
        if s.p95_ms > budget {
            failed.push(*label);
        }
    }
    println!("budget: p95 <= {budget} ms per band");
    let ok = failed.is_empty();
    if ok {
        println!("RESULT: PASS");
    } else {
        println!("RESULT: FAIL (bands: {})", failed.join(", "));
    }
    app.shutdown();
    rt.shutdown()?;
    if !ok && strict {
        return Err(SdkError::App("bench budget exceeded".into()));
    }
    Ok(())
}

struct StreamOpts {
    fast: bool,
    settle: bool,
    frame_ms: f64,
    out: Option<std::path::PathBuf>,
}

fn bench_stream(
    mut settings: AppSettings,
    topology: TopologyKind,
    frames: Option<u64>,
    o: &StreamOpts,
) -> Result<(), SdkError> {
    let replay = settings.replay.clone();
    let dt = replay.as_ref().map_or(1.0 / 30.0, |r| r.step);
    let r = settings.terrain.terrain.radius;
    let script = if o.fast {
        DescentScript::fast_free_flight(r)
    } else {
        DescentScript::orbit_to_surface(r)
    };
    if replay.is_none() {
        settings.script = Some(script);
    }
    settings.terrain.settle_each_frame = o.settle;
    settings.perf.exit_after_frames = None;
    settings.perf.console_summary = false;
    settings.perf.csv_path = None;
    let n = frames.unwrap_or_else(|| match &replay {
        Some(r) => r.path.frame_count(r.step),
        None => (script.descent_seconds / dt).ceil() as u64 + 300,
    });
    let pace_ms = o.frame_ms;
    let mut run = run_stream(settings, Box::new(WallClock::new()), n, dt, &mut |_| {
        spin_for_ms(pace_ms)
    })?;
    run.descent_frames = if replay.is_some() {
        n as usize
    } else {
        (script.descent_seconds / dt).ceil() as usize
    };
    let m = analyze(&run);
    println!(
        "build: {}, topology: {}",
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        topology.name()
    );
    let label = format!(
        "{} descent, {}, {} ms/frame paced, {} frames",
        if replay.is_some() {
            "replayed path"
        } else if o.fast {
            "fast free-flight"
        } else {
            "scripted"
        },
        if o.settle {
            "settle (control)"
        } else {
            "async workers"
        },
        o.frame_ms,
        n
    );
    print!("{}", report_text(&label, &m));
    if let Some(path) = &o.out {
        std::fs::write(path, csv(&run)).map_err(|e| SdkError::App(format!("write csv: {e}")))?;
    }
    Ok(())
}

/// Strictly parse the value of `--frame-latency` (1..=3); `None` otherwise.
/// Unit direction of latitude and longitude in degrees on the engine axes (polar axis +Y,
/// longitude 0 at +X, east towards -Z).
fn dir_of_lat_lon(lat_deg: f64, lon_deg: f64) -> engine_sdk::DVec3 {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    engine_sdk::DVec3::new(la.cos() * lo.cos(), la.sin(), -la.cos() * lo.sin())
}

fn parse_frame_latency(v: Option<String>) -> Option<FrameLatency> {
    FrameLatency::parse(&v?).ok()
}

/// Runtime controls line printed at startup.
const CONTROLS: &str = "Controls: WASD/arrows move (A/D strafe), E/Space up, Q/Ctrl down (along the camera up axis in free mode), Z/X roll left/right, F toggles free-flight / planet-aligned, Shift boost, right mouse look, Esc exit";

/// Current UTC time as Unix seconds: the start instant of the real-time sky (ADR-0027), read through the SDK. The planetary crates never read a clock; a clock before 1970 gives 0.
fn system_unix_seconds() -> f64 {
    engine_sdk::unix_time_seconds()
}

fn main() -> Result<(), SdkError> {
    let mut headless: Option<u32> = None;
    let mut descent = false;
    let mut ascent = false;
    let mut frames: Option<u64> = None;
    let mut perf_log: Option<std::path::PathBuf> = None;
    let mut console = true;
    let mut bench_descent = false;
    let mut budget = 16.7_f64;
    let mut strict = false;
    let mut bench_stream_flag = false;
    let mut adaptive = true;
    let mut topology = TopologyKind::Hex;
    let mut topology_set = false;
    let mut debug_cells = false;
    let mut generator: Option<u32> = None;
    let mut relief: Option<f64> = None;
    let mut bathymetry: Option<f64> = None;
    let mut dataset: Option<std::path::PathBuf> = None;
    let mut planet_seed: Option<u64> = None;
    let mut archetype: Option<String> = None;
    let mut dataset_detail: Option<f64> = None;
    let mut target: Option<(f64, f64)> = None;
    let mut present = PresentConfig::default();
    let mut haze = true;
    let mut atmosphere = true;
    let mut post = true;
    let mut clouds = true;
    let mut cloud_quality = engine_sdk::CloudQuality::Medium;
    let mut cloud_map: Option<std::path::PathBuf> = None;
    let mut exposure_ev = -0.7_f32;
    let mut ray_tracing: Option<engine_sdk::RayTracingSettings> = None;
    let mut rt_casters = false;
    let mut auto_exposure = true;
    let mut sun_glare = 1.0_f32;
    let mut sun_size = 1.0_f32;
    let mut sun_streaks = false;
    let mut orbit_detail = true;
    let mut shadows = false;
    let mut shadow_altitude = planetary_app::DEFAULT_SHADOW_ALTITUDE_M;
    let mut gpu_cull = false;
    let mut sun = planetary_app::SunSetting::Auto;
    let mut utc_arg: Option<f64> = None;
    let mut time_scale: Option<f64> = None;
    let mut always_reselect = false;
    let mut lookahead: Option<f64> = None;
    let mut upload_kb: Option<u64> = None;
    let mut gpu_gen_flag: Option<String> = None;
    let mut gpu_batch: Option<u32> = None;
    let mut gpu_upload_kb: Option<u64> = None;
    let mut workers: Option<usize> = None;
    let mut diagnostics = false;
    let mut retain_frames: Option<u32> = None;
    let mut so = StreamOpts {
        fast: false,
        settle: false,
        frame_ms: 33.0,
        out: None,
    };
    let mut record_path: Option<std::path::PathBuf> = None;
    let mut replay_path: Option<std::path::PathBuf> = None;
    let mut replay_step = DEFAULT_REPLAY_STEP;
    let mut dump_frames: Option<std::path::PathBuf> = None;
    let mut dump_every: u32 = 30;
    let usage = || SdkError::App(USAGE.into());
    let cli: Vec<String> = std::env::args().skip(1).collect();
    let prep = planetary_app::user_settings::prepare(
        &cli,
        std::path::Path::new(planetary_app::user_settings::USER_SETTINGS_FILE),
    );
    for w in &prep.warnings {
        eprintln!("warning: planetary_flight.ron: {w}");
    }
    if prep.args.len() > cli.len() {
        println!(
            "planetary_flight.ron: {} setting token(s) applied (flags override the file)",
            prep.args.len() - cli.len()
        );
    }
    let mut args = prep.args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--headless" => {
                let n = args
                    .next()
                    .and_then(|v| v.parse::<u32>().ok())
                    .ok_or_else(usage)?;
                headless = Some(n);
            }
            "--topology" => {
                topology_set = true;
                topology = args
                    .next()
                    .and_then(|v| TopologyKind::parse(&v))
                    .ok_or_else(usage)?;
            }
            "--present-mode" => {
                present.mode =
                    planetary_app::user_settings::parse_present_mode(args.next().as_deref())
                        .ok_or_else(usage)?;
            }
            "--frame-latency" => {
                present.frame_latency = parse_frame_latency(args.next()).ok_or_else(usage)?;
            }
            "--generator" => {
                generator = Some(
                    args.next()
                        .and_then(|v| v.parse::<u32>().ok())
                        .filter(|v| matches!(v, 1..=3))
                        .ok_or_else(usage)?,
                );
            }
            "--relief" => {
                relief = Some(
                    args.next()
                        .and_then(|v| v.parse::<f64>().ok())
                        .ok_or_else(usage)?,
                );
            }
            "--bathymetry-scale" => {
                bathymetry = Some(
                    args.next()
                        .and_then(|v| v.parse::<f64>().ok())
                        .ok_or_else(usage)?,
                );
            }
            "--dataset" => dataset = Some(args.next().ok_or_else(usage)?.into()),
            "--planet-seed" => {
                planet_seed = Some(
                    args.next()
                        .and_then(|v| v.parse::<u64>().ok())
                        .ok_or_else(usage)?,
                );
            }
            "--archetype" => archetype = Some(args.next().ok_or_else(usage)?),
            "--dataset-detail" => {
                dataset_detail = Some(
                    args.next()
                        .and_then(|v| v.parse::<f64>().ok())
                        .ok_or_else(usage)?,
                );
            }
            "--target" => {
                let v = args.next().ok_or_else(usage)?;
                let (la, lo) = v.split_once(',').ok_or_else(usage)?;
                let (la, lo) = (
                    la.trim().parse::<f64>().map_err(|_| usage())?,
                    lo.trim().parse::<f64>().map_err(|_| usage())?,
                );
                if !(la.is_finite() && lo.is_finite() && la.abs() <= 90.0 && lo.abs() <= 360.0) {
                    return Err(usage());
                }
                target = Some((la, lo));
            }
            "--no-haze" => haze = false,
            "--no-atmosphere" => atmosphere = false,
            "--no-post" => post = false,
            "--no-clouds" => clouds = false,
            "--no-auto-exposure" => auto_exposure = false,
            "--sun-streaks" => sun_streaks = true,
            "--sun-glare" => {
                sun_glare = args
                    .next()
                    .and_then(|v| v.parse::<f32>().ok())
                    .filter(|v| v.is_finite() && (0.0..=planetary_app::SUN_GLARE_MAX).contains(v))
                    .ok_or_else(usage)?;
            }
            "--sun-size" => {
                sun_size = args
                    .next()
                    .and_then(|v| v.parse::<f32>().ok())
                    .filter(|v| {
                        v.is_finite()
                            && (planetary_app::SUN_SIZE_MIN..=planetary_app::SUN_SIZE_MAX)
                                .contains(v)
                    })
                    .ok_or_else(usage)?;
            }
            "--no-orbit-detail" => orbit_detail = false,
            "--shadows" => shadows = true,
            "--shadow-altitude" => {
                shadow_altitude = args
                    .next()
                    .and_then(|v| v.parse::<f64>().ok())
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .ok_or_else(usage)?;
            }
            "--gpu-cull" => gpu_cull = true,
            "--cloud-quality" => {
                cloud_quality = args
                    .next()
                    .and_then(|v| planetary_app::user_settings::parse_cloud_quality(&v))
                    .ok_or_else(usage)?;
            }
            "--cloud-map" => cloud_map = Some(args.next().ok_or_else(usage)?.into()),
            "--rt" => {
                ray_tracing = args
                    .next()
                    .map(|v| engine_sdk::RayTracingSettings::from_mode(&v))
                    .ok_or_else(usage)?;
            }
            "--rt-casters" => rt_casters = true,
            "--exposure" => {
                exposure_ev = args
                    .next()
                    .and_then(|v| v.parse::<f32>().ok())
                    .filter(|v| v.is_finite() && v.abs() <= planetary_app::EXPOSURE_EV_MAX)
                    .ok_or_else(usage)?;
            }
            "--sun" => {
                sun = args
                    .next()
                    .and_then(|v| planetary_app::SunSetting::parse(&v))
                    .ok_or_else(usage)?;
            }
            "--utc" => {
                utc_arg = Some(
                    args.next()
                        .and_then(|v| planetary_app::ephemeris::parse_iso_utc(&v))
                        .ok_or_else(usage)?,
                );
            }
            "--time-scale" => {
                time_scale = Some(
                    args.next()
                        .and_then(|v| v.parse::<f64>().ok())
                        .filter(|v| v.is_finite() && (0.0..=1.0e7).contains(v))
                        .ok_or_else(usage)?,
                );
            }
            "--always-reselect" => always_reselect = true,
            "--lookahead" => {
                lookahead = Some(
                    args.next()
                        .and_then(|v| v.parse::<f64>().ok())
                        .filter(|v| {
                            v.is_finite() && (0.0..=planetary_app::LOOKAHEAD_MAX_S).contains(v)
                        })
                        .ok_or_else(usage)?,
                );
            }
            "--workers" => {
                workers = Some(
                    args.next()
                        .and_then(|v| v.parse::<usize>().ok())
                        .filter(|n| *n >= 1)
                        .ok_or_else(usage)?,
                );
            }
            "--upload-kb" => {
                upload_kb = Some(
                    args.next()
                        .and_then(|v| v.parse::<u64>().ok())
                        .ok_or_else(usage)?,
                );
            }
            "--gpu-gen" => gpu_gen_flag = Some(args.next().ok_or_else(usage)?),
            "--gpu-batch" => {
                gpu_batch = Some(
                    args.next()
                        .and_then(|v| v.parse::<u32>().ok())
                        .filter(|n| *n >= 1)
                        .ok_or_else(usage)?,
                );
            }
            "--gpu-upload-kb" => {
                gpu_upload_kb = Some(
                    args.next()
                        .and_then(|v| v.parse::<u64>().ok())
                        .filter(|n| *n >= 1)
                        .ok_or_else(usage)?,
                );
            }
            "--debug-cells" => debug_cells = true,
            "--diagnostics" => diagnostics = true,
            "--retain-frames" => {
                retain_frames = Some(
                    args.next()
                        .and_then(|v| v.parse::<u32>().ok())
                        .ok_or_else(usage)?,
                );
            }
            "--descent" => descent = true,
            "--ascent" => ascent = true,
            "--frames" => {
                frames = Some(
                    args.next()
                        .and_then(|v| v.parse::<u64>().ok())
                        .ok_or_else(usage)?,
                );
            }
            "--perf-log" => perf_log = Some(args.next().ok_or_else(usage)?.into()),
            "--no-console" => console = false,
            "--bench-descent" => bench_descent = true,
            "--budget-ms" => {
                let v = args
                    .next()
                    .and_then(|v| v.parse::<f64>().ok())
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .ok_or_else(usage)?;
                budget = v;
            }
            "--strict" => strict = true,
            "--bench-stream" => bench_stream_flag = true,
            "--fast" => so.fast = true,
            "--no-adaptive" => adaptive = false,
            "--settle" => so.settle = true,
            "--frame-ms" => {
                so.frame_ms = args
                    .next()
                    .and_then(|v| v.parse::<f64>().ok())
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .ok_or_else(usage)?;
            }
            "--record-path" => record_path = Some(args.next().ok_or_else(usage)?.into()),
            "--replay-path" => replay_path = Some(args.next().ok_or_else(usage)?.into()),
            "--replay-step" => {
                replay_step = args
                    .next()
                    .and_then(|v| v.parse::<f64>().ok())
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .ok_or_else(usage)?;
            }
            "--dump-frames" => dump_frames = Some(args.next().ok_or_else(usage)?.into()),
            "--dump-every" => {
                dump_every = args
                    .next()
                    .and_then(|v| v.parse::<u32>().ok())
                    .filter(|v| *v > 0)
                    .ok_or_else(usage)?;
            }
            "--out" => so.out = Some(args.next().ok_or_else(usage)?.into()),
            _ => return Err(usage()),
        }
    }

    if let Some(dir) = &dump_frames {
        let Some(file) = &replay_path else {
            return Err(SdkError::App(
                "--dump-frames needs --replay-path <file>".into(),
            ));
        };
        println!(
            "--dump-frames renders offscreen on the GPU, which the SDK-only example cannot own. Run:\n  ARC_REPLAY_PATH={} ARC_DUMP_DIR={} ARC_DUMP_EVERY={dump_every} cargo test --release -p planetary-app --test replay_dump -- --ignored --nocapture",
            file.display(),
            dir.display()
        );
        return Ok(());
    }
    // A generator given on the command line (not read from a replayed path's header) conflicts
    // with `--dataset`; a recorded path may be replayed on a dataset.
    let generator_explicit = generator.is_some();
    let replay = match &replay_path {
        Some(file) => {
            if record_path.is_some() {
                return Err(SdkError::App(
                    "--record-path and --replay-path cannot be combined".into(),
                ));
            }
            let text = std::fs::read_to_string(file)
                .map_err(|e| SdkError::App(format!("read {}: {e}", file.display())))?;
            let path = FlightPath::parse(&text)
                .map_err(|e| SdkError::App(format!("{}: {e}", file.display())))?;
            let h = path.header;
            if let Some(g) = generator {
                if g != h.generator {
                    eprintln!(
                        "warning: --generator {g} overrides the recorded generator {}",
                        h.generator
                    );
                }
            } else {
                generator = Some(h.generator);
            }
            if let Some(r) = relief {
                if r != h.relief {
                    eprintln!(
                        "warning: --relief {r} overrides the recorded relief {}",
                        h.relief
                    );
                }
            } else {
                relief = Some(h.relief);
            }
            if topology_set {
                if topology != h.topology {
                    eprintln!(
                        "warning: --topology {} overrides the recorded topology {}",
                        topology.name(),
                        h.topology.name()
                    );
                }
            } else {
                topology = h.topology;
            }
            Some(Replay {
                path,
                step: replay_step,
            })
        }
        None => None,
    };

    let mut settings = match topology {
        TopologyKind::Hex => AppSettings::default(),
        TopologyKind::Cube => AppSettings::cube_default(),
    };
    settings.terrain.debug_cells = debug_cells;
    if let Some(g) = generator
        && !settings.set_generator(g)
    {
        return Err(usage());
    }
    if let Some(r) = relief
        && !settings.set_relief_scale(r)
    {
        return Err(usage());
    }
    if let Some(b) = bathymetry
        && !settings.set_bathymetry_scale(b)
    {
        return Err(usage());
    }
    let generated =
        planetary_app::parse_generated(planet_seed, archetype.as_deref()).map_err(SdkError::App)?;
    if let Some(profile) = &generated {
        for (given, flag) in [
            (dataset.is_some(), "--dataset"),
            (generator_explicit, "--generator"),
        ] {
            if given {
                return Err(SdkError::App(format!(
                    "--planet-seed/--archetype generate the planet and replace {flag}: do not combine them"
                )));
            }
        }
        settings.set_generated(profile).map_err(SdkError::App)?;
        println!(
            "generated planet: seed {} archetype {} radius {:.0} km gravity {:.2} m/s^2",
            profile.seed,
            profile.archetype.name(),
            profile.radius_earth * 6371.0,
            profile.surface_gravity_ms2
        );
    }
    if let Some(dir) = &dataset {
        if generator_explicit {
            return Err(SdkError::App(
                "--dataset replaces the generator: do not combine it with --generator".into(),
            ));
        }
        // Invented fine detail is on by default for a dataset planet (plan 14-05);
        // `--dataset-detail 0` turns it off, any other value sets the cap.
        let detail = match dataset_detail {
            None => planetary_core::DetailConfig::recommended(),
            Some(cap) if cap > 0.0 => planetary_core::DetailConfig {
                enabled: true,
                cap_m: cap,
            },
            Some(_) => planetary_core::DetailConfig::default(),
        };
        settings.set_dataset(dir, detail).map_err(SdkError::App)?;
        println!(
            "dataset planet: {} (detail {})",
            dir.display(),
            if detail.enabled {
                format!("up to {} m, invented", detail.cap_m)
            } else {
                "off".to_string()
            }
        );
    } else if dataset_detail.is_some() {
        return Err(SdkError::App(
            "--dataset-detail needs --dataset <dir>".into(),
        ));
    }
    settings.user_settings = prep.persist;
    settings.diagnostics = diagnostics;
    settings.haze = haze;
    settings.atmosphere = atmosphere;
    settings.post = post && headless.is_none() && !bench_descent && !bench_stream_flag;
    settings.exposure_ev = exposure_ev;
    if settings.set_ray_tracing(
        ray_tracing,
        rt_casters,
        engine_sdk::ray_tracing_device_expected(),
    ) {
        eprintln!(
            "warning: --rt needs the ray-tracing device: set ARC_RT=1 and build with \
             --features raytracing (and a ray-query GPU); frustum culling stays on"
        );
    }
    settings.auto_exposure = auto_exposure;
    settings.sun_glare = sun_glare;
    settings.sun_size = sun_size;
    settings.sun_streaks = sun_streaks;
    settings.orbit_detail = orbit_detail;
    settings.shadows = shadows;
    settings.shadow_altitude_m = shadow_altitude;
    settings.clouds = clouds;
    settings.cloud_quality = cloud_quality;
    if let Some(path) = &cloud_map {
        match planetary_app::cloud_map::load_pgm(path) {
            Ok(m) => settings.cloud_map = Some(std::sync::Arc::new(m)),
            Err(e) => return Err(SdkError::App(format!("--cloud-map: {e}"))),
        }
    }
    settings.sun = sun;
    // `--utc` and `--time-scale` only mean something for the real-time sky: they select it unless
    // another sun was asked for.
    if (utc_arg.is_some() || time_scale.is_some()) && sun == planetary_app::SunSetting::Auto {
        settings.sun = planetary_app::SunSetting::Utc;
    }
    settings.time_scale = time_scale.unwrap_or(1.0);
    // The one place the system clock is read: the start instant of the real-time sky. Headless and
    // benchmark runs keep the library default (a fixed instant) so they stay reproducible.
    settings.utc_start = if headless.is_some() || bench_descent || bench_stream_flag {
        utc_arg
    } else {
        Some(utc_arg.unwrap_or_else(system_unix_seconds))
    };
    settings.terrain.always_reselect = always_reselect;
    settings.terrain.gpu_cull = gpu_cull;
    // GPU generation paths (Phase 32): flag, then ARC_GPU_GEN, then the per-path variables of
    // Phases 30 and 31; `ARC_GPU_CAPS=none` beats all. Default: none (all-CPU).
    let caps_none = std::env::var("ARC_GPU_CAPS").is_ok_and(|v| v == "none");
    let env_gen = std::env::var("ARC_GPU_GEN").ok();
    match planetary_terrain::GpuGen::resolve(
        gpu_gen_flag.as_deref(),
        env_gen.as_deref(),
        planetary_terrain::GpuGen::legacy_env(),
        caps_none,
    ) {
        Ok(g) => {
            settings.terrain.gpu_gen = g;
            if g.any() {
                println!("gpu-gen: {}", g.label());
                if settings.topology != TopologyKind::Cube {
                    println!(
                        "gpu-gen: the hex topology has no GPU kernel (use --topology cube); the CPU path runs"
                    );
                }
                if g.decode {
                    println!(
                        "gpu-gen: decode has no consumer in the cell path (quantised tiles are streamed by the dataset bench); nothing changes for decode"
                    );
                }
                if g.cell {
                    println!(
                        "gpu-gen: cell writes the uv and the morph target of cube cells (generator v3 earth-like and dataset planets); desert, ice, airless and --debug-cells keep their CPU cells"
                    );
                }
            }
        }
        Err(e) => {
            eprintln!("{e}");
            return Err(usage());
        }
    }
    if let Some(n) = gpu_batch {
        settings.terrain.gpu_budget.batch = n;
    }
    if let Some(kb) = gpu_upload_kb {
        settings.terrain.gpu_budget.submit_bytes_per_frame = kb * 1024;
    }
    // Lookahead is on for flights (windowed and --bench-stream); the descent gate and the headless
    // smoke run keep the plain behaviour unless `--lookahead` is given. 0 turns it off.
    let horizon = lookahead.unwrap_or(if bench_descent || headless.is_some() {
        0.0
    } else {
        3.0
    });
    settings.lookahead = LookaheadParams::with_horizon(horizon);
    // The upload byte cap follows the same rule (the library default is unlimited).
    let kb = upload_kb.unwrap_or(if bench_descent || headless.is_some() {
        0
    } else {
        DEFAULT_UPLOAD_KB
    });
    settings.terrain.upload_bytes_per_frame = kb * 1024;
    // Windowed flights use most cores for mesh generation (the library default of 2 leaves a
    // many-core machine idle); the benches and headless runs keep the library default so their
    // numbers stay comparable. The generated payloads do not depend on the worker count.
    settings.terrain.workers = workers.unwrap_or(if bench_descent || headless.is_some() {
        settings.terrain.workers
    } else {
        std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(2).clamp(2, 8))
    });
    if let Some(n) = retain_frames {
        settings.terrain.retain_frames = n;
    }
    settings.perf.exit_after_frames = frames;
    settings.perf.csv_path = perf_log;
    settings.record_path = record_path;
    settings.replay = replay;
    // Scripts end over the target when one is given; a dataset planet defaults to the Himalaya
    // (a descent over open ocean says nothing about land terrain).
    let end_dir = target
        .or(dataset.as_ref().map(|_| (28.0, 87.0)))
        .map(|(la, lo)| dir_of_lat_lon(la, lo));
    let retarget = |s: DescentScript| end_dir.map_or(s, |d| s.retarget(d));
    if descent {
        let r = settings.terrain.terrain.radius;
        settings.script = Some(retarget(if so.fast {
            DescentScript::fast_free_flight(r)
        } else {
            DescentScript::orbit_to_surface(r)
        }));
    }
    if ascent {
        settings.script = Some(retarget(DescentScript::surface_to_orbit(
            settings.terrain.terrain.radius,
        )));
    }
    let bench_script = retarget(DescentScript::orbit_to_surface(
        settings.terrain.terrain.radius,
    ));

    // Adaptive streaming caps for every wall-clock run (headless smoke keeps the fixed caps).
    settings.adaptive_streaming = adaptive && headless.is_none();

    if bench_stream_flag {
        return bench_stream(settings, topology, frames, &so);
    }

    if bench_descent {
        settings.perf.console_summary = console;
        // Bench runs to its own frame count; the app must not exit early.
        settings.perf.exit_after_frames = None;
        settings.script = Some(bench_script);
        return bench(settings, topology, frames.unwrap_or(600), budget, strict);
    }

    if let Some(n) = headless {
        settings.terrain.settle_each_frame = true;
        let mut app = PlanetaryApp::new(settings)?;
        let mut rt = Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new())?;
        rt.setup(&mut app)?;
        for _ in 0..n {
            rt.frame(&mut app, 1.0 / 60.0)?;
        }
        let draws = rt
            .backend()
            .last_frame()
            .map_or(0, |f| f.passes.iter().map(|p| p.draws.len()).sum::<usize>());
        let held = app.report().held_meshes;
        println!(
            "planetary_flight headless ({}): {n} frames, {draws} draws in last frame, {held} meshes",
            topology.name()
        );
        app.shutdown();
        rt.shutdown()?;
        if draws == 0 {
            return Err(SdkError::App("headless run produced zero draws".into()));
        }
        return Ok(());
    }

    println!("{CONTROLS}");
    settings.perf.console_summary = console;
    let app = PlanetaryApp::with_clock(settings, Box::new(WallClock::new()))?;
    run_app(
        app,
        AppConfig {
            window: WindowConfig {
                title: "planetary_flight".into(),
                ..Default::default()
            },
            engine: EngineConfig::default(),
            present,
        },
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn controls_text_documents_roll_and_toggle() {
        for needle in ["Z/X", "roll", "F toggles", "planet-aligned"] {
            assert!(super::CONTROLS.contains(needle), "{needle}");
        }
    }

    fn some(s: &str) -> Option<String> {
        Some(s.to_string())
    }

    #[test]
    fn frame_latency_flag_is_strict() {
        assert!(super::parse_frame_latency(some("0")).is_none());
        assert!(super::parse_frame_latency(some("4")).is_none());
        assert!(super::parse_frame_latency(None).is_none());
        for n in ["1", "2", "3"] {
            assert!(super::parse_frame_latency(some(n)).is_some());
        }
    }

    #[test]
    fn generator_flag_is_in_usage() {
        assert!(super::USAGE.contains("--generator"));
        assert!(super::USAGE.contains("<1|2|3>"));
        assert!(super::USAGE.contains("--relief <scale>"));
        assert!(super::USAGE.contains("--bathymetry-scale <scale>"));
    }

    #[test]
    fn generated_planet_flags_are_in_usage() {
        assert!(super::USAGE.contains("--planet-seed"));
        assert!(super::USAGE.contains("--archetype"));
    }

    #[test]
    fn usage_names_the_new_flags() {
        for f in [
            "--dataset <dir>",
            "--dataset-detail",
            "--record-path",
            "--replay-path",
            "--replay-step",
            "--dump-frames",
            "--dump-every",
            "--present-mode",
            "--frame-latency",
            "--no-haze",
            "--no-atmosphere",
            "--no-post",
            "--no-clouds",
            "--cloud-quality",
            "--cloud-map",
            "--rt",
            "--rt-casters",
            "--exposure",
            "--no-auto-exposure",
            "--sun-glare",
            "--sun-size",
            "--sun-streaks",
            "--no-orbit-detail",
            "--shadows",
            "--shadow-altitude",
            "--gpu-cull",
            "--gpu-gen",
            "--gpu-batch",
            "--gpu-upload-kb",
            "--sun",
            "--utc",
            "--time-scale",
            "--always-reselect",
            "--topology",
        ] {
            assert!(super::USAGE.contains(f), "{f}");
        }
    }
}
