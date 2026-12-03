//! PLAN 12-01 (measure only): GPU frame series of a slow approach on the procedural v3 planet.
//!
//! Renders the descent from 20 km to 300 m at 0.5 % altitude per frame offscreen, and per frame
//! reads back RGBA8 and computes over the non-sky pixels the mean linear luminance L, the mean
//! linear RGB, and the sharpness S (mean absolute 4-neighbour Laplacian of L). A frame is flagged
//! when the drawn cell set changed against the previous frame (a refine or coarsen event). The pop
//! score of a series is the maximum absolute second difference over the flagged frames divided by
//! the 95th percentile over the frames without a flagged neighbour. The scores are printed; this
//! plan asserts nothing about them. Plan 12-06 re-measured after the blend: the scores did not
//! separate from the before-scores on both topologies (hex S 2.90 -> 1.89), so no threshold is pinned and
//! this stays a diagnostic series (the CPU metric of plan 12-05 is the VIS-03 proof).
//!
//! Env: `ARC_SERIES_DIR` (required, PNG output), `ARC_SERIES_TOPO=cube`, `ARC_SERIES_SOFTWARE=1`
//! (or `ARC_ORBIT_SOFTWARE=1`) renders on the software adapter.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use engine_render_wgpu::WgpuBackend;
use engine_sdk::DVec3;
use engine_sdk::{Engine, EngineConfig, Runtime};
use planetary_app::{AppSettings, DescentScript, PlanetaryApp, TopologyKind};
use planetary_core::{PlanetTerrain, TerrainParams};

const W: u32 = 1280;
const H: u32 = 720;
const FLAGGED_PNG_CAP: usize = 60;

fn write_png(path: &Path, rgba: &[u8]) {
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), W, H);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    writer.write_image_data(rgba).expect("png data");
}

fn srgb_to_linear(b: u8) -> f64 {
    let c = f64::from(b) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// `[L, R, G, B, S]` over the non-sky pixels (those that differ from the top-left clear colour).
fn frame_stats(rgba: &[u8], lut: &[f64; 256]) -> [f64; 5] {
    let (w, h) = (W as usize, H as usize);
    let sky = [rgba[0], rgba[1], rgba[2]];
    let is_sky = |i: usize| (0..3).all(|c| rgba[i * 4 + c].abs_diff(sky[c]) <= 1);
    let lum: Vec<f64> = (0..w * h)
        .map(|i| {
            0.2126 * lut[rgba[i * 4] as usize]
                + 0.7152 * lut[rgba[i * 4 + 1] as usize]
                + 0.0722 * lut[rgba[i * 4 + 2] as usize]
        })
        .collect();
    let (mut n, mut sum) = (0usize, [0.0f64; 4]);
    let (mut ns, mut lap) = (0usize, 0.0f64);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if is_sky(i) {
                continue;
            }
            n += 1;
            sum[0] += lum[i];
            for c in 0..3 {
                sum[1 + c] += lut[rgba[i * 4 + c] as usize];
            }
            if x > 0 && y > 0 && x + 1 < w && y + 1 < h {
                let nb = [i - 1, i + 1, i - w, i + w];
                if nb.iter().all(|&j| !is_sky(j)) {
                    ns += 1;
                    lap += (nb.iter().map(|&j| lum[j]).sum::<f64>() - 4.0 * lum[i]).abs();
                }
            }
        }
    }
    let n = n.max(1) as f64;
    [
        sum[0] / n,
        sum[1] / n,
        sum[2] / n,
        sum[3] / n,
        lap / ns.max(1) as f64,
    ]
}

/// First temperate (latitude within 30 degrees) inland low-land direction (height 30..120 m, and 0..200 m half a degree around it): the
/// default descent target is open ocean, which shows no appearance at all.
fn land_dir(s: &AppSettings) -> DVec3 {
    let t = PlanetTerrain::new(s.terrain.world_seed, s.terrain.terrain, 32).expect("terrain");
    let a0 = std::f64::consts::FRAC_PI_2 / 32.0;
    let h = |d: DVec3| t.sample_lv(d, 8, a0).height;
    let golden = std::f64::consts::PI * (3.0 - 5.0f64.sqrt());
    for k in 0..20_000u32 {
        let y = 1.0 - 2.0 * (f64::from(k) + 0.5) / 20_000.0;
        let r = (1.0 - y * y).sqrt();
        let d = DVec3::new(
            r * (golden * f64::from(k)).cos(),
            y,
            r * (golden * f64::from(k)).sin(),
        );
        if d.y.abs() > 0.5 || !(30.0..120.0).contains(&h(d)) {
            continue;
        }
        let side = d.cross(DVec3::Y).normalize_or(DVec3::X) * 0.0087;
        let up = d.cross(side).normalize() * 0.0087;
        if [side, -side, up, -up]
            .iter()
            .all(|o| (0.0..200.0).contains(&h((d + *o).normalize())))
        {
            return d;
        }
    }
    panic!("no inland low land found");
}

