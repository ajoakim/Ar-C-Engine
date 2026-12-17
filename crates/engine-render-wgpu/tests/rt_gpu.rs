//! Ray-traced shadows through the whole backend (ADR-0029): a planet-sized sphere lit at 45 degrees
//! with a plate floating 300 km above it. The plate's shadow falls on a strip of the sphere that the
//! plate does not cover in the view. With ray tracing on that strip is dark; without it, lit.
//!
//! Skips cleanly (prints a line, returns) unless the build has the `raytracing` feature
//! (`cargo test -p engine-render-wgpu --features raytracing --test rt_gpu -- --nocapture`) and a
//! hardware adapter reports ray query, so software-adapter CI is unaffected.

use engine_render::{
    AtmosphereSettings, BufferDesc, BufferUsage, DirectionalLight, DistanceFog, DrawCommand,
    FramePacket, Mat3, Mat4, MeshHandle, PassPacket, PipelineDesc, PostSettings,
    RayTracingSettings, RenderBackend, ShaderId, TextureId, VertexLayout,
    VertexPosNormalUvMorphColor, encode_indices, encode_lit_morph_color_vertices,
};
use engine_render_wgpu::WgpuBackend;

const W: usize = 128;
const H: usize = 96;
const R_M: f32 = 6_371_000.0;

fn proj() -> Mat4 {
    glam::camera::rh::proj::directx::perspective_infinite_reverse(
        60f32.to_radians(),
        W as f32 / H as f32,
        1.0,
    )
}

/// Sand-coloured land vertex (selector 0 = land; colour layout lit by the deferred step).
fn colour_vertex(position: [f32; 3], normal: [f32; 3]) -> VertexPosNormalUvMorphColor {
    let c = [200, 160, 100, 0];
    VertexPosNormalUvMorphColor {
        position,
        normal,
        morph_position: position,
        color_a: c,
        color_b: c,
        morph_color_a: c,
        morph_color_b: c,
        ..Default::default()
    }
}

fn lit_draw(
    b: &mut WgpuBackend,
    verts: &[VertexPosNormalUvMorphColor],
    idx: &[u32],
    model: Mat4,
) -> DrawCommand {
    let pipe = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUvMorphColor,
        })
        .expect("pipeline");
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "vb",
                usage: BufferUsage::Vertex,
            },
            &encode_lit_morph_color_vertices(verts),
        )
        .expect("vb");
    let ib = b
        .create_buffer(
            &BufferDesc {
                label: "ib",
                usage: BufferUsage::Index,
            },
            &encode_indices(idx),
        )
        .expect("ib");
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

