//! GPU readback tests for the HDR post chain (plan 15-01). They use the software adapter when
//! `ARC_SOFTWARE=1` (CI does; passes on WARP and lavapipe, Phase 81, ADR-0098) and the default one
//! otherwise; without an adapter they skip, or fail with `ARC_REQUIRE_ADAPTER=1`.

use engine_render::{
    BufferDesc, BufferUsage, DirectionalLight, DistanceFog, DrawCommand, FramePacket, Mat3, Mat4,
    MeshHandle, PassPacket, PipelineDesc, PostSettings, RenderBackend, ShaderId, TextureId,
    Tonemap, VertexLayout, VertexPosNormalUv, encode_indices, encode_lit_vertices,
};
use engine_render_wgpu::WgpuBackend;

const W: usize = 96;

fn backend() -> Option<WgpuBackend> {
    let made = if std::env::var("ARC_SOFTWARE").is_ok_and(|v| v == "1") {
        WgpuBackend::new_offscreen_software(W as u32, W as u32)
    } else {
        WgpuBackend::new_offscreen(W as u32, W as u32)
    };
    match made {
        Ok(b) => {
            println!("adapter: {}", b.adapter_summary());
            Some(b)
        }
        Err(e) => {
            assert!(
                !std::env::var("ARC_REQUIRE_ADAPTER").is_ok_and(|v| v == "1"),
                "no adapter: {e}"
            );
            println!("SKIP post_gpu: no adapter: {e}");
            None
        }
    }
}

/// A lit quad covering the left half of the screen, facing the light.
fn scene(b: &mut WgpuBackend) -> FramePacket {
    let pipe = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .expect("pipeline");
    let v = |x: f32, y: f32| VertexPosNormalUv {
        position: [x, y, 0.5],
        normal: [0.0, 0.0, 1.0],
        uv: [0.0, 0.0],
    };
    let verts = [v(-0.9, -0.5), v(-0.1, -0.5), v(-0.1, 0.5), v(-0.9, 0.5)];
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
            &encode_indices(&[0, 1, 2, 0, 2, 3]),
        )
        .expect("ib");
    FramePacket {
        frame_index: 0,
        light: DirectionalLight {
            direction: glam::Vec3::new(0.0, 0.0, -1.0),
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
            clear_color: [0.3, 0.1, 0.4, 1.0],
            clear_depth: 0.0,
            draws: vec![DrawCommand {
                blend: false,
                pipeline: pipe,
                mesh: MeshHandle::new(VertexLayout::PosNormalUv, vb, 4).with_indices(ib, 6),
                mvp: Mat4::IDENTITY,
                model: Mat4::IDENTITY,
                normal: Mat3::IDENTITY,
                base_color: [0.5, 0.5, 0.5, 1.0],
                texture: None,
                morph: 0.0,
            }],
        }],
        ..Default::default()
    }
}

fn post(ev: f32, bloom: f32, stars: f32) -> PostSettings {
    PostSettings {
        exposure_ev: ev,
        bloom_strength: bloom,
        stars,
        tonemap: Tonemap::Aces,
        // The scene is in clip space (mvp = identity): a projection whose inverse maps the
        // near plane to itself gives plausible directions for the star field.
        inv_view_proj: glam::camera::rh::proj::directx::perspective_infinite_reverse(1.0, 1.0, 0.1)
            .inverse(),
        ..PostSettings::default()
    }
}

