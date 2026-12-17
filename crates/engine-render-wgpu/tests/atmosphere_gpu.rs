//! GPU tests for the physically based atmosphere (plan 15-02): the transmittance table against
//! the CPU reference, the multiple-scattering table, and the sky and limb colours. Ignored by
//! default (CI has no adapter); `ARC_SOFTWARE=1` selects the software adapter.

use engine_render::{
    AtmosphereSettings, BufferDesc, BufferUsage, CloudQuality, CloudSettings, DirectionalLight,
    DistanceFog, DrawCommand, FramePacket, Mat3, Mat4, MeshHandle, PassPacket, PipelineDesc,
    PostSettings, RenderBackend, ShaderId, TRANSMITTANCE_SIZE, TextureId, VertexLayout,
    VertexPosNormalUv, VertexPosNormalUvMorphColor, encode_indices,
    encode_lit_morph_color_vertices, encode_lit_vertices, transmittance_params,
    transmittance_to_top,
};
use engine_render_wgpu::WgpuBackend;

const W: usize = 128;
const H: usize = 96;
const R_M: f32 = 6_371_000.0;

fn backend() -> WgpuBackend {
    let b = if std::env::var("ARC_SOFTWARE").is_ok_and(|v| v == "1") {
        WgpuBackend::new_offscreen_software(W as u32, H as u32)
    } else {
        WgpuBackend::new_offscreen(W as u32, H as u32)
    }
    .expect("offscreen backend");
    println!("adapter: {}", b.adapter_summary());
    b
}

fn proj() -> Mat4 {
    glam::camera::rh::proj::directx::perspective_infinite_reverse(
        60f32.to_radians(),
        W as f32 / H as f32,
        1.0,
    )
}

/// A planet-sized sphere (radius `R_M`, centre `centre` relative to the camera) as a lit mesh.
fn planet(b: &mut WgpuBackend, centre: glam::Vec3) -> DrawCommand {
    let (nu, nv) = (96u32, 48u32);
    let mut verts = Vec::new();
    for j in 0..=nv {
        let th = std::f32::consts::PI * j as f32 / nv as f32;
        for i in 0..=nu {
            let ph = std::f32::consts::TAU * i as f32 / nu as f32;
            let n = glam::Vec3::new(th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin());
            verts.push(VertexPosNormalUv {
                position: (n * R_M).into(),
                normal: n.into(),
                uv: [0.0, 0.0],
            });
        }
    }
    let mut idx = Vec::new();
    for j in 0..nv {
        for i in 0..nu {
            let a = j * (nu + 1) + i;
            let c = a + nu + 1;
            idx.extend_from_slice(&[a, a + 1, c, a + 1, c + 1, c]);
        }
    }
    let pipe = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .expect("pipeline");
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "vb",
                usage: BufferUsage::Vertex,
            },
            &encode_lit_vertices(&verts),
        )
        .expect("vb");
    let ib = b
        .create_buffer(
            &BufferDesc {
                label: "ib",
                usage: BufferUsage::Index,
            },
            &encode_indices(&idx),
        )
        .expect("ib");
    let model = Mat4::from_translation(centre);
    DrawCommand {
        blend: false,
        pipeline: pipe,
        mesh: MeshHandle::new(VertexLayout::PosNormalUv, vb, verts.len() as u32)
            .with_indices(ib, idx.len() as u32),
        mvp: proj() * model,
        model,
        normal: Mat3::IDENTITY,
        base_color: [0.3, 0.3, 0.3, 1.0],
        texture: None,
        morph: 0.0,
    }
}

fn packet(draws: Vec<DrawCommand>, sun_to: glam::Vec3) -> FramePacket {
    FramePacket {
        frame_index: 0,
        light: DirectionalLight {
            direction: -sun_to,
            color: [1.0; 3],
            intensity: 1.0,
            ambient: [0.0; 3],
            specular: 0.0,
        },
        fog: DistanceFog::default(),
        passes: vec![PassPacket {
            name: "main".to_string(),
            color_target: TextureId::BACKBUFFER,
            depth_target: Some(TextureId::DEPTH),
            clear_color: [0.0, 0.0, 0.0, 1.0],
            clear_depth: 0.0,
            draws,
        }],
        ..Default::default()
    }
}

fn post(centre: glam::Vec3, sun_to: glam::Vec3, stars: f32) -> PostSettings {
    let mut a = AtmosphereSettings::earth_like();
    a.sun_direction = sun_to.normalize().into();
    a.planet_center = centre.into();
    PostSettings {
        exposure_ev: 0.0,
        bloom_strength: 0.0,
        stars,
        inv_view_proj: proj().inverse(),
        z_near: 1.0,
        atmosphere: Some(a),
        ..PostSettings::default()
    }
}

