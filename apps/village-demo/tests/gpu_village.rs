//! The village renders on a real adapter (Phase 90, ADR-0105): a dusk picture of the square with
//! lit windows against a darker sky and ground, a picture that changes with the shot and with the
//! weather, and a second render with the same options that is bit-identical. Skips without an
//! adapter unless `ARC_REQUIRE_ADAPTER=1`; `ARC_SCENE_PNG_DIR` writes the pictures.
#![allow(clippy::result_large_err)]

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use engine_render_wgpu::WgpuBackend;
use engine_sdk::SceneState;
use village_demo::headless::{
    Diff, Frame, artifact_dir, assert_same, backend, compare, render, render_on, render_with,
    write_pair, write_png,
};
use village_demo::look::Weather;
use village_demo::scene::Options;

/// Whether the adapter is a software one (`None`: there is no adapter), found once.
fn adapter() -> Option<bool> {
    static KIND: OnceLock<Option<bool>> = OnceLock::new();
    *KIND.get_or_init(|| backend((16, 16)).ok().map(|(_, software)| software))
}

fn software() -> bool {
    adapter() == Some(true)
}

/// A software rasteriser needs half a minute for the first frame of a device and seconds for a
/// big picture, so it gets a small picture, one frame and small photographic maps (the properties
/// asserted here are ratios and means, not detail); hardware draws more.
fn size() -> (u32, u32) {
    if software() { (320, 180) } else { (480, 270) }
}

fn frames() -> u32 {
    if software() { 1 } else { 3 }
}

/// Whether to run: false (a skip) without an adapter unless `ARC_REQUIRE_ADAPTER=1`.
fn have_adapter(name: &str) -> bool {
    if adapter().is_some() {
        return true;
    }
    assert!(
        std::env::var("ARC_REQUIRE_ADAPTER").as_deref() != Ok("1"),
        "{name}: no adapter"
    );
    println!("SKIP {name}: no adapter");
    false
}

/// What a picture is made of.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Spec {
    shot: &'static str,
    weather: Weather,
    start_ms: u32,
    bump: bool,
    sun_tenth_deg: i32,
}

impl Spec {
    const fn new(shot: &'static str) -> Self {
        Self {
            shot,
            weather: Weather::Dry,
            start_ms: 0,
            bump: true,
            sun_tenth_deg: -12,
        }
    }
    const fn weather(self, weather: Weather) -> Self {
        Self { weather, ..self }
    }
    const fn start_ms(self, ms: u32) -> Self {
        Self {
            start_ms: ms,
            ..self
        }
    }
    const fn bump(self, bump: bool) -> Self {
        Self { bump, ..self }
    }
    const fn sun(self, deg: i32) -> Self {
        Self {
            sun_tenth_deg: deg * 10,
            ..self
        }
    }
    fn options(self) -> Options {
        Options {
            shot: self.shot.to_owned(),
            weather: self.weather,
            size: size(),
            start_s: self.start_ms as f32 / 1000.0,
            bump: self.bump,
            sun_deg: self.sun_tenth_deg as f32 / 10.0,
            photo_max_px: software().then_some(256),
            ..Options::default()
        }
    }
}

/// A fresh render of a picture.
fn draw(spec: Spec) -> Frame {
    draw_with(spec, |_| {})
}

fn draw_with(spec: Spec, tweak: impl FnMut(&mut SceneState)) -> Frame {
    let (_, frame) = render_with(spec.options(), frames(), 1.0 / 60.0, tweak).expect("render");
    if let Ok(dir) = std::env::var("ARC_SCENE_PNG_DIR") {
        write_png(
            &std::path::Path::new(&dir).join(format!(
                "village_{}_{}_{}.png",
                spec.shot,
                spec.weather.name(),
                spec.start_ms
            )),
            &frame,
        )
        .expect("png");
    }
    frame
}

/// A picture, rendered once per test binary however many tests look at it (a render is half a
/// minute on a software adapter). The repeat checks call `draw` again on purpose.
fn pic(spec: Spec) -> Arc<Frame> {
    type Cache = HashMap<Spec, Arc<OnceLock<Arc<Frame>>>>;
    static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);
    let cell = CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .entry(spec)
        .or_default()
        .clone();
    cell.get_or_init(|| {
        let f = draw(spec);
        println!("{}", f.device);
        Arc::new(f)
    })
    .clone()
}