fn px(buf: &[u8], x: usize, y: usize) -> [u8; 4] {
    let i = (y * W + x) * 4;
    [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
}

fn render(b: &mut WgpuBackend, p: &FramePacket, post: Option<&PostSettings>) -> Vec<u8> {
    b.set_post(post);
    b.submit(p).expect("submit");
    b.read_offscreen_rgba8().expect("readback")
}

#[test]
fn post_space_is_black_not_the_clear_colour_and_exposure_brightens() {
    let Some(mut b) = backend() else {
        return;
    };
    let p = scene(&mut b);
    let legacy = render(&mut b, &p, None);
    assert!(
        px(&legacy, 80, 48)[2] > 80,
        "legacy path keeps the clear colour"
    );
    let dark = render(&mut b, &p, Some(&post(-2.0, 0.0, 0.0)));
    let bright = render(&mut b, &p, Some(&post(1.0, 0.0, 0.0)));
    // Empty space: black, whatever the clear colour was.
    assert_eq!(&px(&dark, 80, 48)[..3], &[0, 0, 0]);
    assert_eq!(&px(&bright, 80, 48)[..3], &[0, 0, 0]);
    // The lit quad (albedo 0.5, ndl 1 -> radiance 0.5) is brighter at +1 EV than at -2 EV.
    let d = px(&dark, 20, 48);
    let br = px(&bright, 20, 48);
    println!("dark={d:?} bright={br:?}");
    assert!(br[0] > d[0] + 40, "{d:?} {br:?}");
    // Filmic curve: +1 EV of 0.5 (= 1.0) maps below white.
    assert!(br[0] < 250);
    assert_eq!(br[0], br[1]);
}

#[test]
fn post_stars_appear_in_space_only_and_are_finite() {
    let Some(mut b) = backend() else {
        return;
    };
    let p = scene(&mut b);
    let img = render(&mut b, &p, Some(&post(0.0, 0.0, 1.0)));
    let mut lit = 0;
    for y in 0..W {
        for x in (W / 2)..W {
            let c = px(&img, x, y);
            if c[0] > 40 || c[1] > 40 || c[2] > 40 {
                lit += 1;
            }
        }
    }
    println!("space pixels with a star: {lit}");
    assert!(lit > 0, "no stars");
    assert!(lit < W * W / 8, "stars must be sparse");
}

#[test]
fn post_bloom_spreads_light_past_the_edge_of_a_bright_surface() {
    let Some(mut b) = backend() else {
        return;
    };
    let p = scene(&mut b);
    let off = render(&mut b, &p, Some(&post(3.0, 0.0, 0.0)));
    let on = render(&mut b, &p, Some(&post(3.0, 0.5, 0.0)));
    // Just right of the quad's edge (x = 0.9 * 48 + 48 = ... quad ends at ndc -0.1 -> x ~ 43).
    let edge_off = px(&off, 46, 48);
    let edge_on = px(&on, 46, 48);
    println!("edge off={edge_off:?} on={edge_on:?}");
    assert_eq!(&edge_off[..3], &[0, 0, 0]);
    assert!(edge_on[0] > 0, "bloom should glow past the edge");
}

#[test]
fn post_off_after_on_restores_the_legacy_image_exactly() {
    let Some(mut b) = backend() else {
        return;
    };
    let p = scene(&mut b);
    let before = render(&mut b, &p, None);
    let _ = render(&mut b, &p, Some(&post(0.0, 0.1, 1.0)));
    let after = render(&mut b, &p, None);
    assert_eq!(before, after);
}

/// Automatic exposure (plan 15-05): a scene exposed far too dark is brought up by the adaptation
/// (more with every frame, never past the clamp), a scene already at the key is left alone, and
/// turning it off restores the fixed exposure.
#[test]
fn post_auto_exposure_brightens_dark_scenes_within_its_clamp() {
    use engine_render::AutoExposure;
    let Some(mut b) = backend() else {
        return;
    };
    let mut p = scene(&mut b);
    // A dim scene (mean radiance 0.01, a twentieth of the key).
    p.light.intensity = 0.02;
    let fixed = post(0.0, 0.0, 0.0);
    let off = render(&mut b, &p, Some(&fixed));
    let mut auto = fixed.clone();
    auto.auto_exposure = Some(AutoExposure {
        min_ev: -1.0,
        max_ev: 3.0,
        key: 0.2,
        adapt: 0.5,
        histogram: false,
    });
    let mut last = px(&off, 20, 48)[0];
    let first = {
        let img = render(&mut b, &p, Some(&auto));
        px(&img, 20, 48)[0]
    };
    for _ in 0..12 {
        let img = render(&mut b, &p, Some(&auto));
        let v = px(&img, 20, 48)[0];
        assert!(
            v + 1 >= first,
            "adaptation does not darken: {v} after {first}"
        );
        last = v;
    }
    println!(
        "fixed {} auto first {first} settled {last}",
        px(&off, 20, 48)[0]
    );
    assert!(
        last > px(&off, 20, 48)[0] + 30,
        "dark scene brightened: {} -> {last}",
        px(&off, 20, 48)[0]
    );
    // Clamp: with max 0 EV nothing is brightened.
    let mut capped = fixed.clone();
    capped.auto_exposure = Some(AutoExposure {
        min_ev: 0.0,
        max_ev: 0.0,
        key: 0.2,
        adapt: 1.0,
        histogram: false,
    });
    let img = render(&mut b, &p, Some(&capped));
    assert_eq!(
        px(&img, 20, 48)[0],
        px(&off, 20, 48)[0],
        "clamped to no change"
    );
    // Space stays black.
    let img = render(&mut b, &p, Some(&auto));
    assert_eq!(&px(&img, 80, 48)[..3], &[0, 0, 0]);
}
