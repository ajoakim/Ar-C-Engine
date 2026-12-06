//! Phase 25 (SHAD-06): the planetary app feeds the generic cascaded shadow settings near the
//! ground. Offscreen render on the procedural planet with a low sun, shadows off and on; skipped
//! on software and paravirtual adapters. `ARC_SHADOW_PNG_DIR` writes the pictures.

use engine_render::RenderBackend;
use engine_render_wgpu::WgpuBackend;
use engine_sdk::{DQuat, DVec3, Engine, EngineConfig, Runtime};
use planetary_app::{AppSettings, PlanetaryApp, SunSetting};

const R: f64 = 6_371_000.0;
const SIZE: (u32, u32) = (640, 360);

fn lat_lon_dir(lat: f64, lon: f64) -> DVec3 {
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    DVec3::new(la.cos() * lo.cos(), la.sin(), -la.cos() * lo.sin())
}

fn render(shadows: bool, alt_m: f64, png: Option<&str>) -> Option<Vec<u8>> {
    let (w, h) = SIZE;
    let backend = WgpuBackend::new_offscreen(w, h).ok()?;
    if backend.capabilities().software
        || backend
            .adapter_summary()
            .to_lowercase()
            .contains("paravirtual")
    {
        println!("SKIP: software or paravirtual adapter");
        return None;
    }
    let mut s = AppSettings::default();
    s.set_generator(3);
    s.terrain.settle_each_frame = true;
    s.viewport_width = w;
    s.viewport_height = h;
    s.post = false;
    s.clouds = false;
    s.shadows = shadows;
    // The highest point on a coarse grid of the procedural planet: mountains cast the shadows.
    let probe = PlanetaryApp::new(s.clone()).expect("probe app");
    let (mut best, mut lat0, mut lon0) = (0.0, 0.0, 0.0);
    for la in (-60..=60).step_by(2) {
        for lo in (-180..180).step_by(2) {
            let r = probe.surface_radius_at(lat_lon_dir(f64::from(la), f64::from(lo)));
            if r > best {
                (best, lat0, lon0) = (r, f64::from(la), f64::from(lo));
            }
        }
    }
    println!(
        "highest grid point: lat {lat0} lon {lon0}, {:.0} m above the nominal radius",
        best - R
    );
    s.sun = SunSetting::parse(&format!("subsolar:{lat0},{}", lon0 + 78.0)).expect("sun");
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    let mut app = PlanetaryApp::new(s).expect("app");
    rt.setup(&mut app).expect("setup");
    // Stand 0.03 degrees (about 3 km) south of the summit and look north at it.
    let up = lat_lon_dir(lat0 - 0.03, lon0);
    let north = (DVec3::Y - up * up.y).normalize();
    let east = north.cross(up);
    let ground = app.surface_radius_at(up).max(R);
    let pos = up * (ground + alt_m);
    // Look north and slightly down, with the sun to the east so shadows fall across the view.
    let fwd = (north * 0.99 - up * 0.1).normalize();
    let right = fwd.cross(up).normalize();
    let cam_up = right.cross(fwd);
    let _ = east;
    // Rotate -Z onto fwd, then roll about fwd so +Y lands on cam_up.
    let q1 = DQuat::from_rotation_arc(-DVec3::Z, fwd);
    let q2 = DQuat::from_rotation_arc((q1 * DVec3::Y).normalize(), cam_up);
    let rot = (q2 * q1).normalize();
    let _ = right;
    app.set_pose_override(Some((pos, rot)));
    // Hold the pose until the streamed cut has settled (detail arrives over many frames).
    let mut stable = 0;
    for n in 0..600 {
        rt.frame(&mut app, 1.0 / 30.0).expect("frame");
        let r = app.report();
        stable = if r.wanted_leaves == r.drawn_leaves && r.stream.pending == 0 {
            stable + 1
        } else {
            0
        };
        if n >= 40 && stable >= 4 {
            break;
        }
    }
    let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
    if let (Ok(dir), Some(name)) = (std::env::var("ARC_SHADOW_PNG_DIR"), png) {
        let file = std::fs::File::create(format!("{dir}/{name}.png")).expect("png");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .expect("hdr")
            .write_image_data(&rgba)
            .expect("data");
    }
    app.shutdown();
    Some(rgba)
}

fn mean_luma(img: &[u8]) -> f64 {
    let n = img.len() / 4;
    img.as_chunks::<4>()
        .0
        .iter()
        .map(|p| f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2]))
        .sum::<f64>()
        / (3.0 * n as f64)
}

#[test]
fn near_ground_shadows_darken_the_planet_and_fade_out_at_altitude() {
    let Some(off) = render(false, 300.0, Some("planet_near_off")) else {
        return;
    };
    let on = render(true, 300.0, Some("planet_near_on")).expect("same adapter");
    let (a, b) = (mean_luma(&off), mean_luma(&on));
    let differing = off.iter().zip(&on).filter(|(x, y)| x != y).count();
    println!("near ground: mean {a:.2} off, {b:.2} on, {differing} channels differ");
    assert!(
        differing > 0 && b < a,
        "shadows must darken the near-ground view"
    );
    // Above the fade-out altitude the setting is off again: identical to the unshadowed frame.
    let high_off = render(false, 20_000.0, None).expect("same adapter");
    let high_on = render(true, 20_000.0, None).expect("same adapter");
    assert!(
        high_off == high_on,
        "shadows must be off above the limit altitude"
    );
}
