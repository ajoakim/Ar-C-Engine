//! GPU readback tests for the lit/textured/indexed path. Ignored by default (CI has no adapter).

use engine_render::{
    BufferDesc, BufferId, BufferUsage, DirectionalLight, DistanceFog, DrawCommand, FramePacket,
    Mat3, Mat4, MeshHandle, PassPacket, PipelineDesc, PipelineId, RenderBackend, ShaderId,
    TextureDesc, TextureId, VertexLayout, VertexPosColor, VertexPosNormalUv,
    VertexPosNormalUvMorph, VertexPosNormalUvMorphColor, encode_indices,
    encode_lit_morph_color_vertices, encode_lit_morph_vertices, encode_lit_vertices,
    encode_vertices, pack_snorm16_normal,
};
use engine_render_wgpu::WgpuBackend;

const W: usize = 64;

fn backend() -> WgpuBackend {
    let b = WgpuBackend::new_offscreen(W as u32, W as u32).expect("offscreen backend");
    println!("adapter: {}", b.adapter_summary());
    b
}

fn lit_pipeline(b: &mut WgpuBackend) -> PipelineId {
    b.create_pipeline(&PipelineDesc {
        double_sided: false,
        label: "lit",
        shader: ShaderId::LitTextured,
        vertex_layout: VertexLayout::PosNormalUv,
    })
    .expect("lit pipeline")
}

fn light() -> DirectionalLight {
    DirectionalLight {
        direction: glam::Vec3::new(0.0, 0.0, -1.0),
        color: [1.0; 3],
        intensity: 1.0,
        ambient: [0.1; 3],
        specular: 0.0,
    }
}

/// Quad in clip space (mvp = identity), CCW seen with y up.
fn quad(b: &mut WgpuBackend, x0: f32, x1: f32, z: f32, normal: [f32; 3]) -> MeshHandle {
    let v = |x: f32, y: f32, uv: [f32; 2]| VertexPosNormalUv {
        position: [x, y, z],
        normal,
        uv,
    };
    let verts = [
        v(x0, -0.5, [0.0, 1.0]),
        v(x1, -0.5, [1.0, 1.0]),
        v(x1, 0.5, [1.0, 0.0]),
        v(x0, 0.5, [0.0, 0.0]),
    ];
    let vb: BufferId = b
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
    MeshHandle::new(VertexLayout::PosNormalUv, vb, 4).with_indices(ib, 6)
}

fn texture(b: &mut WgpuBackend, rgba: [u8; 4]) -> TextureId {
    let data: Vec<u8> = rgba.iter().copied().cycle().take(16).collect();
    b.create_texture(
        &TextureDesc {
            label: "tex",
            width: 2,
            height: 2,
        },
        &data,
    )
    .expect("texture")
}

fn draw(
    pipeline: PipelineId,
    mesh: MeshHandle,
    texture: Option<TextureId>,
    base_color: [f32; 4],
) -> DrawCommand {
    DrawCommand {
        blend: false,
        pipeline,
        mesh,
        mvp: Mat4::IDENTITY,
        model: Mat4::IDENTITY,
        normal: Mat3::IDENTITY,
        base_color,
        texture,
        morph: 0.0,
    }
}