/// Every stage, one at a time, switched off (the first entry changes nothing).
/// A stage switched off: its name and the change.
type Stage = (&'static str, fn(&mut SceneState));

const STAGES: &[Stage] = &[
    ("everything on", |_| {}),
    ("no GPU instance cull", |s| s.instancing.gpu_cull = false),
    ("no transparency pass", |s| s.oit.enabled = false),
    ("no shadows", |s| s.shadows.enabled = false),
    ("no local shadows", |s| s.local_shadows.enabled = false),
    ("no clustered lights", |s| s.clusters.enabled = false),
    ("no contact shadows", |s| s.contact_shadows.enabled = false),
    ("no image based light", |s| s.ibl.enabled = false),
    ("no ambient occlusion", |s| s.ao.enabled = false),
    ("no post chain", |s| s.post = None),
    ("no volumetric fog", |s| {
        if let Some(p) = s.post.as_mut() {
            p.fog = None;
        }
    }),
    ("no water", |s| {
        if let Some(p) = s.post.as_mut() {
            p.water = None;
        }
    }),
    ("no atmosphere", |s| {
        if let Some(p) = s.post.as_mut() {
            p.atmosphere = None;
        }
    }),
    ("no bloom", |s| {
        if let Some(p) = s.post.as_mut() {
            p.bloom_strength = 0.0;
        }
    }),
    ("no grain or aberration", |s| {
        if let Some(p) = s.post.as_mut() {
            p.grade.grain = 0.0;
            p.grade.chromatic = 0.0;
        }
    }),
];

fn same_or(d: &Diff) -> String {
    if d.is_same() {
        "same".into()
    } else {
        d.to_string()
    }
}

/// Render `spec` with `tweak` `n` times and say how many different pictures came out and how far
/// apart the first two of them are (a one-channel signal needs several renders to be seen).
fn distinct(spec: Spec, tweak: fn(&mut SceneState), n: usize, what: &str) -> String {
    let shots: Vec<Frame> = (0..n).map(|_| draw_with(spec, tweak)).collect();
    let mut kinds: Vec<&Frame> = Vec::new();
    for f in &shots {
        if kinds.iter().all(|k| k.rgba != f.rgba) {
            kinds.push(f);
        }
    }
    if kinds.len() > 1 {
        let key = format!("sweep_{}_{}", spec.shot, what.replace(' ', "_"));
        let _ = write_pair(&artifact_dir(), &key, kinds[0], kinds[1]);
    }
    format!(
        "{} distinct of {n}; {}",
        kinds.len(),
        kinds
            .get(1)
            .map_or("same".into(), |k| compare(kinds[0], k).to_string())
    )
}

/// Two renders of `spec` differed (ADR-0120): say which stage still differs when it is switched
/// off (several renders each, as one pair can match by chance), whether the result flips between
/// two values or wanders, and whether a device without optional features differs too. Costs
/// minutes, so only a mismatch pays for it.
fn diagnose(spec: Spec, a: &Frame, b: &Frame) {
    println!("MISMATCH {}: {}", spec.shot, compare(a, b));
    let n = if software() { 2 } else { 6 };
    for (name, tweak) in STAGES {
        println!("{}, {name}: {}", spec.shot, distinct(spec, *tweak, n, name));
    }
    if !software() {
        let (w, h) = size();
        let shots: Vec<Frame> = (0..n)
            .map(|_| {
                let backend = WgpuBackend::new_offscreen_no_optional(w, h).expect("device");
                render_on(backend, false, spec.options(), frames(), 1.0 / 60.0, |_| {})
                    .expect("render")
                    .1
            })
            .collect();
        let worst = shots
            .iter()
            .map(|f| compare(&shots[0], f))
            .max_by_key(|d| d.channels);
        println!(
            "{}, no optional device features: {}",
            spec.shot,
            worst.as_ref().map_or("same".into(), same_or)
        );
    }
}

/// Two renders with the same options are the same bits, on any adapter. (A half-precision
/// transparency accumulator used to leave a few smoke pixels one level apart between runs on
/// hardware GPUs; the accumulator is 32-bit where the device can blend it, ADR-0113. The Mac
/// runner then failed this check; the sweep above names the stage, ADR-0120.)
fn assert_repeats(a: &Frame, b: &Frame, spec: Spec) {
    if !compare(a, b).is_same() {
        diagnose(spec, a, b);
    }
    assert_same(a, b, spec.shot);
}

fn luma(p: &[u8]) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
}