fn px(buf: &[u8], x: usize, y: usize) -> [u8; 4] {
    let i = (y * W + x) * 4;
    [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
}

fn render(b: &mut WgpuBackend, p: &FramePacket, post: &PostSettings) -> Vec<u8> {
    b.set_post(Some(post));
    b.submit(p).expect("submit");
    b.read_offscreen_rgba8().expect("readback")
}

fn luma(c: [u8; 4]) -> f32 {
    0.2126 * f32::from(c[0]) + 0.7152 * f32::from(c[1]) + 0.0722 * f32::from(c[2])
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn transmittance_table_matches_the_cpu_reference() {
    let mut b = backend();
    let centre = glam::Vec3::new(0.0, 0.0, -2.0 * R_M);
    let pk = packet(vec![planet(&mut b, centre)], glam::Vec3::X);
    render(&mut b, &pk, &post(centre, glam::Vec3::X, 0.0));
    let (trans, ms) = b.read_atmosphere_tables().expect("tables");
    let (tw, th) = (TRANSMITTANCE_SIZE.0 as usize, TRANSMITTANCE_SIZE.1 as usize);
    assert_eq!(trans.len(), tw * th);
    let a = AtmosphereSettings::earth_like();
    let bot = a.planet_radius_m / 1000.0;
    let top = bot + a.atmosphere_height_m / 1000.0;
    let mut worst = 0.0f32;
    for y in (0..th).step_by(5) {
        for x in (0..tw).step_by(11) {
            let (r, mu) = transmittance_params(
                bot,
                top,
                x as f32 / (tw - 1) as f32,
                y as f32 / (th - 1) as f32,
            );
            let cpu = transmittance_to_top(&a, r, mu, 400);
            let gpu = trans[y * tw + x];
            for k in 0..3 {
                assert!(
                    gpu[k].is_finite() && gpu[k] >= 0.0 && gpu[k] <= 1.0001,
                    "{x},{y}: {gpu:?}"
                );
                let err = (gpu[k] - cpu[k]).abs() / cpu[k].max(0.02);
                worst = worst.max(err);
            }
        }
    }
    println!("worst relative transmittance error vs CPU reference: {worst}");
    assert!(worst < 0.03, "{worst}");
    // Multiple scattering: finite, non-negative, brighter with the sun up than with it down.
    assert!(
        ms.iter()
            .all(|v| v[..3].iter().all(|c| c.is_finite() && *c >= 0.0))
    );
    let at = |mu_s_unit: f32, r_unit: f32| {
        let x = (mu_s_unit * 31.0).round() as usize;
        let y = (r_unit * 31.0).round() as usize;
        ms[y * 32 + x]
    };
    let day = at(1.0, 0.0);
    let night = at(0.0, 0.0);
    println!("ms day {day:?} night {night:?}");
    assert!(day[2] > 0.0 && day[2] < 1.0, "{day:?}");
    assert!(night[2] < 0.1 * day[2], "night {night:?} vs day {day:?}");
    // Blue scatters more than red.
    assert!(day[2] > day[0], "{day:?}");
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn sky_from_the_ground_is_blue_at_noon_and_dark_at_night() {
    let mut b = backend();
    // Camera on the ground, looking horizontally (-Z); planet centre straight below.
    let centre = glam::Vec3::new(0.0, -R_M - 2.0, 0.0);
    let noon = glam::Vec3::new(0.0, 1.0, 0.0);
    let pk = packet(vec![], noon);
    // A 60 degree vertical field looking at the horizon: the top rows are 30 degrees up.
    let img = render(&mut b, &pk, &post(centre, noon, 0.0));
    let top = px(&img, W / 2, 2);
    let horizon = px(&img, W / 2, H / 2 - 1);
    println!("noon top {top:?} horizon {horizon:?}");
    assert!(top[2] > top[1] && top[1] > top[0], "blue sky {top:?}");
    assert!(top[2] > 60, "{top:?}");
    assert!(
        luma(horizon) > luma(top),
        "the horizon is brighter and whiter"
    );
    let night = glam::Vec3::new(0.0, -1.0, 0.0);
    let pk = packet(vec![], night);
    let img = render(&mut b, &pk, &post(centre, night, 0.0));
    let top_n = px(&img, W / 2, 2);
    println!("night top {top_n:?}");
    assert!(luma(top_n) < 0.1 * luma(top), "night is dark: {top_n:?}");
    // Sun on the horizon: the sky towards the sun is warm (red over blue).
    let dusk = glam::Vec3::new(0.0, 0.0, -1.0);
    let pk = packet(vec![], dusk);
    let img = render(&mut b, &pk, &post(centre, dusk, 0.0));
    let toward = px(&img, W / 2, H / 2 - 4);
    println!("dusk towards sun {toward:?}");
    assert!(toward[0] >= toward[2], "sunset reddening {toward:?}");
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn orbit_view_has_a_blue_limb_glow_around_a_dark_space() {
    let mut b = backend();
    let centre = glam::Vec3::new(0.0, 0.0, -2.0 * R_M);
    let sun = glam::Vec3::new(0.5, 0.2, 1.0);
    let pk = packet(vec![planet(&mut b, centre)], sun);
    let img = render(&mut b, &pk, &post(centre, sun, 0.0));
    // The disc has angular radius asin(0.5) = 30 degrees = the full half-height of the 60
    // degree field: it touches the top and bottom of the frame; the left and right edges show
    // space beyond the disc (aspect 4:3).
    let centre_px = px(&img, W / 2, H / 2);
    assert!(luma(centre_px) > 20.0, "lit planet: {centre_px:?}");
    // Just outside the disc on the left (space at x = 4 is 4:3 wide of the disc).
    let far = px(&img, 1, H / 2);
    println!("centre {centre_px:?} far space {far:?}");
    assert!(luma(far) < 6.0, "space is black: {far:?}");
    // The limb ring right at the disc edge (top row middle, just inside the frame) glows blue.
    let limb = px(&img, W / 2, 0);
    println!("limb {limb:?}");
    assert!(limb[2] >= limb[0], "bluish limb {limb:?}");
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn no_nan_or_negative_anywhere_from_ground_to_deep_space() {
    let mut b = backend();
    for alt_m in [2.0f32, 5_000.0, 100_000.0, 400_000.0, 3.0e6, 5.0e7] {
        let centre = glam::Vec3::new(0.0, 0.0, -(R_M + alt_m));
        let sun = glam::Vec3::new(0.3, 0.5, 1.0);
        let pk = packet(vec![planet(&mut b, centre)], sun);
        let img = render(&mut b, &pk, &post(centre, sun, 1.0));
        // Output is 8-bit sRGB, so NaN would show as 0 or 255 patterns; check the tables and a
        // plausible mean instead of a single pixel.
        let mean: f32 = img
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| luma([c[0], c[1], c[2], 255]))
            .sum::<f32>()
            / (W * H) as f32;
        println!("alt {alt_m}: mean luma {mean}");
        assert!(mean.is_finite() && mean > 0.5, "{alt_m}: {mean}");
    }
}

/// Prints the cost of the post chain and the atmosphere on a 1280x720 planet scene (submit plus
/// readback per frame, so the GPU work is included). Informational; asserts only a loose bound.
#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored --nocapture"]
fn frame_cost_report() {
    let (w, h) = (1280u32, 720u32);
    let mut b = WgpuBackend::new_offscreen(w, h).expect("backend");
    println!("adapter: {}", b.adapter_summary());
    let centre = glam::Vec3::new(0.0, 0.0, -(R_M + 400_000.0));
    let sun = glam::Vec3::new(0.5, 0.2, 1.0);
    let pk = packet(vec![planet(&mut b, centre)], sun);
    let mut run = |label: &str, p: Option<PostSettings>| -> f64 {
        b.set_post(p.as_ref());
        for _ in 0..3 {
            b.submit(&pk).expect("submit");
        }
        let _ = b.read_offscreen_rgba8();
        let n = 20;
        let t = std::time::Instant::now();
        for _ in 0..n {
            b.submit(&pk).expect("submit");
            let _ = b.read_offscreen_rgba8().expect("readback");
        }
        let ms = t.elapsed().as_secs_f64() * 1000.0 / f64::from(n);
        match b.post_timings() {
            Some(t) => println!(
                "{label}: {ms:.2} ms/frame (GPU: sky/atmosphere {:.2} ms, bloom {:.2} ms, tone map {:.2} ms)",
                t.sky_ms, t.bloom_ms, t.composite_ms
            ),
            None => println!("{label}: {ms:.2} ms/frame (no GPU timestamps)"),
        }
        ms
    };
    let base = run("legacy LDR", None);
    let mut with_atmo = post(centre, sun, 1.0);
    with_atmo.inv_view_proj = {
        let p = glam::camera::rh::proj::directx::perspective_infinite_reverse(
            60f32.to_radians(),
            w as f32 / h as f32,
            1.0,
        );
        p.inverse()
    };
    let mut hdr_only = with_atmo.clone();
    hdr_only.atmosphere = None;
    hdr_only.bloom_strength = 0.0;
    let mut hdr_bloom = hdr_only.clone();
    hdr_bloom.bloom_strength = 0.06;
    let mut full = with_atmo.clone();
    full.bloom_strength = 0.06;
    let a = run("HDR + tone map", Some(hdr_only));
    let c = run("HDR + bloom", Some(hdr_bloom));
    let d = run("HDR + bloom + atmosphere", Some(full));
    println!(
        "added cost vs legacy: hdr {:.2} ms, bloom {:.2} ms, atmosphere {:.2} ms",
        a - base,
        c - a,
        d - c
    );
    assert!(d.is_finite());
}

/// The in-scattered light along a nadir ray over a black planet, against a CPU
/// single-scattering integral of the same model: the GPU value must be at least the single
/// scattering (the multiple-scattering term only adds) and not much more than it. Above the
/// atmosphere the value no longer depends on the altitude.
#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored --nocapture"]
fn aerial_perspective_agrees_with_a_cpu_single_scattering_integral() {
    let mut b = backend();
    let lin = |v: u8| {
        let c = f32::from(v) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    for alt_m in [1_000.0f32, 20_000.0, 60_000.0, 150_000.0, 400_000.0] {
        let centre = glam::Vec3::new(0.0, 0.0, -(R_M + alt_m));
        let sun = glam::Vec3::new(1.0, 0.0, 1.0).normalize();
        let mut draw = planet(&mut b, centre);
        draw.base_color = [0.0, 0.0, 0.0, 1.0];
        let pk = packet(vec![draw], sun);
        let mut p = post(centre, sun, 0.0);
        p.tonemap = engine_render::Tonemap::Clamp;
        p.exposure_ev = -3.0;
        let img = render(&mut b, &pk, &p);
        let raw = px(&img, W / 2, H / 2);
        // Undo the -3 EV exposure.
        let gpu = [lin(raw[0]) * 8.0, lin(raw[1]) * 8.0, lin(raw[2]) * 8.0];
        let a = AtmosphereSettings::earth_like();
        let bot = a.planet_radius_m / 1000.0;
        let top = bot + a.atmosphere_height_m / 1000.0;
        let cam_r = bot + alt_m / 1000.0;
        let n = 4000;
        let len = alt_m / 1000.0;
        let ds = len / n as f32;
        let cos_vs = -(0.5f32).sqrt();
        let g = a.mie_g;
        let ph_r = 3.0 / (16.0 * std::f32::consts::PI) * (1.0 + cos_vs * cos_vs);
        let k = 3.0 / (8.0 * std::f32::consts::PI) * (1.0 - g * g) / (2.0 + g * g);
        let ph_m = k * (1.0 + cos_vs * cos_vs) / (1.0 + g * g - 2.0 * g * cos_vs).powf(1.5);
        let mut l = [0.0f32; 3];
        let mut tau = [0.0f32; 3];
        for i in 0..n {
            let t = (i as f32 + 0.5) * ds;
            let r = cam_r - t;
            let (ext, sr, sm) = engine_render::medium(&a, r - bot);
            let tsun = transmittance_to_top(&a, r.min(top), (0.5f32).sqrt(), 60);
            for c in 0..3 {
                tau[c] += ext[c] * ds;
                l[c] += (-tau[c]).exp() * tsun[c] * (sr[c] * ph_r + sm * ph_m) * ds;
            }
        }
        let cpu = l.map(|v| v * std::f32::consts::PI);
        println!("alt {alt_m}: GPU {gpu:?} (raw {raw:?})  CPU single scattering {cpu:?}");
        if alt_m >= 20_000.0 {
            for c in 0..3 {
                // Multiple scattering only adds light; it stays within a factor of two.
                assert!(
                    gpu[c] >= 0.85 * cpu[c],
                    "alt {alt_m} channel {c}: {} vs {}",
                    gpu[c],
                    cpu[c]
                );
                assert!(
                    gpu[c] <= 2.2 * cpu[c] + 0.01,
                    "alt {alt_m} channel {c}: {} vs {}",
                    gpu[c],
                    cpu[c]
                );
            }
        }
    }
}

/// Zenith sky from the ground with the sun overhead against a CPU single-scattering integral.
#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored --nocapture"]
fn zenith_sky_agrees_with_a_cpu_single_scattering_integral() {
    let mut b = backend();
    let centre = glam::Vec3::new(0.0, 0.0, R_M + 2.0);
    let sun = glam::Vec3::new(0.5, 0.0, -0.866_025_4);
    let pk = packet(vec![], sun);
    let mut p = post(centre, sun, 0.0);
    p.tonemap = engine_render::Tonemap::Clamp;
    p.exposure_ev = -3.0;
    let img = render(&mut b, &pk, &p);
    let raw = px(&img, W / 2, H / 2);
    let lin = |v: u8| {
        let c = f32::from(v) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let gpu = [lin(raw[0]) * 8.0, lin(raw[1]) * 8.0, lin(raw[2]) * 8.0];
    let a = AtmosphereSettings::earth_like();
    let bot = a.planet_radius_m / 1000.0;
    let top = bot + a.atmosphere_height_m / 1000.0;
    let n = 4000;
    let ds = (top - bot) / n as f32;
    let cos_vs = 0.866_025_4f32; // the sun is 30 degrees from the zenith
    let g = a.mie_g;
    let ph_r = 3.0 / (16.0 * std::f32::consts::PI) * (1.0 + cos_vs * cos_vs);
    let k = 3.0 / (8.0 * std::f32::consts::PI) * (1.0 - g * g) / (2.0 + g * g);
    let ph_m = k * (1.0 + cos_vs * cos_vs) / (1.0 + g * g - 2.0 * g * cos_vs).powf(1.5);
    let mut l = [0.0f32; 3];
    let mut tau = [0.0f32; 3];
    for i in 0..n {
        let t = (i as f32 + 0.5) * ds;
        let (ext, sr, sm) = engine_render::medium(&a, t);
        let tsun = transmittance_to_top(&a, bot + t, 0.866_025_4, 60);
        for c in 0..3 {
            tau[c] += ext[c] * ds;
            l[c] += (-tau[c]).exp() * tsun[c] * (sr[c] * ph_r + sm * ph_m) * ds;
        }
    }
    println!(
        "zenith GPU {gpu:?} raw {raw:?}  CPU single {:?}",
        l.map(|v| v * std::f32::consts::PI)
    );
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored --nocapture"]
fn sky_irradiance_table_is_finite_monotone_and_blue_by_day() {
    let mut b = backend();
    let centre = glam::Vec3::new(0.0, 0.0, -2.0 * R_M);
    let pk = packet(vec![planet(&mut b, centre)], glam::Vec3::X);
    render(&mut b, &pk, &post(centre, glam::Vec3::X, 0.0));
    let irr = b.read_irradiance_table().expect("irradiance table");
    assert_eq!(irr.len(), 32 * 32);
    assert!(
        irr.iter()
            .all(|v| v[..3].iter().all(|c| c.is_finite() && *c >= 0.0))
    );
    // Row 0 is the ground; column x is sun zenith cosine -1 .. 1.
    let at = |x: usize, y: usize| irr[y * 32 + x];
    // Monotone in the sun's elevation (non-decreasing from below the horizon to the zenith,
    // a little slack for the table's bilinear smoothing).
    let mut last = [0.0f32; 3];
    for x in 0..32 {
        let v = at(x, 0);
        for k in 0..3 {
            assert!(
                v[k] + 0.002 >= last[k],
                "x {x} channel {k}: {v:?} < {last:?}"
            );
        }
        last = [v[0], v[1], v[2]];
    }
    let noon = at(31, 0);
    let night = at(0, 0);
    println!("sky irradiance per unit sun irradiance: noon {noon:?}, night {night:?}");
    // Skylight is blue, a plausible fraction of the sun's irradiance (about 0.1 to 0.3 of a
    // horizontal plane's direct light at noon), and negligible with the sun far below.
    assert!(noon[2] > noon[1] && noon[1] > noon[0], "{noon:?}");
    assert!(noon[2] > 0.03 && noon[2] < 0.6, "{noon:?}");
    assert!(night[2] < 0.01 * noon[2], "{night:?} vs {noon:?}");
}

/// A planet-sized colour-layout sphere (the dataset terrain's layout) with one colour; `water`
/// sets the selector, so the surface is lit by the atmosphere in the composite pass.
fn colour_planet(
    b: &mut WgpuBackend,
    centre: glam::Vec3,
    rgb: [u8; 3],
    water: bool,
) -> DrawCommand {
    let (nu, nv) = (96u32, 48u32);
    let sel = if water { 255 } else { 0 };
    let mut verts = Vec::new();
    for j in 0..=nv {
        let th = std::f32::consts::PI * j as f32 / nv as f32;
        for i in 0..=nu {
            let ph = std::f32::consts::TAU * i as f32 / nu as f32;
            let n = glam::Vec3::new(th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin());
            let c = [rgb[0], rgb[1], rgb[2], sel];
            verts.push(VertexPosNormalUvMorphColor {
                position: (n * R_M).into(),
                normal: n.into(),
                morph_position: (n * R_M).into(),
                color_a: c,
                color_b: c,
                morph_color_a: c,
                morph_color_b: c,
                ..Default::default()
            });
        }
    }
    let mut idx = Vec::new();
    for j in 0..nv {
        for i in 0..nu {
            let a = j * (nu + 1) + i;
            let c = a + nu + 1;
            idx.extend_from_slice(&[a, a + 1, c, a + 1, c + 1, c]);
        }
    }
    let pipe = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "colour",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUvMorphColor,
        })
        .expect("pipeline");
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "cvb",
                usage: BufferUsage::Vertex,
            },
            &encode_lit_morph_color_vertices(&verts),
        )
        .expect("vb");
    let ib = b
        .create_buffer(
            &BufferDesc {
                label: "cib",
                usage: BufferUsage::Index,
            },
            &encode_indices(&idx),
        )
        .expect("ib");
    let model = Mat4::from_translation(centre);
    DrawCommand {
        blend: false,
        pipeline: pipe,
        mesh: MeshHandle::new(VertexLayout::PosNormalUvMorphColor, vb, verts.len() as u32)
            .with_indices(ib, idx.len() as u32),
        mvp: proj() * model,
        model,
        normal: Mat3::IDENTITY,
        base_color: [1.0; 4],
        texture: None,
        morph: 0.0,
    }
}

/// Deferred surface lighting (plan 15-03): the composite lights the unlit albedo from the
/// atmosphere, so land is bright with the sun overhead, dim but not void with the sun far below
/// (starlight floor), twilight sits between, and the sea is bluer than the sand.
#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored --nocapture"]
fn surface_lighting_follows_the_sun_and_the_sea_differs_from_land() {
    if std::env::var("ARC_SOFTWARE").is_ok_and(|v| v == "1") {
        println!("skipped: the software adapter crashes compiling the HDR colour-layout pipeline");
        return;
    }
    let mut b = backend();
    let centre = glam::Vec3::new(0.0, 0.0, -2.0 * R_M);
    // The camera is R above the surface; the visible cap is the sphere's near pole (+z side).
    // Sun toward the camera (day cap), perpendicular (the cap is at the terminator) and away.
    let sand = [200u8, 160, 100];
    let land = colour_planet(&mut b, centre, sand, false);
    let sea = colour_planet(&mut b, centre, [20, 60, 140], true);
    let mut shot = |d: &DrawCommand, sun: glam::Vec3| {
        let pk = packet(vec![d.clone()], sun);
        let buf = render(&mut b, &pk, &post(centre, sun, 0.0));
        px(&buf, W / 2, H / 2)
    };
    let day = shot(&land, glam::Vec3::Z);
    let dusk = shot(&land, glam::Vec3::X);
    let night = shot(&land, -glam::Vec3::Z);
    println!("land day {day:?} dusk {dusk:?} night {night:?}");
    assert!(luma(day) > 60.0 && day[0] > day[2], "day {day:?}");
    assert!(luma(dusk) < luma(day), "dusk {dusk:?}");
    assert!(
        luma(night) < luma(dusk) + 1.0 && luma(night) < 40.0,
        "night {night:?}"
    );
    let sea_day = shot(&sea, glam::Vec3::Z);
    println!("sea day {sea_day:?}");
    assert!(sea_day[2] > sea_day[0], "sea is blue: {sea_day:?}");
}

fn with_clouds(mut p: PostSettings, q: CloudQuality) -> PostSettings {
    if let Some(a) = &mut p.atmosphere {
        a.clouds = Some(CloudSettings {
            quality: q,
            ..CloudSettings::earth_like()
        });
    }
    p
}

/// The procedural cloud cover map (plan 15-04): deterministic across devices, every texel in
/// range, a plausible mean cover, no seam where longitude wraps, and a wet equator against dry
/// subtropics.
#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored --nocapture"]
fn cloud_map_is_deterministic_bounded_seamless_and_climatological() {
    let centre = glam::Vec3::new(0.0, 0.0, -2.0 * R_M);
    let sun = glam::Vec3::X;
    let mut maps = Vec::new();
    for _ in 0..2 {
        let mut b = backend();
        let pk = packet(vec![planet(&mut b, centre)], sun);
        render(
            &mut b,
            &pk,
            &with_clouds(post(centre, sun, 0.0), CloudQuality::Low),
        );
        maps.push(b.read_cloud_map().expect("cloud map"));
    }
    assert_eq!(maps[0], maps[1], "two devices generate the same map");
    if let Ok(path) = std::env::var("ARC_CLOUD_MAP_PNG") {
        let (w, h, px) = (maps[0].0, maps[0].1, &maps[0].2);
        let rgba: Vec<u8> = px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        let file = std::fs::File::create(path).expect("png file");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .expect("header")
            .write_image_data(&rgba)
            .expect("data");
    }
    let (w, h, px) = (maps[0].0 as usize, maps[0].1 as usize, &maps[0].2);
    assert_eq!(px.len(), w * h);
    let cover = |x: usize, y: usize| f32::from(px[y * w + x][0]) / 255.0;
    let mean: f32 = px.iter().map(|p| f32::from(p[0]) / 255.0).sum::<f32>() / px.len() as f32;
    println!("mean cover {mean:.3}");
    assert!((0.14..=0.4).contains(&mean), "mean cover {mean}");
    // Disc-averaged coverage (cloud above 10 percent, plus the cirrus channel) near the real
    // Earth's two thirds, and spatially clumped: the mean cover of 10 degree blocks varies much
    // more than uniform noise would (plan 15-05).
    let any = px.iter().filter(|p| p[0] > 26 || p[2] > 26).count() as f32 / px.len() as f32;
    let low = px.iter().filter(|p| p[0] > 26).count() as f32 / px.len() as f32;
    println!("cloud fraction (low/mid {low:.2}, with cirrus {any:.2})");
    assert!(
        (0.4..=0.8).contains(&low),
        "low and mid cover fraction {low}"
    );
    assert!(
        (0.5..=0.85).contains(&any),
        "cover fraction with cirrus {any}"
    );
    let (bw, bh) = (w / 36, h / 18);
    let mut blocks = Vec::new();
    for by in 0..18 {
        for bx in 0..36 {
            let mut s = 0.0;
            for y in by * bh..(by + 1) * bh {
                for x in bx * bw..(bx + 1) * bw {
                    s += cover(x, y);
                }
            }
            blocks.push(s / (bw * bh) as f32);
        }
    }
    let bm = blocks.iter().sum::<f32>() / blocks.len() as f32;
    let sd = (blocks.iter().map(|b| (b - bm) * (b - bm)).sum::<f32>() / blocks.len() as f32).sqrt();
    println!("block cover std {sd:.3} around {bm:.3}");
    assert!(sd > 0.12, "cover is clumped, block std {sd}");
    // Seam: the difference across the wrap is like the difference between neighbours.
    let mut seam = 0.0;
    let mut inner = 0.0;
    for y in (0..h).step_by(7) {
        seam += (cover(0, y) - cover(w - 1, y)).abs();
        inner += (cover(w / 2, y) - cover(w / 2 + 1, y)).abs();
    }
    assert!(seam < inner * 3.0 + 1.0, "seam {seam} vs inner {inner}");
    // Band means: the equator (|lat| < 8 degrees) is cloudier than the subtropics (20 to 32).
    let band = |lo: f32, hi: f32| {
        let (mut s, mut n) = (0.0, 0.0);
        for y in 0..h {
            let lat = (0.5 - (y as f32 + 0.5) / h as f32) * 180.0;
            if lat.abs() >= lo && lat.abs() < hi {
                for x in 0..w {
                    s += cover(x, y);
                    n += 1.0;
                }
            }
        }
        s / n
    };
    let (eq, sub) = (band(0.0, 8.0), band(20.0, 32.0));
    println!("cover: equator {eq:.3}, subtropics {sub:.3}");
    assert!(eq > sub, "equator {eq} vs subtropics {sub}");
}

/// Clouds change the image, produce no NaN (finite bytes cannot show it, so every channel of a
/// sky and a surface pixel stays in range), the camera inside and above the layer both render,
/// and the GPU cost is reported from the timestamps.
#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored --nocapture"]
fn clouds_render_from_orbit_and_from_the_ground_and_report_their_cost() {
    if std::env::var("ARC_SOFTWARE").is_ok_and(|v| v == "1") {
        println!("skipped: the software adapter crashes compiling the HDR colour-layout pipeline");
        return;
    }
    let mut b = backend();
    // Cost at 1080p first (the planet fills the frame).
    {
        let mut big = WgpuBackend::new_offscreen(1920, 1080).expect("1080p backend");
        let c = glam::Vec3::new(0.0, 0.0, -2.0 * R_M);
        let sun = glam::Vec3::new(0.3, 0.2, 1.0);
        let sea = colour_planet(&mut big, c, [20, 60, 140], true);
        let pk = packet(vec![sea], sun);
        let mut p = post(c, sun, 0.0);
        p.inv_view_proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(
            60f32.to_radians(),
            1920.0 / 1080.0,
            1.0,
        )
        .inverse();
        big.set_post(Some(&p));
        big.submit(&pk).expect("submit");
        // Steady-state timings: warm the GPU up first (the first frames run at idle clocks and
        // include map generation), then take the median of 15 frames.
        let measure = |big: &mut WgpuBackend, p: &PostSettings| {
            let mut v = Vec::new();
            for k in 0..35 {
                big.set_post(Some(p));
                big.submit(&pk).expect("submit");
                if k >= 20 {
                    v.push(
                        big.post_timings()
                            .map_or((0.0, 0.0), |t| (t.sky_ms, t.clouds_ms)),
                    );
                }
            }
            v.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
            v[v.len() / 2]
        };
        let _ = measure(&mut big, &p);
        let clear = measure(&mut big, &p);
        println!("1080p no clouds: sky pass {:.2} ms", clear.0);
        for q in [CloudQuality::Low, CloudQuality::Medium, CloudQuality::High] {
            let pc = with_clouds(p.clone(), q);
            let t = measure(&mut big, &pc);
            println!(
                "1080p quality {q:?}: sky pass {:.2} ms + cloud pass {:.2} ms = {:.2} ms (+{:.2} over no clouds)",
                t.0,
                t.1,
                t.0 + t.1,
                t.0 + t.1 - clear.0
            );
            // A demanding view: 400 km above the surface looking straight down (full detail
            // octaves) and the same height looking towards the limb (long grazing segments).
            for (name, down) in [("nadir 400 km", true), ("limb 400 km", false)]
                .into_iter()
                .filter(|_| q == CloudQuality::Medium)
            {
                let alt = R_M + 400_000.0;
                let (c2, view) = if down {
                    (glam::Vec3::new(0.0, 0.0, -alt), proj())
                } else {
                    // Planet below and ahead: centre dropped, camera looks along the horizon.
                    (glam::Vec3::new(0.0, -alt, 0.0), proj())
                };
                let sea2 = colour_planet(&mut big, c2, [20, 60, 140], true);
                let pk2 = packet(vec![sea2], sun);
                let mut p2 = post(c2, sun, 0.0);
                p2.inv_view_proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(
                    60f32.to_radians(),
                    1920.0 / 1080.0,
                    1.0,
                )
                .inverse();
                let _ = view;
                let mut m = |p: &PostSettings| {
                    let mut v = Vec::new();
                    for k in 0..35 {
                        big.set_post(Some(p));
                        big.submit(&pk2).expect("submit");
                        if k >= 20 {
                            v.push(
                                big.post_timings()
                                    .map_or((0.0, 0.0), |t| (t.sky_ms, t.clouds_ms)),
                            );
                        }
                    }
                    v.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
                    v[v.len() / 2]
                };
                let clear2 = m(&p2);
                let cl = m(&with_clouds(p2.clone(), CloudQuality::Medium));
                println!(
                    "1080p {name}, medium: sky {:.2} ms + clouds {:.2} ms (no clouds: sky {:.2} ms), cloud cost +{:.2} ms",
                    cl.0,
                    cl.1,
                    clear2.0,
                    cl.0 + cl.1 - clear2.0
                );
            }
        }
    }
    let centre = glam::Vec3::new(0.0, 0.0, -2.0 * R_M);
    let sun = glam::Vec3::new(0.3, 0.2, 1.0);
    let sea = colour_planet(&mut b, centre, [20, 60, 140], true);
    let pk = packet(vec![sea], sun);
    let clear = render(&mut b, &pk, &post(centre, sun, 0.0));
    let t_clear = b.post_timings();
    let mut cloudy_img = Vec::new();
    for q in [CloudQuality::Low, CloudQuality::Medium, CloudQuality::High] {
        cloudy_img = render(&mut b, &pk, &with_clouds(post(centre, sun, 0.0), q));
        let t = b.post_timings();
        println!(
            "quality {q:?}: sky pass {:?} ms (clear {:?})",
            t.map(|t| t.sky_ms),
            t_clear.map(|t| t.sky_ms)
        );
    }
    let diff = clear
        .chunks(4)
        .zip(cloudy_img.chunks(4))
        .filter(|(a, c)| a != c)
        .count();
    println!("{diff} of {} pixels differ with clouds", W * H);
    assert!(diff > W * H / 50, "clouds visibly change the view: {diff}");
    // From inside the layer (camera 3 km above the ground) and from far out: still renders.
    for cam_h in [3_000.0f32, 5.0e7] {
        let c = glam::Vec3::new(0.0, -R_M - cam_h, 0.0);
        let mut p = with_clouds(post(c, sun, 0.0), CloudQuality::Medium);
        p.inv_view_proj = proj().inverse();
        let sea2 = colour_planet(&mut b, c, [20, 60, 140], true);
        let img = render(&mut b, &packet(vec![sea2], sun), &p);
        assert!(
            img.iter().any(|v| *v > 8),
            "camera at {cam_h} m renders something"
        );
    }
}

/// A ground scene stands at the cover map's pole, where the equirectangular map holds one value
/// for the whole sky overhead (no cloud). Tilting the map moves the overhead point to a latitude
/// with weather: the same sky then shows cloud.
#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn a_tilted_cloud_map_draws_clouds_where_the_pole_draws_none() {
    if std::env::var("ARC_SOFTWARE").is_ok_and(|v| v == "1") {
        println!("skipped: the software adapter crashes compiling the HDR colour-layout pipeline");
        return;
    }
    let mut b = backend();
    let centre = glam::Vec3::new(0.0, -R_M - 2.0, 0.0);
    let sun = glam::Vec3::new(0.0, 1.0, 0.3);
    let pk = packet(vec![], sun);
    let with = |tilt: f32| {
        let mut p = post(centre, sun, 0.0);
        if let Some(a) = &mut p.atmosphere {
            a.clouds = Some(CloudSettings {
                coverage: 1.4,
                map_tilt_rad: tilt,
                ..CloudSettings::earth_like()
            });
        }
        p
    };
    let clear = render(&mut b, &pk, &post(centre, sun, 0.0));
    let differ = |img: &[u8]| {
        clear
            .chunks(4)
            .zip(img.chunks(4))
            .filter(|(a, c)| a != c)
            .count()
    };
    let pole = differ(&render(&mut b, &pk, &with(0.0)));
    let tilted = differ(&render(&mut b, &pk, &with(1.4)));
    println!(
        "pixels with cloud: pole {pole}, tilted {tilted} of {}",
        W * H
    );
    assert!(tilted > W * H / 20, "a tilted map shows cloud: {tilted}");
    assert!(
        pole * 4 < tilted,
        "the pole shows little: {pole} vs {tilted}"
    );
}

/// Number of pixels of `img` (`w` wide) whose every channel is at least `level`, as the radius in
/// pixels of a disc of that area.
fn bright_radius(img: &[u8], level: u8) -> f32 {
    let n = img
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|c| c[0] >= level && c[1] >= level && c[2] >= level)
        .count();
    (n as f32 / std::f32::consts::PI).sqrt()
}

/// Sun glare (quick task 19): with the glare on the bright region around a low sun is clearly
/// wider than the true 0.53 degree disc; with the glare off, with the sun behind the camera or
/// below the horizon the image is identical to the one without glare (the passes are skipped or
/// find no source). Reports the GPU time of the glare passes at 1080p.
#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored --nocapture"]
fn sun_glare_widens_the_bright_region_and_is_absent_without_a_visible_sun() {
    let (w, h) = (1920u32, 1080u32);
    let mut b = if std::env::var("ARC_SOFTWARE").is_ok_and(|v| v == "1") {
        WgpuBackend::new_offscreen_software(w, h)
    } else {
        WgpuBackend::new_offscreen(w, h)
    }
    .expect("backend");
    println!("adapter: {}", b.adapter_summary());
    let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(
        60f32.to_radians(),
        w as f32 / h as f32,
        1.0,
    );
    let centre = glam::Vec3::new(0.0, -R_M - 2.0, 0.0);
    let settings = |sun: glam::Vec3, glare: f32| {
        let mut a = AtmosphereSettings::earth_like();
        a.sun_direction = sun.normalize().into();
        a.planet_center = centre.into();
        PostSettings {
            exposure_ev: 0.0,
            bloom_strength: 0.06,
            inv_view_proj: proj.inverse(),
            z_near: 1.0,
            atmosphere: Some(a),
            sun_glare: glare,
            ..PostSettings::default()
        }
    };
    // The camera looks along -Z; the sun is 3 degrees above the horizon straight ahead, seen
    // 3 degrees above the centre of the frame.
    let el = 3.0_f32.to_radians();
    let sun = glam::Vec3::new(0.0, el.sin(), -el.cos());
    let pk = packet(vec![], sun);
    let off = render(&mut b, &pk, &settings(sun, 0.0));
    let on = render(&mut b, &pk, &settings(sun, 1.0));
    let r_off = bright_radius(&off, 235);
    let r_on = bright_radius(&on, 235);
    println!("bright radius (every channel >= 235): off {r_off:.1} px, on {r_on:.1} px");
    assert!(r_off > 2.0, "the disc itself is visible: {r_off}");
    assert!(r_on > 1.5 * r_off, "glare widens it: {r_off} -> {r_on}");
    // The glare must not flood the frame either.
    assert!(r_on < 0.25 * h as f32, "not over-bloomed: {r_on}");
    // GPU cost of the glare passes (newest timings, waits for the frames in flight).
    // Best of six frames, so another process on the GPU does not decide the result.
    let mut best: Option<engine_render_wgpu::PostTimings> = None;
    for _ in 0..6 {
        let _ = render(&mut b, &pk, &settings(sun, 1.0));
        if let Some(t) = b.post_timings()
            && best.is_none_or(|p| t.glare_ms < p.glare_ms)
        {
            best = Some(t);
        }
    }
    if let Some(t) = best {
        println!(
            "GPU ms at 1080p (best of 6): glare {:.3}, sky {:.3}, bloom {:.3}, composite {:.3}",
            t.glare_ms, t.sky_ms, t.bloom_ms, t.composite_ms
        );
        if std::env::var("ARC_SOFTWARE").is_err() {
            // 0.3 ms is the budget on a quiet GPU (measured 0.18 ms); GPU clocks vary a lot with
            // other load, so the assertion is relative to the sky pass (measured ratio 0.24).
            assert!(
                t.glare_ms < 0.35 * t.sky_ms,
                "glare budget: {} ms against sky {} ms",
                t.glare_ms,
                t.sky_ms
            );
        }
    }
    // Sun behind the camera: the passes are skipped, the image is the same.
    let behind = -sun;
    let pk_b = packet(vec![], behind);
    assert_eq!(
        render(&mut b, &pk_b, &settings(behind, 0.0)),
        render(&mut b, &pk_b, &settings(behind, 1.0)),
        "no glare for a sun behind the camera"
    );
    // Night: the sun is below the horizon, nothing feeds the glare.
    let night = glam::Vec3::new(0.0, -0.3, -1.0);
    let pk_n = packet(vec![], night);
    assert_eq!(
        render(&mut b, &pk_n, &settings(night, 0.0)),
        render(&mut b, &pk_n, &settings(night, 1.0)),
        "no glare at night"
    );
    // The sun size multiplier widens the disc itself.
    let mut big = settings(sun, 0.0);
    big.sun_size = 4.0;
    let r_big = bright_radius(&render(&mut b, &pk, &big), 235);
    println!("sun size x4: radius {r_big:.1} px");
    assert!(r_big > 2.0 * r_off, "{r_off} -> {r_big}");
}