fn packet(draws: Vec<DrawCommand>) -> FramePacket {
    FramePacket {
        frame_index: 0,
        light: light(),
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

fn render(b: &mut WgpuBackend, p: &FramePacket) -> Vec<u8> {
    b.submit(p).expect("submit");
    let buf = b.read_offscreen_rgba8().expect("readback");
    assert_eq!(buf.len(), W * W * 4);
    buf
}

fn pixel(buf: &[u8], x: usize, y: usize) -> [u8; 4] {
    let i = (y * W + x) * 4;
    [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn gpu_lit_side_brighter_than_shaded_side() {
    let mut b = backend();
    let pipe = lit_pipeline(&mut b);
    let white = texture(&mut b, [255; 4]);
    let left = quad(&mut b, -0.9, -0.1, 0.5, [0.0, 0.0, 1.0]);
    let right = quad(&mut b, 0.1, 0.9, 0.5, [0.0, 0.0, -1.0]);
    let p = packet(vec![
        draw(pipe, left, Some(white), [1.0; 4]),
        draw(pipe, right, Some(white), [1.0; 4]),
    ]);
    let buf = render(&mut b, &p);
    let lit = pixel(&buf, 16, 32);
    let shaded = pixel(&buf, 48, 32);
    println!("lit={lit:?} shaded={shaded:?}");
    assert!(lit[0] > shaded[0] + 60);
    assert!(shaded[0] > 20);
    assert_eq!(pixel(&buf, 1, 1), [0, 0, 0, 255]);
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn gpu_texture_tints_output() {
    let mut b = backend();
    let pipe = lit_pipeline(&mut b);
    let red = texture(&mut b, [255, 0, 0, 255]);
    let q = quad(&mut b, -0.9, 0.9, 0.5, [0.0, 0.0, 1.0]);
    let p = packet(vec![draw(pipe, q, Some(red), [1.0; 4])]);
    let buf = render(&mut b, &p);
    let c = pixel(&buf, 32, 32);
    println!("center={c:?}");
    assert!(c[0] > 200 && c[1] < 30 && c[2] < 30);
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn gpu_default_white_texture_when_none() {
    let mut b = backend();
    let pipe = lit_pipeline(&mut b);
    let q = quad(&mut b, -0.9, 0.9, 0.5, [0.0, 0.0, 1.0]);
    let p = packet(vec![draw(pipe, q, None, [0.0, 1.0, 0.0, 1.0])]);
    let buf = render(&mut b, &p);
    let c = pixel(&buf, 32, 32);
    println!("center={c:?}");
    assert!(c[1] > 200 && c[0] < 30);
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn gpu_reverse_z_nearer_wins() {
    let mut b = backend();
    let pipe = lit_pipeline(&mut b);
    let white = texture(&mut b, [255; 4]);
    let near = quad(&mut b, -0.9, 0.9, 0.8, [0.0, 0.0, 1.0]);
    let far = quad(&mut b, -0.9, 0.9, 0.2, [0.0, 0.0, 1.0]);
    let p = packet(vec![
        draw(pipe, near, Some(white), [1.0, 0.0, 0.0, 1.0]),
        draw(pipe, far, Some(white), [0.0, 1.0, 0.0, 1.0]),
    ]);
    let buf = render(&mut b, &p);
    let c = pixel(&buf, 32, 32);
    println!("center={c:?}");
    assert!(c[0] > 200 && c[1] < 30);
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn gpu_indexed_and_unindexed_mix() {
    let mut b = backend();
    let lit = lit_pipeline(&mut b);
    let unlit = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "unlit",
            shader: ShaderId::UnlitVertexColor,
            vertex_layout: VertexLayout::PosColor,
        })
        .expect("unlit pipeline");
    let white = texture(&mut b, [255; 4]);
    // Lit quad on the right half, unlit triangle on the left half.
    let q = quad(&mut b, 0.1, 0.9, 0.5, [0.0, 0.0, 1.0]);
    let c = [1.0, 1.0, 1.0];
    let tri = [
        VertexPosColor {
            position: [-0.5, 0.5, 0.5],
            color: c,
        },
        VertexPosColor {
            position: [-0.9, -0.5, 0.5],
            color: c,
        },
        VertexPosColor {
            position: [-0.1, -0.5, 0.5],
            color: c,
        },
    ];
    let tb = b
        .create_buffer(
            &BufferDesc {
                label: "tri",
                usage: BufferUsage::Vertex,
            },
            &encode_vertices(&tri),
        )
        .expect("tri");
    let tri_mesh = MeshHandle::new(VertexLayout::PosColor, tb, 3);
    let p = packet(vec![
        draw(unlit, tri_mesh, None, [1.0; 4]),
        draw(lit, q, Some(white), [1.0; 4]),
    ]);
    let buf = render(&mut b, &p);
    let tri_px = pixel(&buf, 16, 40);
    let quad_px = pixel(&buf, 48, 32);
    println!("tri={tri_px:?} quad={quad_px:?}");
    assert_ne!(tri_px, [0, 0, 0, 255]);
    assert_ne!(quad_px, [0, 0, 0, 255]);
}

// ---- morph layout and distance fog (07.1-21) ----

fn morph_pipeline(b: &mut WgpuBackend) -> PipelineId {
    b.create_pipeline(&PipelineDesc {
        double_sided: false,
        label: "lit-morph",
        shader: ShaderId::LitTextured,
        vertex_layout: VertexLayout::PosNormalUvMorph,
    })
    .expect("morph pipeline")
}

fn index_quad(b: &mut WgpuBackend) -> BufferId {
    b.create_buffer(
        &BufferDesc {
            label: "ib",
            usage: BufferUsage::Index,
        },
        &encode_indices(&[0, 1, 2, 0, 2, 3]),
    )
    .expect("ib")
}

/// Quad like `quad`, with a constant uv when `uv` is Some.
fn quad_uv(b: &mut WgpuBackend, x0: f32, x1: f32, z: f32, uv: Option<[f32; 2]>) -> MeshHandle {
    let v = |x: f32, y: f32, c: [f32; 2]| VertexPosNormalUv {
        position: [x, y, z],
        normal: [0.0, 0.0, 1.0],
        uv: uv.unwrap_or(c),
    };
    let verts = [
        v(x0, -0.5, [0.0, 1.0]),
        v(x1, -0.5, [1.0, 1.0]),
        v(x1, 0.5, [1.0, 0.0]),
        v(x0, 0.5, [0.0, 0.0]),
    ];
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "vb",
                usage: BufferUsage::Vertex,
            },
            &encode_lit_vertices(&verts),
        )
        .expect("vb");
    let ib = index_quad(b);
    MeshHandle::new(VertexLayout::PosNormalUv, vb, 4).with_indices(ib, 6)
}

/// Morph quad: base corners as `quad_uv`, second corners shifted by `shift`, second uv `muv`.
fn morph_quad(
    b: &mut WgpuBackend,
    x0: f32,
    x1: f32,
    z: f32,
    uv: Option<[f32; 2]>,
    shift: [f32; 3],
    muv: Option<[f32; 2]>,
) -> MeshHandle {
    let v = |x: f32, y: f32, c: [f32; 2]| VertexPosNormalUvMorph {
        position: [x, y, z],
        normal: [0.0, 0.0, 1.0],
        uv: uv.unwrap_or(c),
        morph_position: [x + shift[0], y + shift[1], z + shift[2]],
        morph_uv: muv.unwrap_or(c),
        morph_normal: [0; 4],
    };
    let verts = [
        v(x0, -0.5, [0.0, 1.0]),
        v(x1, -0.5, [1.0, 1.0]),
        v(x1, 0.5, [1.0, 0.0]),
        v(x0, 0.5, [0.0, 0.0]),
    ];
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "mvb",
                usage: BufferUsage::Vertex,
            },
            &encode_lit_morph_vertices(&verts),
        )
        .expect("mvb");
    let ib = index_quad(b);
    MeshHandle::new(VertexLayout::PosNormalUvMorph, vb, 4).with_indices(ib, 6)
}

/// 2x2 texture: (0,0) red, (1,0) green, (0,1) blue, (1,1) white.
fn four_texel_texture(b: &mut WgpuBackend) -> TextureId {
    let data: [u8; 16] = [
        255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
    ];
    b.create_texture(
        &TextureDesc {
            label: "four",
            width: 2,
            height: 2,
        },
        &data,
    )
    .expect("texture")
}

fn with_morph(mut d: DrawCommand, morph: f32) -> DrawCommand {
    d.morph = morph;
    d
}

fn with_model(mut d: DrawCommand, model: Mat4) -> DrawCommand {
    d.model = model;
    d
}

fn fogged(mut p: FramePacket, fog: DistanceFog) -> FramePacket {
    p.fog = fog;
    p
}

fn fnv(buf: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in buf {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

const ORANGE: [f32; 4] = [1.0, 0.75, 0.5, 1.0];

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn gpu_morph_zero_is_bit_identical_to_pos_normal_uv() {
    let mut b = backend();
    let lit = lit_pipeline(&mut b);
    let mp = morph_pipeline(&mut b);
    let tex = four_texel_texture(&mut b);
    let plain = quad_uv(&mut b, -0.5, 0.5, 0.5, None);
    let base = render(&mut b, &packet(vec![draw(lit, plain, Some(tex), ORANGE)]));
    println!("plain hash {:016x}", fnv(&base));
    // The second position and uv differ; morph 0 must not show them.
    let morphed = morph_quad(
        &mut b,
        -0.5,
        0.5,
        0.5,
        None,
        [0.25, 0.125, 0.125],
        Some([0.5, 0.5]),
    );
    let got = render(
        &mut b,
        &packet(vec![with_morph(draw(mp, morphed, Some(tex), ORANGE), 0.0)]),
    );
    assert_eq!(base, got, "morph 0 differs from the plain pipeline");
    // Same second position and uv: any morph is identical (dyadic values are exact).
    let same = morph_quad(&mut b, -0.5, 0.5, 0.5, None, [0.0; 3], None);
    for m in [0.0, 0.25, 0.5, 1.0] {
        let got = render(
            &mut b,
            &packet(vec![with_morph(draw(mp, same, Some(tex), ORANGE), m)]),
        );
        assert_eq!(base, got, "identical second stream differs at morph {m}");
    }
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn gpu_morph_one_draws_at_second_position_and_uv() {
    let mut b = backend();
    let lit = lit_pipeline(&mut b);
    let mp = morph_pipeline(&mut b);
    let tex = four_texel_texture(&mut b);
    // The plain pipeline draws the quad already shifted by (0.25, 0, 0).
    let target = quad_uv(&mut b, -0.25, 0.75, 0.5, None);
    let want = render(
        &mut b,
        &packet(vec![draw(lit, target, Some(tex), [1.0; 4])]),
    );
    let morphed = morph_quad(&mut b, -0.5, 0.5, 0.5, None, [0.25, 0.0, 0.0], None);
    let got = render(
        &mut b,
        &packet(vec![with_morph(
            draw(mp, morphed, Some(tex), [1.0; 4]),
            1.0,
        )]),
    );
    assert_eq!(want, got, "morph 1 is not at the second position");
    let half = render(
        &mut b,
        &packet(vec![with_morph(
            draw(mp, morphed, Some(tex), [1.0; 4]),
            0.5,
        )]),
    );
    assert_ne!(half, got);
    // A constant uv selects one texel; morph 1 follows the second uv.
    let uvq = morph_quad(
        &mut b,
        -0.5,
        0.5,
        0.5,
        Some([0.25, 0.25]),
        [0.0; 3],
        Some([0.75, 0.25]),
    );
    let at0 = render(
        &mut b,
        &packet(vec![with_morph(draw(mp, uvq, Some(tex), [1.0; 4]), 0.0)]),
    );
    let at1 = render(
        &mut b,
        &packet(vec![with_morph(draw(mp, uvq, Some(tex), [1.0; 4]), 1.0)]),
    );
    let c0 = pixel(&at0, 32, 32);
    let c1 = pixel(&at1, 32, 32);
    println!("uv morph 0={c0:?} 1={c1:?}");
    assert!(
        c0[0] > 150 && c0[1] < 60,
        "morph 0 should sample red: {c0:?}"
    );
    assert!(
        c1[1] > 150 && c1[0] < 60,
        "morph 1 should sample green: {c1:?}"
    );
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn gpu_fog_density_zero_is_bit_identical() {
    let mut b = backend();
    let lit = lit_pipeline(&mut b);
    let tex = four_texel_texture(&mut b);
    let q = quad_uv(&mut b, -0.5, 0.5, 0.5, None);
    let far = Mat4::from_translation(glam::Vec3::new(0.0, 0.0, 100.0));
    let plain = packet(vec![with_model(draw(lit, q, Some(tex), ORANGE), far)]);
    let base = render(&mut b, &plain);
    println!("fog-off hash {:016x}", fnv(&base));
    // A fog colour with density 0 changes nothing.
    let off = fogged(
        plain,
        DistanceFog {
            color: [1.0, 0.0, 1.0],
            density: 0.0,
        },
    );
    assert_eq!(base, render(&mut b, &off));
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn gpu_fog_saturates_and_is_monotone_in_distance() {
    let mut b = backend();
    let lit = lit_pipeline(&mut b);
    let q = quad_uv(&mut b, -0.5, 0.5, 0.5, Some([0.25, 0.25]));
    let at = |b: &mut WgpuBackend, dist: f32, density: f32| {
        let m = Mat4::from_translation(glam::Vec3::new(0.0, 0.0, dist));
        let p = fogged(
            packet(vec![with_model(
                draw(lit, q, None, [1.0, 0.0, 0.0, 1.0]),
                m,
            )]),
            DistanceFog {
                color: [0.5, 0.25, 0.75],
                density,
            },
        );
        let buf = render(b, &p);
        pixel(&buf, 32, 32)
    };
    let none = at(&mut b, 0.0, 0.0);
    let near = at(&mut b, 2.0, 0.2);
    let far = at(&mut b, 20.0, 0.2);
    let sat = at(&mut b, 1.0, 1e3);
    let sat_far = at(&mut b, 1.0e3, 1e3);
    println!("none={none:?} near={near:?} far={far:?} sat={sat:?} sat_far={sat_far:?}");
    for c in 0..3 {
        assert!(sat[c].abs_diff(sat_far[c]) <= 1, "{sat:?} vs {sat_far:?}");
    }
    // Saturation reaches the fog colour (blue > green > red as in [0.5, 0.25, 0.75]... in
    // encoded order the blue channel is the largest and the green the smallest).
    assert!(
        sat[2] > sat[0] && sat[0] > sat[1],
        "not the fog colour: {sat:?}"
    );
    // The red surface moves toward the fog colour with distance.
    assert!(none[0] >= near[0] && near[0] >= far[0]);
    assert!(none[1] <= near[1] && near[1] <= far[1]);
    assert!(none[2] <= near[2] && near[2] <= far[2]);
    assert!(near[2] > none[2] && far[2] > near[2]);
}

/// Colour-layout quad: the left vertices select colour A (shoreline field high byte 0), the right
/// vertices colour B (high byte 255, low byte 0); both colours are per-vertex constants.
fn color_quad(b: &mut WgpuBackend, a: [u8; 3], bcol: [u8; 3]) -> MeshHandle {
    let v = |x: f32, y: f32, sel: u8| VertexPosNormalUvMorphColor {
        position: [x, y, 0.5],
        normal: [0.0, 0.0, 1.0],
        morph_position: [x, y, 0.5],
        color_a: [a[0], a[1], a[2], sel],
        color_b: [bcol[0], bcol[1], bcol[2], 0],
        ..Default::default()
    };
    let verts = [
        v(-0.9, -0.5, 0),
        v(0.9, -0.5, 255),
        v(0.9, 0.5, 255),
        v(-0.9, 0.5, 0),
    ];
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "cvb",
                usage: BufferUsage::Vertex,
            },
            &encode_lit_morph_color_vertices(&verts),
        )
        .expect("cvb");
    let ib = index_quad(b);
    MeshHandle::new(VertexLayout::PosNormalUvMorphColor, vb, 4).with_indices(ib, 6)
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn gpu_color_layout_selects_by_the_interpolated_mask_without_blending() {
    let mut b = backend();
    let pipe = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "color",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUvMorphColor,
        })
        .expect("colour pipeline");
    // Colour A pure red and colour B pure green (sRGB 255 decodes to linear 1.0); a surface facing
    // the light shows light + ambient = 1.1 clamped, so the channels saturate.
    let mesh = color_quad(&mut b, [255, 0, 0], [0, 255, 0]);
    let buf = render(&mut b, &packet(vec![draw(pipe, mesh, None, [1.0; 4])]));
    let (l, r) = (pixel(&buf, 12, 32), pixel(&buf, 52, 32));
    assert!(l[0] > 200 && l[1] < 30 && l[2] < 30, "left {l:?}");
    assert!(r[1] > 200 && r[0] < 30 && r[2] < 30, "right {r:?}");
    // The shore is the iso-line of the interpolated field, antialiased over about one pixel
    // (`cov` in the shader): a row has at most one pixel that is a blend of the two (red and
    // green both well above zero), never a gradual ramp as colour blending would give.
    for y in 20..44 {
        let blended = (8..56)
            .filter(|&x| {
                let p = pixel(&buf, x, y);
                p[0] > 60 && p[1] > 60
            })
            .count();
        assert!(blended <= 1, "{blended} blended pixels in row {y}");
    }
    // The same quad through the plain lit pipeline layout is unaffected (a regression guard for the
    // shared shader module): a PosNormalUv draw still textures.
    let lit = lit_pipeline(&mut b);
    let white = texture(&mut b, [200, 100, 50, 255]);
    let plain = quad(&mut b, -0.5, 0.5, 0.5, [0.0, 0.0, 1.0]);
    let buf = render(
        &mut b,
        &packet(vec![draw(lit, plain, Some(white), [1.0; 4])]),
    );
    let c = pixel(&buf, 32, 32);
    assert!(c[0] > c[1] && c[1] > c[2], "{c:?}");
}

/// A forest-green colour quad (land) with the given surface word and anchor, drawn with the model
/// scaled to `scale` metres per clip unit so a pixel spans a few metres.
fn surface_quad(b: &mut WgpuBackend, anchor: [f32; 3], surface: [u8; 4]) -> MeshHandle {
    let v = |x: f32, y: f32| VertexPosNormalUvMorphColor {
        position: [x, y, 0.5],
        normal: [0.0, 0.0, 1.0],
        morph_position: [x, y, 0.5],
        color_a: [24, 52, 28, 0],
        color_b: [0, 0, 0, 255],
        morph_color_a: [24, 52, 28, 0],
        morph_color_b: [0, 0, 0, 255],
        anchor,
        surface,
        ..Default::default()
    };
    let verts = [v(-1.0, -1.0), v(1.0, -1.0), v(1.0, 1.0), v(-1.0, 1.0)];
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "svb",
                usage: BufferUsage::Vertex,
            },
            &encode_lit_morph_color_vertices(&verts),
        )
        .expect("svb");
    let ib = index_quad(b);
    MeshHandle::new(VertexLayout::PosNormalUvMorphColor, vb, 4).with_indices(ib, 6)
}

/// Fragment detail (plan 14-05): zero strength draws the plain colour, full strength modulates it
/// around the same mean with bounded excursions, the same anchor always draws the same pixels, and
/// a different anchor draws different pixels (the noise is a function of the world coordinate).
#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn gpu_surface_detail_is_mean_preserving_bounded_and_anchored() {
    let mut b = backend();
    let pipe = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "colour",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUvMorphColor,
        })
        .expect("pipeline");
    // 400 m per clip unit: a pixel spans about 12 m, so the octaves with wavelengths of 70 m and
    // more are on; the control (strength 0) is flat.
    let model = Mat4::from_scale(glam::Vec3::splat(400.0));
    let lin = |c: u8| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let mut run = |anchor: [f32; 3], strength: u8| -> Vec<f32> {
        let mesh = surface_quad(&mut b, anchor, [128, 40, strength, 0]);
        let buf = render(
            &mut b,
            &packet(vec![with_model(draw(pipe, mesh, None, [1.0; 4]), model)]),
        );
        let mut v = Vec::new();
        for y in 8..W - 8 {
            for x in 8..W - 8 {
                v.push(lin(pixel(&buf, x, y)[1]));
            }
        }
        v
    };
    let control = run([100.0; 3], 0);
    let c0 = control[0];
    assert!(
        control.iter().all(|v| (*v - c0).abs() < 1e-4),
        "control is flat"
    );
    // The soft knee of the detail path is the identity at this brightness (well below 0.6).
    let shoulder = 1.0;
    let (mut sum, mut n) = (0.0f64, 0usize);
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    let mut last: Vec<f32> = Vec::new();
    for i in 0..48u32 {
        let f = i as f32;
        let anchor = [
            (f * 7919.0 + 31.0) % 131_072.0,
            (f * 104_729.0 + 17.0) % 131_072.0,
            (f * 1_299_709.0 + 5.0) % 131_072.0,
        ];
        let v = run(anchor, 255);
        for x in &v {
            let r = x / (c0 * shoulder);
            lo = lo.min(r);
            hi = hi.max(r);
            sum += f64::from(r);
            n += 1;
        }
        last = v;
    }
    let mean = sum / n as f64;
    assert!((mean - 1.0).abs() < 0.1, "mean ratio {mean}");
    assert!(lo > 0.3 && hi < 2.3, "ratio range {lo}..{hi}");
    assert!(hi - lo > 0.2, "no variation at all: {lo}..{hi}");
    // Same anchor, same pixels; another anchor, other pixels.
    let again = run(
        [
            (47.0 * 7919.0 + 31.0) % 131_072.0,
            (47.0 * 104_729.0 + 17.0) % 131_072.0,
            (47.0 * 1_299_709.0 + 5.0) % 131_072.0,
        ],
        255,
    );
    assert_eq!(last, again);
    assert_ne!(
        run([5000.0, 6000.0, 7000.0], 255),
        run([9000.0, 1000.0, 3000.0], 255)
    );
}