fn mean_luma(f: &Frame) -> f32 {
    f.rgba.chunks(4).map(luma).sum::<f32>() / (f.rgba.len() / 4) as f32
}

/// Share of pixels that are bright and warm (lit windows and lanterns).
fn warm_bright(f: &Frame) -> f32 {
    let n = f
        .rgba
        .chunks(4)
        .filter(|p| p[0] > 235 && p[1] > 170 && p[2] < 235 && p[0] > p[2])
        .count();
    n as f32 / (f.rgba.len() / 4) as f32
}

fn diff_share(a: &Frame, b: &Frame) -> f64 {
    let bad = a
        .rgba
        .iter()
        .zip(&b.rgba)
        .filter(|(x, y)| x.abs_diff(**y) > 2)
        .count();
    bad as f64 / a.rgba.len() as f64
}

#[test]
fn the_village_is_a_dusk_picture_that_changes_with_shot_and_weather_and_repeats() {
    if !have_adapter("village") {
        return;
    }
    let dry = pic(Spec::new("square"));
    let m = mean_luma(&dry);
    let warm = warm_bright(&dry);
    println!("mean luma {m:.1}, warm bright share {warm:.4}");
    assert!(
        m > 25.0 && m < 190.0,
        "a dusk picture is neither black nor white: {m}"
    );
    assert!(warm > 0.0005, "lit windows show: {warm}");
    // A different shot is a different picture.
    let tavern = pic(Spec::new("tavern"));
    assert!(diff_share(&dry, &tavern) > 0.3);
    // Rain darkens the village.
    let wet = pic(Spec::new("square").weather(Weather::Wet));
    assert!(mean_luma(&wet) < m, "wet {} vs dry {m}", mean_luma(&wet));
    // The same options give the same bits.
    assert_repeats(&dry, &draw(Spec::new("square")), Spec::new("square"));
}

#[test]
fn the_tavern_is_lit_by_its_own_fire_and_lamps() {
    if !have_adapter("tavern") {
        return;
    }
    let f = pic(Spec::new("interior"));
    let n = (f.rgba.len() / 4) as f32;
    let mean = |c: usize| f.rgba.chunks(4).map(|p| f32::from(p[c])).sum::<f32>() / n;
    let (r, b) = (mean(0), mean(2));
    println!(
        "interior mean red {r:.1} blue {b:.1}, luma {:.1}",
        mean_luma(&f)
    );
    assert!(r > 1.6 * b, "firelight is warm: red {r} blue {b}");
    assert!(mean_luma(&f) > 30.0, "the room is lit");
    assert!(
        warm_bright(&f) > 0.002,
        "flames and lamps are bright: {}",
        warm_bright(&f)
    );
    // The sky's ambient is shut out: indoors is darker than the square outside.
    let out = pic(Spec::new("square"));
    assert!(
        mean_luma(&f) < mean_luma(&out),
        "indoors is darker than the square"
    );
}

#[test]
fn snow_brightens_the_village_and_the_burnt_barn_is_dark() {
    if !have_adapter("snow") {
        return;
    }
    let dry = pic(Spec::new("square"));
    let snow = pic(Spec::new("square").weather(Weather::Snow));
    println!(
        "mean luma dry {:.1} snow {:.1}",
        mean_luma(&dry),
        mean_luma(&snow)
    );
    assert!(mean_luma(&snow) > 1.05 * mean_luma(&dry), "snow is lighter");
    // The barn wall (below the roof, left of the middle) is charred: far darker than plaster.
    let barn = pic(Spec::new("barn"));
    let (w, h) = (size().0 as usize, size().1 as usize);
    let at = |f: &Frame, x: usize, y: usize| luma(&f.rgba[(y * w + x) * 4..][..4]);
    let wall = at(&barn, w * 45 / 100, h * 52 / 100);
    println!("barn wall luma {wall:.1}");
    assert!(wall < 80.0, "a burnt wall is dark: {wall}");
}

#[test]
fn the_game_room_changes_as_the_script_plays() {
    if !have_adapter("game") {
        return;
    }
    let at = |ms: u32| pic(Spec::new("game").start_ms(ms));
    let (before, after) = (at(24_000), at(28_400));
    let share = diff_share(&before, &after);
    println!("game picture differs in {share:.4} of the channels");
    assert!(share > 0.002, "pins and shards moved: {share}");
}