fn p95(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    v[((v.len() as f64 * 0.95).ceil() as usize).clamp(1, v.len()) - 1]
}

#[test]
#[ignore = "needs a GPU adapter and ARC_SERIES_DIR"]
fn appearance_series_pop_score() {
    let dir = PathBuf::from(std::env::var("ARC_SERIES_DIR").expect("set ARC_SERIES_DIR"));
    std::fs::create_dir_all(&dir).expect("create dir");
    let cube = std::env::var("ARC_SERIES_TOPO").is_ok_and(|v| v == "cube");
    let software = ["ARC_SERIES_SOFTWARE", "ARC_ORBIT_SOFTWARE"]
        .iter()
        .any(|k| std::env::var(k).is_ok_and(|v| v == "1"));
    let mut s = if cube {
        AppSettings::cube_default()
    } else {
        AppSettings::default()
    };
    s.terrain.terrain = TerrainParams::demo_v3();
    s.terrain.settle_each_frame = true;
    s.viewport_width = W;
    s.viewport_height = H;
    s.post = false;
    s.clouds = false;
    let (start, end, rate) = (20_000.0f64, 300.0f64, 0.005f64);
    let frames = ((end / start).ln() / (1.0 - rate).ln()).ceil() as u32;
    let target = land_dir(&s);
    println!(
        "descent target lat {:.3} lon {:.3}",
        target.y.asin().to_degrees(),
        (-target.z).atan2(target.x).to_degrees()
    );
    s.script = Some(DescentScript {
        start_dir: target,
        start_altitude: start,
        end_altitude: end,
        descent_seconds: f64::from(frames) / 60.0,
        lateral_radians: 0.0,
        ..DescentScript::orbit_to_surface(s.terrain.terrain.radius)
    });
    let backend = if software {
        WgpuBackend::new_offscreen_software(W, H)
    } else {
        WgpuBackend::new_offscreen(W, H)
    }
    .expect("offscreen backend");
    println!("adapter: {}", backend.adapter_summary());
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    let mut app = PlanetaryApp::new(s).expect("app");
    rt.setup(&mut app).expect("setup");
    let lut: [f64; 256] = std::array::from_fn(|b| srgb_to_linear(b as u8));
    let topo = if cube {
        TopologyKind::Cube
    } else {
        TopologyKind::Hex
    };
    let mut series: Vec<[f64; 5]> = Vec::new();
    let mut flagged: Vec<bool> = Vec::new();
    let mut prev: BTreeSet<u64> = BTreeSet::new();
    let mut flagged_png = 0usize;
    for f in 0..frames {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
        let drawn: BTreeSet<u64> = app.drawn_raw().into_iter().collect();
        let flag = f > 0 && drawn != prev;
        prev = drawn;
        let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
        series.push(frame_stats(&rgba, &lut));
        flagged.push(flag);
        if f % 10 == 0 || (flag && flagged_png < FLAGGED_PNG_CAP) {
            if flag && f % 10 != 0 {
                flagged_png += 1;
            }
            write_png(
                &dir.join(format!(
                    "{topo:?}_{f:04}{}.png",
                    if flag { "_flag" } else { "" }
                )),
                &rgba,
            );
        }
    }
    app.shutdown();
    let names = ["L", "R", "G", "B", "S"];
    let n_flag = flagged.iter().filter(|&&x| x).count();
    println!("{topo:?} series: {frames} frames, {n_flag} flagged");
    for (k, name) in names.iter().enumerate() {
        let v: Vec<f64> = series.iter().map(|s| s[k]).collect();
        let d = |f: usize| (v[f + 1] - 2.0 * v[f] + v[f - 1]).abs();
        let mut quiet: Vec<f64> = (1..v.len() - 1)
            .filter(|&f| !flagged[f - 1] && !flagged[f] && !flagged[f + 1])
            .map(d)
            .collect();
        let hot_max = (1..v.len() - 1)
            .filter(|&f| flagged[f])
            .map(d)
            .fold(0.0, f64::max);
        let quiet_n = quiet.len();
        let q95 = p95(&mut quiet);
        println!(
            "  {name}: flagged max |d2| {hot_max:.6e}, quiet p95 {q95:.6e} ({quiet_n} quiet frames), pop score {:.2}",
            hot_max / q95.max(1e-12)
        );
    }
}