// ---- morph normal and morph surface word (12-02) ----

/// Morph quad with a normal and a normal at blend 1 (positions do not move).
fn normal_morph_quad(b: &mut WgpuBackend, normal: [f32; 3], target: [f32; 3]) -> MeshHandle {
    let mn = if target == [0.0; 3] {
        [0; 4]
    } else {
        pack_snorm16_normal(target)
    };
    let v = |x: f32, y: f32| VertexPosNormalUvMorph {
        position: [x, y, 0.5],
        normal,
        morph_position: [x, y, 0.5],
        morph_normal: mn,
        ..Default::default()
    };
    let verts = [v(-0.5, -0.5), v(0.5, -0.5), v(0.5, 0.5), v(-0.5, 0.5)];
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "nvb",
                usage: BufferUsage::Vertex,
            },
            &encode_lit_morph_vertices(&verts),
        )
        .expect("nvb");
    let ib = index_quad(b);
    MeshHandle::new(VertexLayout::PosNormalUvMorph, vb, 4).with_indices(ib, 6)
}

fn lit_packet(draws: Vec<DrawCommand>, toward: [f32; 3]) -> FramePacket {
    let mut p = packet(draws);
    p.light.direction = -glam::Vec3::from(toward);
    p
}

fn mean_red(buf: &[u8]) -> f32 {
    let mut s = 0.0;
    for y in 24..40 {
        for x in 24..40 {
            s += f32::from(pixel(buf, x, y)[0]);
        }
    }
    s / 256.0
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn morph_normal_follows_draw_factor() {
    let mut b = backend();
    let lit = lit_pipeline(&mut b);
    let mp = morph_pipeline(&mut b);
    let white = texture(&mut b, [255; 4]);
    let a = [0.0, 0.0, 1.0];
    let c = 60f32.to_radians();
    let tgt = [c.sin(), 0.0, c.cos()];
    let pa = quad(&mut b, -0.5, 0.5, 0.5, a);
    let pb = quad(&mut b, -0.5, 0.5, 0.5, tgt);
    let m = normal_morph_quad(&mut b, a, tgt);
    // The light shines along the target, so the two normals shade differently.
    let at = |b: &mut WgpuBackend, d: DrawCommand| mean_red(&render(b, &lit_packet(vec![d], tgt)));
    let ra = at(&mut b, draw(lit, pa, Some(white), [1.0; 4]));
    let rb = at(&mut b, draw(lit, pb, Some(white), [1.0; 4]));
    assert!(rb > ra + 20.0, "{ra} {rb}");
    let m0 = at(&mut b, with_morph(draw(mp, m, Some(white), [1.0; 4]), 0.0));
    let m1 = at(&mut b, with_morph(draw(mp, m, Some(white), [1.0; 4]), 1.0));
    let mh = at(&mut b, with_morph(draw(mp, m, Some(white), [1.0; 4]), 0.5));
    assert!((m0 - ra).abs() <= 2.0, "t=0 {m0} vs {ra}");
    assert!((m1 - rb).abs() <= 2.0, "t=1 {m1} vs {rb}");
    assert!(
        mh > m0 + 1.0 && mh < m1 - 1.0,
        "t=0.5 {mh} not in ({m0}, {m1})"
    );
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn zero_morph_normal_is_no_target() {
    let mut b = backend();
    let mp = morph_pipeline(&mut b);
    let white = texture(&mut b, [255; 4]);
    let m = normal_morph_quad(&mut b, [0.0, 0.0, 1.0], [0.0; 3]);
    let tgt = [0.866, 0.0, 0.5];
    let r = |b: &mut WgpuBackend, t: f32| {
        render(
            b,
            &lit_packet(vec![with_morph(draw(mp, m, Some(white), [1.0; 4]), t)], tgt),
        )
    };
    let r0 = r(&mut b, 0.0);
    assert_eq!(r0, r(&mut b, 1.0));
    assert_eq!(r0, r(&mut b, 0.5));
}

#[test]
#[ignore = "requires a GPU adapter; run with cargo test -p engine-render-wgpu -- --ignored"]
fn morph_surface_present_flag() {
    let mut b = backend();
    let pipe = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "colour",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUvMorphColor,
        })
        .expect("pipeline");
    let model = Mat4::from_scale(glam::Vec3::splat(400.0));
    let mut run = |msurf: [u8; 4], t: f32| {
        let v = |x: f32, y: f32| VertexPosNormalUvMorphColor {
            position: [x, y, 0.5],
            normal: [0.0, 0.0, 1.0],
            morph_position: [x, y, 0.5],
            color_a: [24, 52, 28, 0],
            color_b: [0, 0, 0, 255],
            morph_color_a: [24, 52, 28, 0],
            morph_color_b: [0, 0, 0, 255],
            anchor: [100.0; 3],
            surface: [128, 40, 255, 0],
            morph_surface: msurf,
            ..Default::default()
        };
        let verts = [v(-1.0, -1.0), v(1.0, -1.0), v(1.0, 1.0), v(-1.0, 1.0)];
        let vb = b
            .create_buffer(
                &BufferDesc {
                    label: "svb",
                    usage: BufferUsage::Vertex,
                },
                &encode_lit_morph_color_vertices(&verts),
            )
            .expect("svb");
        let ib = index_quad(&mut b);
        let mesh = MeshHandle::new(VertexLayout::PosNormalUvMorphColor, vb, 4).with_indices(ib, 6);
        render(
            &mut b,
            &packet(vec![with_morph(
                with_model(draw(pipe, mesh, None, [1.0; 4]), model),
                t,
            )]),
        )
    };
    // Alpha 0: the differing word is ignored at any factor.
    assert_eq!(run([255, 255, 0, 0], 0.0), run([255, 255, 0, 0], 1.0));
    // Alpha 255: the same word is blended in (the control that the flag is what gates it).
    assert_ne!(run([255, 255, 0, 255], 0.0), run([255, 255, 0, 255], 1.0));
}