#[test]
fn the_wheel_the_sign_and_the_smoke_move_with_scene_time() {
    if !have_adapter("scene time") {
        return;
    }
    // The church shot (v1.20) is a distant view with one small plume; the square has several.
    for shot in ["mill", "square", "tavern"] {
        let at = |ms: u32| Spec::new(shot).start_ms(ms);
        let (a, b) = (pic(at(0)), pic(at(2000)));
        let share = diff_share(&a, &b);
        println!("{shot}: {share:.4} of the channels differ after two seconds");
        assert!(share > 0.001, "{shot} is still: {share}");
    }
    // The same time is the same picture, bit for bit (a software adapter checks the mill alone:
    // a render is half a minute there).
    let shots: &[&'static str] = if software() {
        &["mill"]
    } else {
        &["mill", "square", "tavern"]
    };
    for shot in shots {
        let spec = Spec::new(shot).start_ms(2000);
        assert_repeats(&pic(spec), &draw(spec), spec);
    }
}

#[test]
fn the_tour_moves_the_camera_through_the_tavern_door() {
    if !have_adapter("tour") {
        return;
    }
    let at = |start_s: f32| {
        let opts = Options {
            start_s,
            tour: Some(village_demo::tour::default_tour()),
            ..Spec::new("square").options()
        };
        render(opts, frames(), 1.0 / 60.0).expect("render").1
    };
    // Outside at 13 s (the facade), inside at 25 s (firelight): the pictures are far apart and
    // the room is darker and warmer than the street.
    let (out, inside) = (at(13.0), at(25.0));
    println!(
        "tour luma outside {:.1} inside {:.1}",
        mean_luma(&out),
        mean_luma(&inside)
    );
    assert!(diff_share(&out, &inside) > 0.5);
    let n = (inside.rgba.len() / 4) as f32;
    let red = inside.rgba.chunks(4).map(|p| f32::from(p[0])).sum::<f32>() / n;
    let blue = inside.rgba.chunks(4).map(|p| f32::from(p[2])).sum::<f32>() / n;
    assert!(red > 1.6 * blue, "inside is warm: {red} {blue}");
}

#[test]
fn bump_maps_and_the_sky_change_the_picture() {
    if !have_adapter("bump") {
        return;
    }
    // The normal maps relief the stones and walls: the same shot with flat normals is a
    // different picture.
    let (bumped, flat) = (
        pic(Spec::new("square")),
        pic(Spec::new("square").bump(false)),
    );
    let share = diff_share(&bumped, &flat);
    println!("bump on/off differ in {share:.4} of the channels");
    assert!(share > 0.05, "bump mapping shows: {share}");
    // The sky lights the scene: noon is brighter than the blue hour, same view.
    let (noon, dusk) = (pic(Spec::new("barn").sun(55)), pic(Spec::new("barn")));
    println!(
        "luma noon {:.1} dusk {:.1}",
        mean_luma(&noon),
        mean_luma(&dusk)
    );
    // 1.3 since ADR-0166 (was 1.5): the blue hour's sky now has a bright peach horizon band and the
    // grade a black point of 0.02, so the dusk picture is about a quarter brighter (barn, 640x360:
    // noon 78.6 -> 78.7, dusk 44.1 -> 55.3; ratio 1.78 -> 1.42).
    assert!(
        mean_luma(&noon) > 1.3 * mean_luma(&dusk),
        "noon is brighter"
    );
}

#[test]
fn wet_cobbles_reflect_the_buildings_with_screen_space_reflections() {
    if !have_adapter("ssr") {
        return;
    }
    // The wet street shot with and without the pass (`Options::ssr` defaults to on): the paving in
    // the lower half of the picture changes (it shows the lit house fronts instead of only the
    // sky probe), far more than the facades above (the wet walls reflect a little).
    let spec = Spec::new("cobbles").weather(Weather::Wet);
    let on = pic(spec);
    let off = draw_with(spec, |s| {
        if let Some(p) = s.post.as_mut() {
            p.ssr = None;
        }
    });
    let (w, h) = on.size;
    let half = (w * h / 2 * 4) as usize;
    let changed = |lo: usize, hi: usize| {
        let n = (hi - lo) / 4;
        let bad = (lo..hi)
            .step_by(4)
            .filter(|&i| (0..3).any(|c| on.rgba[i + c].abs_diff(off.rgba[i + c]) > 6))
            .count();
        bad as f32 / n as f32
    };
    let (ground, above) = (changed(half, on.rgba.len()), changed(0, half));
    println!("ssr changes {ground:.3} of the paving pixels and {above:.3} above");
    assert!(
        ground > 0.05,
        "the wet paving reflects its surroundings: {ground}"
    );
    assert!(
        ground > 2.0 * above,
        "the change is on the paving, not the facades: {ground} vs {above}"
    );
}