fn sphere(b: &mut WgpuBackend, centre: glam::Vec3) -> DrawCommand {
    let (nu, nv) = (96u32, 48u32);
    let mut verts = Vec::new();
    for j in 0..=nv {
        let th = std::f32::consts::PI * j as f32 / nv as f32;
        for i in 0..=nu {
            let ph = std::f32::consts::TAU * i as f32 / nu as f32;
            let n = glam::Vec3::new(th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin());
            verts.push(colour_vertex((n * R_M).into(), n.into()));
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
    lit_draw(b, &verts, &idx, Mat4::from_translation(centre))
}

/// A square plate in the local x-y plane, `half` metres from its centre to an edge.
fn plate(b: &mut WgpuBackend, centre: glam::Vec3, half: f32) -> DrawCommand {
    let v = |x: f32, y: f32| colour_vertex([x, y, 0.0], [0.0, 0.0, 1.0]);
    let verts = [
        v(-half, -half),
        v(half, -half),
        v(half, half),
        v(-half, half),
    ];
    lit_draw(
        b,
        &verts,
        &[0, 1, 2, 0, 2, 3],
        Mat4::from_translation(centre),
    )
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

fn post(centre: glam::Vec3, sun_to: glam::Vec3, rt: Option<RayTracingSettings>) -> PostSettings {
    let mut a = AtmosphereSettings::earth_like();
    a.sun_direction = sun_to.normalize().into();
    a.planet_center = centre.into();
    PostSettings {
        exposure_ev: 0.0,
        bloom_strength: 0.0,
        stars: 0.0,
        inv_view_proj: proj().inverse(),
        z_near: 1.0,
        atmosphere: Some(a),
        ray_tracing: rt,
        ..PostSettings::default()
    }
}

fn luma(buf: &[u8], x: usize, y: usize) -> f32 {
    let i = (y * W + x) * 4;
    0.2126 * f32::from(buf[i]) + 0.7152 * f32::from(buf[i + 1]) + 0.0722 * f32::from(buf[i + 2])
}

#[test]
fn a_plate_casts_a_ray_traced_shadow_on_the_sphere_below_it() {
    let mut b = match WgpuBackend::new_offscreen_ray_tracing(W as u32, H as u32) {
        Ok(b) => b,
        Err(e) => {
            println!("skipped: {e}");
            return;
        }
    };
    println!("adapter: {}", b.adapter_summary());
    assert!(b.ray_tracing_active());
    let centre = glam::Vec3::new(0.0, 0.0, -2.0 * R_M);
    let sun_to = glam::Vec3::new(1.0, 0.0, 1.0).normalize();
    let ground = sphere(&mut b, centre);
    // 300 km above the near pole (surface at z = -R_M), spanning x in [0, 6000 km].
    let roof = plate(&mut b, glam::Vec3::new(3.0e6, 0.0, -R_M + 3.0e5), 3.0e6);
    let pk = packet(vec![ground, roof], sun_to);
    let mut shot = |rt| {
        b.set_post(Some(&post(centre, sun_to, rt)));
        b.submit(&pk).expect("submit");
        b.read_offscreen_rgba8().expect("readback")
    };
    let off = shot(None);
    let on = shot(Some(RayTracingSettings {
        shadows: true,
        ambient_occlusion: false,
        reflections: false,
        ..RayTracingSettings::all()
    }));
    // Pixel size at 6371 km with a 60 degree field of view is about 57 km: the shadow strip is
    // x in [-300, 0] km, i.e. columns 59 to 63 (the plate covers x >= 0 in the view).
    let strip = (60usize, H / 2);
    let lit = (40usize, H / 2);
    let (s_off, l_off) = (luma(&off, strip.0, strip.1), luma(&off, lit.0, lit.1));
    let (s_on, l_on) = (luma(&on, strip.0, strip.1), luma(&on, lit.0, lit.1));
    println!("raster strip {s_off} lit {l_off}; ray traced strip {s_on} lit {l_on}");
    assert!(l_off > 20.0, "the sphere is lit: {l_off}");
    assert!((l_on - l_off).abs() < 0.1 * l_off, "lit pixel unchanged");
    assert!(
        s_on < 0.7 * s_off,
        "strip in shadow: {s_on} vs {s_off} without rays"
    );
    let st = b.rt_stats().expect("stats");
    assert_eq!(st.instances, 2);
    assert!(st.blas_count >= 2);
}

#[test]
fn shadow_distance_cap_and_ray_count_tokens() {
    let Ok(mut b) = WgpuBackend::new_offscreen_ray_tracing(W as u32, H as u32) else {
        println!("skipped: no ray tracing adapter");
        return;
    };
    let centre = glam::Vec3::new(0.0, 0.0, -2.0 * R_M);
    let sun_to = glam::Vec3::new(1.0, 0.0, 1.0).normalize();
    let ground = sphere(&mut b, centre);
    let roof = plate(&mut b, glam::Vec3::new(3.0e6, 0.0, -R_M + 3.0e5), 3.0e6);
    let pk = packet(vec![ground, roof], sun_to);
    let mut shot = |mode: &str| {
        b.set_post(Some(&post(
            centre,
            sun_to,
            RayTracingSettings::from_mode(mode),
        )));
        b.submit(&pk).expect("submit");
        b.read_offscreen_rgba8().expect("readback")
    };
    let off = shot("off");
    let base = shot("shadows");
    // The camera sits at the origin, the strip about 6371 km away: a 20000 km cap keeps every
    // shadow ray, a 5000 km cap drops the strip's.
    let far = shot("shadows,shadow_km=20000");
    let near = shot("shadows,shadow_km=5000");
    let one = shot("shadows,shadow_rays=1");
    let strip = (60usize, H / 2);
    let l = |img: &[u8]| luma(img, strip.0, strip.1);
    println!(
        "strip: raster {} base {} far cap {} near cap {} one ray {}",
        l(&off),
        l(&base),
        l(&far),
        l(&near),
        l(&one)
    );
    assert_eq!(base, shot("shadows"), "no new token: reproducible");
    assert_eq!(far, base, "a cap beyond the shadow changes nothing");
    assert!(l(&base) < 0.7 * l(&off), "strip in shadow");
    assert!(
        (l(&near) - l(&off)).abs() < 0.1 * l(&off),
        "a cap nearer than the strip leaves it lit"
    );
    assert!(
        l(&one) < 0.7 * l(&off),
        "one shadow ray still darkens the strip"
    );
}

#[test]
fn half_resolution_shadows_match_full_resolution_away_from_edges() {
    let Ok(mut b) = WgpuBackend::new_offscreen_ray_tracing(W as u32, H as u32) else {
        println!("skipped: no ray tracing adapter");
        return;
    };
    let centre = glam::Vec3::new(0.0, 0.0, -2.0 * R_M);
    let sun_to = glam::Vec3::new(1.0, 0.0, 1.0).normalize();
    let ground = sphere(&mut b, centre);
    let roof = plate(&mut b, glam::Vec3::new(3.0e6, 0.0, -R_M + 3.0e5), 3.0e6);
    let pk = packet(vec![ground, roof], sun_to);
    let mut shot = |mode: &str| {
        b.set_post(Some(&post(
            centre,
            sun_to,
            RayTracingSettings::from_mode(mode),
        )));
        b.submit(&pk).expect("submit");
        b.read_offscreen_rgba8().expect("readback")
    };
    let full = shot("shadows");
    let half = shot("shadows,shadow_half");
    assert_eq!(full, shot("shadows"), "flag off: unchanged");
    // Odd columns and rows are interpolated, so the strip's edges cannot be bit-equal.
    assert_ne!(full, half, "the half-resolution path runs");
    let rows = H / 2 - 8..H / 2 + 8;
    let mean = |img: &[u8], cols: std::ops::RangeInclusive<usize>| {
        let mut s = 0.0;
        let mut n = 0.0;
        for y in rows.clone() {
            for x in cols.clone() {
                s += luma(img, x, y);
                n += 1.0;
            }
        }
        s / n
    };
    // A real bilinear upsample puts an odd column between its two even (traced) neighbours where
    // they differ; block replication (e.g. a saturated distance channel at 6371 km) copies one.
    let mut between = 0;
    for y in (H / 2 - 8..H / 2 + 8).step_by(2) {
        for x in (41..90).step_by(2) {
            let (l, r, h) = (
                luma(&full, x - 1, y),
                luma(&full, x + 1, y),
                luma(&half, x, y),
            );
            if (l - r).abs() > 20.0 && (h - l).abs() > 3.0 && (h - r).abs() > 3.0 {
                between += 1;
            }
        }
    }
    println!("interpolated edge pixels: {between}");
    assert!(between > 0, "odd columns are interpolated, not replicated");
    let (sf, sh) = (mean(&full, 59..=63), mean(&half, 59..=63));
    println!("strip mean: full {sf} half {sh}");
    assert!(
        (sh - sf).abs() < 0.1 * sf,
        "strip shadow kept at half resolution"
    );
    // Away from the strip edges (lit sphere, the limb that faces away from the sun, the plate):
    // equal within 2 luma.
    let mut worst = 0.0f32;
    for y in rows.clone() {
        for x in (14..=54).chain(70..=120) {
            worst = worst.max((luma(&full, x, y) - luma(&half, x, y)).abs());
        }
    }
    println!("worst away from edges: {worst}");
    assert!(worst < 2.0, "away from edges: {worst}");
    // The strip pixels next to the lit plate edge (a 300 km depth step): no bleed of the lit
    // plate into the shadowed sphere.
    let mut edge = 0.0f32;
    for y in rows {
        for x in 62..=63 {
            edge = edge.max((luma(&full, x, y) - luma(&half, x, y)).abs());
        }
    }
    println!("worst at the depth edge: {edge}");
    assert!(edge < 8.0, "depth edge: {edge}");
}

#[test]
fn ray_tracing_off_is_unchanged_and_unavailable_builds_fall_back() {
    // On any adapter: a backend without ray tracing ignores the settings and renders the raster
    // frame (the settings only reach the shaders as zero flags).
    let Ok(mut b) = WgpuBackend::new_offscreen(W as u32, H as u32) else {
        println!("skipped: no adapter");
        return;
    };
    assert!(!b.ray_tracing_active());
    let centre = glam::Vec3::new(0.0, 0.0, -2.0 * R_M);
    let sun_to = glam::Vec3::new(1.0, 0.0, 1.0).normalize();
    let ground = sphere(&mut b, centre);
    let pk = packet(vec![ground], sun_to);
    let mut shot = |rt| {
        b.set_post(Some(&post(centre, sun_to, rt)));
        b.submit(&pk).expect("submit");
        b.read_offscreen_rgba8().expect("readback")
    };
    let plain = shot(None);
    let asked = shot(Some(RayTracingSettings::all()));
    assert_eq!(plain, asked, "unavailable ray tracing falls back to raster");
}

#[test]
fn an_rt_only_plate_shadows_but_is_never_rasterised() {
    let Ok(mut b) = WgpuBackend::new_offscreen_ray_tracing(W as u32, H as u32) else {
        println!("skipped: no ray tracing adapter");
        return;
    };
    let centre = glam::Vec3::new(0.0, 0.0, -2.0 * R_M);
    let sun_to = glam::Vec3::new(1.0, 0.0, 1.0).normalize();
    let ground = sphere(&mut b, centre);
    let roof = plate(&mut b, glam::Vec3::new(3.0e6, 0.0, -R_M + 3.0e5), 3.0e6);
    let alone = packet(vec![ground.clone()], sun_to);
    let mut hidden = packet(vec![ground.clone()], sun_to);
    hidden.rt_only_draws = vec![roof.clone()];
    let rt = Some(RayTracingSettings {
        shadows: true,
        ambient_occlusion: false,
        reflections: false,
        ..RayTracingSettings::all()
    });
    let mut shot = |pk: &FramePacket, rt| {
        b.set_post(Some(&post(centre, sun_to, rt)));
        b.submit(pk).expect("submit");
        b.read_offscreen_rgba8().expect("readback")
    };
    let off_alone = shot(&alone, None);
    let off_hidden = shot(&hidden, None);
    assert_eq!(off_alone, off_hidden, "RT off ignores RT-only draws");
    let on_alone = shot(&alone, rt);
    let on_hidden = shot(&hidden, rt);
    let (lit, strip) = ((40usize, H / 2), (60usize, H / 2));
    println!(
        "strip: sphere alone {} rt-only plate {}",
        luma(&on_alone, strip.0, strip.1),
        luma(&on_hidden, strip.0, strip.1)
    );
    assert!(luma(&on_hidden, strip.0, strip.1) < 0.7 * luma(&off_alone, strip.0, strip.1));
    // The plate rasterised (a normal draw) differs from the RT-only one where it covers the sphere.
    let drawn = packet(vec![ground.clone(), roof.clone()], sun_to);
    let on_drawn = shot(&drawn, rt);
    let under = (90usize, H / 2);
    println!(
        "under plate: rt-only {} drawn {}",
        luma(&on_hidden, under.0, under.1),
        luma(&on_drawn, under.0, under.1)
    );
    assert_ne!(on_hidden, on_drawn, "the RT-only plate is not rasterised");
    assert!(luma(&on_hidden, under.0, under.1) < 0.7 * luma(&on_drawn, under.0, under.1));
    assert!((luma(&on_hidden, lit.0, lit.1) - luma(&on_alone, lit.0, lit.1)).abs() < 2.0);
    let st = b.rt_stats().expect("stats");
    assert_eq!(st.instances, 2);
}