#[test]
fn light_shafts_brighten_the_sky_towards_a_low_sun() {
    if !have_adapter("shafts") {
        return;
    }
    // The valley at a 3 degree sun, azimuth 242 (behind the castle), with and without the pass:
    // the upper half (sky and hill) gains light, the lower half (town and river, mostly
    // geometry) hardly changes.
    let spec = Spec::new("aerial").sun(3);
    let draw = |shafts: f32| {
        let mut o = spec.options();
        o.azimuth_deg = 242.0;
        o.shafts = shafts;
        render_with(o, frames(), 1.0 / 60.0, |_| {})
            .expect("render")
            .1
    };
    let (on, off) = (draw(1.0), draw(0.0));
    let (w, h) = on.size;
    let half = (w * h / 2 * 4) as usize;
    let gain = |lo: usize, hi: usize| {
        let n = ((hi - lo) / 4) as f32;
        (lo..hi)
            .step_by(4)
            .map(|i| f32::from(on.rgba[i]) - f32::from(off.rgba[i]))
            .sum::<f32>()
            / n
    };
    let (sky, ground) = (gain(0, half), gain(half, on.rgba.len()));
    println!("shafts add {sky:.2} red levels above and {ground:.2} below");
    assert!(sky > 3.0, "the sky gains the shafts: {sky}");
    assert!(
        sky > 2.0 * ground.max(0.0),
        "the shafts are in the sky: {sky} vs {ground}"
    );
}

#[test]
fn the_picture_does_not_depend_on_the_order_of_the_instances() {
    if !have_adapter("instance order") {
        return;
    }
    // The GPU cull appends instances with an atomic counter, so the order of its lists is not
    // fixed from run to run on a hardware adapter. Opaque, depth-tested draws and the
    // transparency pass do not depend on the order, so the picture must not: here the CPU cull
    // draws the batches and their instances in reverse and the bits are those of the GPU cull.
    let square = Spec::new("square");
    let reversed = draw_with(square, |s| {
        s.instancing.gpu_cull = false;
        s.instances.reverse();
        for b in &mut s.instances {
            let mut items = b.items.to_vec();
            items.reverse();
            b.items = items.into();
        }
    });
    let plain = pic(square);
    let d = compare(&plain, &reversed);
    println!("reversed instance order: {}", same_or(&d));
    if !d.is_same() {
        let _ = write_pair(&artifact_dir(), "order_square", &plain, &reversed);
    }
    assert!(
        d.is_same(),
        "the picture depends on the instance order: {d}"
    );
}

#[test]
fn cloud_shadows_darken_the_valley_at_the_default_sun_and_wind_moves_the_crowns() {
    if !have_adapter("cloud shadow and wind") {
        return;
    }
    // The valley by day at the default azimuth: the village's cloud phase puts cloud on the sun's
    // ray, so the ground is darker with the shadow window than without it (v1.30, ADR-0143: at
    // phase 0 this difference was zero).
    let spec = Spec::new("aerial").sun(38);
    let draw = |shadow: f32, wind: f32| {
        let mut o = spec.options();
        o.cloud_shadow_km = shadow;
        o.wind = wind;
        render_with(o, frames(), 1.0 / 60.0, |_| {})
            .expect("render")
            .1
    };
    let (shaded, open) = (draw(6.0, 0.0), draw(0.0, 0.0));
    let (w, h) = shaded.size;
    let lower = (w * h / 2 * 4) as usize..shaded.rgba.len();
    let mean = |f: &Frame| {
        lower
            .clone()
            .step_by(4)
            .map(|i| f32::from(f.rgba[i + 1]))
            .sum::<f32>()
            / (lower.len() / 4) as f32
    };
    let (a, b) = (mean(&shaded), mean(&open));
    println!("ground green {a:.1} shaded, {b:.1} open");
    assert!(a < 0.97 * b, "cloud shadow darkens the ground: {a} vs {b}");
    // Wind: the same picture with the wind on differs where the trees are, and with it off it is
    // the same picture twice.
    let (windy, calm) = (draw(6.0, 1.0), draw(6.0, 0.0));
    assert_eq!(calm.rgba, shaded.rgba, "wind 0 is the picture without wind");
    let moved = windy
        .rgba
        .chunks(4)
        .zip(calm.rgba.chunks(4))
        .filter(|(p, q)| (0..3).any(|c| p[c].abs_diff(q[c]) > 6))
        .count();
    let share = moved as f32 / (w * h) as f32;
    println!("wind moves {:.2} per cent of the pixels", share * 100.0);
    assert!(share > 0.002, "the crowns move: {share}");
    assert!(share < 0.5, "only foliage moves: {share}");
}

#[test]
fn the_ground_cover_bends_with_the_wind() {
    if !have_adapter("ground cover") {
        return;
    }
    // Close-range grass and flowers (v1.31, ADR-0144) take the ground-cover weight of the wind
    // shader: from a tuft's own height up, so the meadow shot, which is mostly grass, changes much
    // more than a tree-only wind would change it; with the wind off nothing moves.
    let spec = Spec::new("meadow").sun(38);
    let draw = |wind: f32| {
        let mut o = spec.options();
        o.wind = wind;
        render_with(o, frames(), 1.0 / 60.0, |_| {})
            .expect("render")
            .1
    };
    let (windy, calm) = (draw(1.0), draw(0.0));
    assert_eq!(calm.rgba, draw(0.0).rgba, "the calm picture repeats");
    let (w, h) = windy.size;
    let moved = windy
        .rgba
        .chunks(4)
        .zip(calm.rgba.chunks(4))
        .filter(|(p, q)| (0..3).any(|c| p[c].abs_diff(q[c]) > 6))
        .count();
    let share = moved as f32 / (w * h) as f32;
    println!(
        "wind moves {:.2} per cent of the meadow shot",
        share * 100.0
    );
    assert!(share > 0.004, "the grass moves: {share}");
}

#[test]
fn the_gallery_shots_draw() {
    if !have_adapter("gallery") {
        return;
    }
    // The gallery framings (v1.31) all draw something: not a black or flat frame.
    for shot in [
        "street-eye",
        "corner",
        "courtyard",
        "hilltop",
        "tower",
        "arch",
        "stairs",
        "waterside",
        "steps",
    ] {
        let f = pic(Spec::new(shot).sun(38));
        let mean = mean_luma(&f);
        let spread = f
            .rgba
            .chunks(4)
            .step_by(97)
            .map(|p| (luma(p) - mean).abs())
            .sum::<f32>()
            / (f.rgba.len() / 4 / 97) as f32;
        println!("{shot}: mean {mean:.1}, spread {spread:.1}");
        assert!(mean > 20.0 && spread > 8.0, "{shot} is flat or dark");
    }
}

/// Culling is an optimisation: the square drawn with the shadow and view culling and the big
/// meshes in cells is the picture drawn without them (ADR-0149). The benchmark flies the tour on
/// a hardware adapter and reports the series the profiler collects.
#[test]
fn the_culled_village_matches_the_uncovered_one_and_the_benchmark_reports() {
    if !have_adapter("culled_village") {
        return;
    }
    let spec = Spec::new("square");
    // The cascade cache re-fits the far cascades with a margin: it is a different picture by design.
    let (_, culled) = render(
        Options {
            shadow_cache: false,
            ..spec.options()
        },
        frames(),
        1.0 / 60.0,
    )
    .expect("culled");
    let (_, plain) = render(
        Options {
            cull: false,
            shadow_cache: false,
            ..spec.options()
        },
        frames(),
        1.0 / 60.0,
    )
    .expect("plain");
    assert_same(&culled, &plain, "culled_square");
    if software() {
        println!("SKIP benchmark: the benchmark needs a hardware adapter");
        return;
    }
    let report = village_demo::bench::run(spec.options(), 12).expect("benchmark");
    for series in [
        "frame wall",
        "cpu update",
        "draw calls",
        "triangles",
        "instances",
    ] {
        assert!(
            report.contains(series),
            "no `{series}` row in
{report}"
        );
    }
    // GPU pass rows need timestamp queries, which an adapter may not offer (the macOS CI virtual
    // GPU does not); the report lists the adapter's features, so read the capability from it.
    if !report.contains("TIMESTAMP_QUERY") {
        println!("SKIP gpu rows: the adapter has no timestamp queries");
        return;
    }
    assert!(
        report.contains("gpu shadow-cascades") || report.contains("timing"),
        "no GPU pass rows in
{report}"
    );
}

#[test]
fn the_culled_village_takes_bounce_light_into_the_shade_and_it_varies_across_the_picture() {
    if !have_adapter("bounce") {
        return;
    }
    // The market square at a 35 degree sun with and without the baked bounce volume: the volume
    // adds light (warm: the cobbles and the painted walls are red-heavy), and it adds more in
    // some places than in others (a shaded wall facing a lit one against the open sky).
    let spec = Spec::new("square").sun(35);
    let draw = |bounce: f32| {
        let mut o = spec.options();
        o.azimuth_deg = 235.0;
        o.bounce = bounce;
        render_with(o, frames(), 1.0 / 60.0, |_| {})
            .expect("render")
            .1
    };
    let (on, off) = (draw(1.0), draw(0.0));
    let n = (on.rgba.len() / 4) as f32;
    let gain = |c: usize| {
        on.rgba
            .chunks(4)
            .zip(off.rgba.chunks(4))
            .map(|(a, b)| f32::from(a[c]) - f32::from(b[c]))
            .sum::<f32>()
            / n
    };
    let (red, blue) = (gain(0), gain(2));
    println!("bounce adds {red:.2} red and {blue:.2} blue levels");
    assert!(red > 1.0, "the bounce adds light: {red}");
    assert!(red > blue + 0.3, "the bounce is warm: {red} vs {blue}");
    // Gain per 16 x 16 block: the lit and shaded parts differ.
    let (w, h) = on.size;
    let mut tiles = Vec::new();
    for ty in (0..h - 16).step_by(16) {
        for tx in (0..w - 16).step_by(16) {
            let mut sum = 0.0;
            for y in 0..16 {
                for x in 0..16 {
                    let i = (((ty + y) * w + tx + x) * 4) as usize;
                    sum += luma(&on.rgba[i..i + 4]) - luma(&off.rgba[i..i + 4]);
                }
            }
            tiles.push(sum / 256.0);
        }
    }
    tiles.sort_by(f32::total_cmp);
    let (lo, hi) = (tiles[tiles.len() / 10], tiles[tiles.len() * 9 / 10]);
    println!("bounce gain by block: 10th percentile {lo:.2}, 90th {hi:.2} levels");
    assert!(hi > lo + 1.5, "the bounce is not uniform: {lo} to {hi}");
}

/// The close-up set (ADR-0157): every pose of the shipped set draws, a surface 0.5 m away fills
/// the picture with its own detail (not the same picture as at 10 m), and a plaster wall 1 m from
/// the lens has no contour steps (banding) and no seams.
#[test]
fn the_closeup_set_draws_and_the_plaster_is_not_banded() {
    use village_demo::qa::{CloseupSet, banding, default_set};
    if !have_adapter("closeup_set") {
        return;
    }
    let set = CloseupSet::load(&default_set()).expect("set");
    let want = [
        "green-plaster_0.5m",
        "green-plaster_10m",
        "tavern-windowbox_0.5m",
    ];
    let poses: Vec<_> = set
        .poses()
        .into_iter()
        .filter(|p| want.contains(&p.name.as_str()))
        .collect();
    assert_eq!(poses.len(), want.len(), "poses of the set: {want:?}");
    let pics = village_demo::headless::render_poses(
        Options {
            size: size(),
            photo_max_px: software().then_some(256),
            ..Options::default()
        },
        &poses,
        frames(),
        1.0 / 60.0,
    )
    .expect("closeups");
    if let Ok(dir) = std::env::var("ARC_SCENE_PNG_DIR") {
        for (name, f) in &pics {
            write_png(
                &std::path::Path::new(&dir).join(format!("closeup_{name}.png")),
                f,
            )
            .expect("png");
        }
    }
    let (w, h) = size();
    let centre = (w / 4, h / 4, w * 3 / 4, h * 3 / 4);
    for (name, f) in &pics {
        let b = banding(f, centre);
        println!("banding of {name}: {b:.4}");
        assert!(
            b < 0.02,
            "{name}: {:.1} percent of the picture is contour steps",
            b * 100.0
        );
    }
    let d = compare(&pics[0].1, &pics[1].1);
    assert!(d.pixels > 1000, "0.5 m and 10 m are the same picture: {d}");
}

/// The walk (ADR-0157): a street-level path through the square and the streets on a hardware
/// adapter has no frame that takes long, measured as the CPU recording and the GPU time of each
/// frame (the 99th percentile and the worst), not as an average. Skips on a software adapter.
#[test]
fn the_walk_stays_inside_its_frame_budget() {
    if !have_adapter("walk") {
        return;
    }
    if software() {
        println!("SKIP walk: the walk needs a hardware adapter");
        return;
    }
    // A dev build costs about 50 ms of wgpu submit a frame (v1.36 retrospective): its times say
    // nothing about the frame budget. Run `cargo test --release` to measure.
    if cfg!(debug_assertions) {
        println!("SKIP walk: frame times are only meaningful in a release build");
        return;
    }
    let budget = 1000.0 / 60.0;
    let r = village_demo::bench::walk(
        Options {
            size: (960, 540),
            ..Options::default()
        },
        &village_demo::qa::default_walk(),
        Some(600),
        budget,
    )
    .expect("walk");
    println!("{}", r.text);
    assert!(
        r.frame.p99 <= 1.5 * budget,
        "p99 {:.1} ms
{}",
        r.frame.p99,
        r.text
    );
    // Upload bursts (ADR-0174): a level bucket of the meadow used to be written whole whenever a
    // tuft changed level (4.8 MiB in every fourth frame, 1096 KiB a frame on average); now only
    // the changed slots are (309 KiB average, worst frame 866 KiB). 1.5 MiB bound for the worst frame.
    assert!(
        r.upload_kib.max <= 1536.0,
        "an upload burst of {:.0} KiB in one frame
{}",
        r.upload_kib.max,
        r.text
    );
    // Four budgets (66.7 ms). Measured on release builds, 600 frames at 960x540 (ADR-0163): AMD RX
    // 6700 XT, worst frame 13.3, 13.6 and 13.8 ms (p99 10.5) and 14.4 ms over the whole 5287-frame
    // walk; Intel Arc B580 on the development PC, 24.7, 28.1, 42.5 ms (p99 15.5 to 17.9) in three
    // runs, with isolated CPU spikes in the first seconds that are not explained (ADR-0157) and
    // that the PC's other load moves. 66.7 ms is 1.6 times the worst local frame and 4.6 times the
    // AMD one; it still catches the 100 to 236 ms hitch class this test is here for.
    assert!(
        r.frame.max <= 4.0 * budget,
        "worst frame {:.1} ms
{}",
        r.frame.max,
        r.text
    );
}

/// A village set up the way a window with a loading screen does it (a worker's prebuilt maps and
/// buildings, then slice by slice, ADR-0157) is the village `setup` makes: the same picture.
#[test]
fn a_staged_setup_draws_the_same_picture_as_the_plain_one() {
    if !have_adapter("staged_setup") {
        return;
    }
    let opts = Options {
        size: size(),
        photo_max_px: software().then_some(256),
        ..Options::default()
    };
    let (_, plain) = render(opts.clone(), frames(), 1.0 / 60.0).expect("plain");
    let staged = village_demo::headless::render_staged(opts, frames(), 1.0 / 60.0).expect("staged");
    assert_same(&plain, &staged, "staged setup against plain setup");
}

/// The loading screen shows its title, the stage and a bar that fills with the progress: lit
/// pixels over a dark ground, more of them at 90 percent than at 10.
#[test]
fn the_loading_screen_draws_the_stage_and_a_bar() {
    use village_demo::headless::render_loading;
    if !have_adapter("loading_screen") {
        return;
    }
    let size = (960, 540);
    // The amber of the bar (the title and the stage are white and grey).
    let lit = |f: &Frame| {
        f.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] > 200 && p[1] > 150 && p[2] < 160)
            .count()
    };
    let low = render_loading(size, 0.1, "Baking materials").expect("10 percent");
    let high = render_loading(size, 0.9, "Trees on the hills").expect("90 percent");
    if let Ok(dir) = std::env::var("ARC_SCENE_PNG_DIR") {
        write_png(&std::path::Path::new(&dir).join("loading_10.png"), &low).expect("png");
        write_png(&std::path::Path::new(&dir).join("loading_90.png"), &high).expect("png");
    }
    let (a, b) = (lit(&low), lit(&high));
    println!("lit pixels: {a} at 10 percent, {b} at 90");
    assert!(a > 200, "no bar drawn: {a} amber pixels");
    assert!(b > a, "the bar did not fill: {a} then {b}");
}
