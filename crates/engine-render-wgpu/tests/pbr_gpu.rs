//! The lit shader's PBR branch against its CPU twin `engine_render::pbr_shade` (Phase 64,
//! ADR-0080). A full-screen quad facing +z is lit by a sun and a point light; the pixels must equal
//! the reference within 3 levels of 255 after sRGB encoding. Runs on any adapter (hardware or the
//! software one); a plain texture must still take the original path.

mod support;

use engine_render::{
    BufferDesc, BufferUsage, DirectionalLight, DistanceFog, DrawCommand, ExtractedLight,
    FramePacket, LightKind, Mat3, Mat4, MeshHandle, PassPacket, PbrMap, PbrMaterialDesc,
    PbrSurface, PipelineDesc, RenderBackend, ShaderId, TextureDesc, TextureId, VertexLayout,
    VertexPosNormalUv, encode_indices, encode_lit_vertices, light_irradiance, pbr_shade,
};
use engine_render_wgpu::WgpuBackend;
use glam::Vec3;

const N: u32 = 64;

fn encode_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn decode_srgb(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Quad at z = 0.5 facing +z with u along +x and v downwards (the glTF convention).
fn quad(b: &mut WgpuBackend) -> MeshHandle {
    let v = |x: f32, y: f32| VertexPosNormalUv {
        position: [x, y, 0.5],
        normal: [0.0, 0.0, 1.0],
        uv: [(x + 1.0) * 0.5, (1.0 - y) * 0.5],
    };
    let verts = [v(-1.0, -1.0), v(1.0, -1.0), v(1.0, 1.0), v(-1.0, 1.0)];
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "vb",
                usage: BufferUsage::Vertex,
            },
            &encode_lit_vertices(&verts),
        )
        .unwrap();
    let ib = b
        .create_buffer(
            &BufferDesc {
                label: "ib",
                usage: BufferUsage::Index,
            },
            &encode_indices(&[0, 1, 2, 0, 2, 3]),
        )
        .unwrap();
    MeshHandle::new(VertexLayout::PosNormalUv, vb, 4).with_indices(ib, 6)
}

fn constant(rgba: [u8; 4], size: u32) -> Vec<u8> {
    rgba.iter()
        .copied()
        .cycle()
        .take((size * size * 4) as usize)
        .collect()
}

struct Case {
    base: [u8; 4],
    normal: Option<[u8; 4]>,
    orm: Option<[u8; 4]>,
    desc: PbrMaterialDesc<'static>,
}

const SUN: DirectionalLight = DirectionalLight {
    direction: Vec3::new(0.0, 0.0, -1.0),
    color: [1.0, 1.0, 1.0],
    intensity: 0.5,
    ambient: [0.05, 0.06, 0.07],
    specular: 0.0,
};

fn point() -> ExtractedLight {
    ExtractedLight {
        kind: LightKind::Point,
        position: Vec3::new(-0.3, 0.4, 0.9),
        direction: Vec3::NEG_Y,
        color: [0.08, 0.07, 0.06],
        range: 4.0,
        cos_inner: 1.0,
        cos_outer: 1.0,
    }
}

/// Render `case` and compare 7 pixels with the CPU twin; returns the worst channel difference.
fn run(case: &Case, with_point: bool) -> Option<f32> {
    let mut b = support::any_or_skip(N, N, "pbr_gpu")?;
    let mesh = quad(&mut b);
    let pipeline = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .unwrap();
    let base = constant(case.base, 8);
    let normal = case.normal.map(|t| constant(t, 8));
    let orm = case.orm.map(|t| constant(t, 8));
    fn map(d: &[u8]) -> PbrMap<'_> {
        PbrMap {
            width: 8,
            height: 8,
            rgba8: d,
        }
    }
    let mut desc = case.desc;
    desc.base = map(&base);
    desc.normal = normal.as_deref().map(map);
    desc.orm = orm.as_deref().map(map);
    let tex = b.create_pbr_material(&desc).unwrap();
    let lights = if with_point { vec![point()] } else { vec![] };
    let packet = FramePacket {
        frame_index: 0,
        light: SUN,
        fog: DistanceFog::default(),
        passes: vec![PassPacket {
            name: "main".into(),
            color_target: TextureId::BACKBUFFER,
            depth_target: Some(TextureId::DEPTH),
            clear_color: [0.0, 0.0, 0.0, 1.0],
            clear_depth: 0.0,
            draws: vec![DrawCommand {
                blend: false,
                pipeline,
                mesh,
                mvp: Mat4::IDENTITY,
                model: Mat4::IDENTITY,
                normal: Mat3::IDENTITY,
                base_color: [1.0; 4],
                texture: Some(tex),
                morph: 0.0,
            }],
        }],
        ..Default::default()
    };
    b.set_lights(&lights);
    b.submit(&packet).unwrap();
    let rgba = b.read_offscreen_rgba8().unwrap();

    // CPU reference.
    let (mut rough, mut metal, mut occl) = (desc.roughness, desc.metallic, 1.0);
    if let Some(o) = case.orm {
        occl = 1.0 + (f32::from(o[0]) / 255.0 - 1.0) * desc.occlusion_strength;
        rough *= f32::from(o[1]) / 255.0;
        metal *= f32::from(o[2]) / 255.0;
    }
    let mut n = Vec3::Z;
    if let Some(t) = case.normal {
        let d = |v: u8| f32::from(v) / 255.0 * 2.0 - 1.0;
        n = Vec3::new(
            d(t[0]) * desc.normal_strength,
            d(t[1]) * desc.normal_strength,
            d(t[2]),
        )
        .normalize();
    }
    let surface = PbrSurface {
        albedo: Vec3::new(
            decode_srgb(case.base[0]),
            decode_srgb(case.base[1]),
            decode_srgb(case.base[2]),
        ),
        roughness: rough,
        metallic: metal,
        clearcoat: desc.clearcoat,
        clearcoat_roughness: desc.clearcoat_roughness,
        reflectance: desc.reflectance,
        occlusion: occl,
    };
    let mut worst = 0.0f32;
    for (px, py) in [
        (8, 8),
        (20, 18),
        (32, 32),
        (44, 44),
        (52, 36),
        (10, 54),
        (40, 30),
    ] {
        let x = (px as f32 + 0.5) / N as f32 * 2.0 - 1.0;
        let y = 1.0 - (py as f32 + 0.5) / N as f32 * 2.0;
        let p = Vec3::new(x, y, 0.5);
        let v = -p.normalize();
        let sun = Vec3::from(SUN.color) * SUN.intensity;
        let mut set = vec![(Vec3::Z, sun)];
        for l in &lights {
            // The irradiance helper gives `colour * n.l * attenuation`; divide `n.l` (n = +z) out.
            let e = Vec3::from(light_irradiance(l, p, Vec3::Z));
            let to_l = (l.position - p).normalize();
            set.push((to_l, e / to_l.z.max(1e-6)));
        }
        let lin = pbr_shade(&surface, n, v, &set, Vec3::from(SUN.ambient));
        for c in 0..3 {
            let want = encode_srgb(lin[c]) * 255.0;
            let got = f32::from(rgba[((py * N + px) * 4) as usize + c]);
            worst = worst.max((want - got).abs());
            assert!(
                (want - got).abs() <= 3.0,
                "pixel ({px},{py}) channel {c}: gpu {got} cpu {want}"
            );
        }
    }
    Some(worst)
}

fn desc() -> PbrMaterialDesc<'static> {
    PbrMaterialDesc {
        alpha_cutoff: 0.0,
        parallax: 0.0,
        sway: 0.0,
        anti_tile: 0.0,
        detail: 0.0,
        detail_metres: [1.0, 1.0],
        casts_shadow: true,
        label: "pbr-test",
        base: PbrMap {
            width: 1,
            height: 1,
            rgba8: &[255; 4],
        },
        normal: None,
        orm: None,
        roughness: 0.5,
        metallic: 0.0,
        clearcoat: 0.0,
        clearcoat_roughness: 0.1,
        reflectance: 0.5,
        normal_strength: 1.0,
        occlusion_strength: 1.0,
        emissive: [0.0; 3],
    }
}

#[test]
fn a_rough_dielectric_matches_the_twin() {
    let Some(w) = run(
        &Case {
            base: [200, 150, 90, 255],
            normal: None,
            orm: None,
            desc: PbrMaterialDesc {
                roughness: 0.8,
                ..desc()
            },
        },
        false,
    ) else {
        return;
    };
    println!("rough dielectric: worst {w:.2}");
}

#[test]
fn a_glossy_coated_ball_with_a_point_light_matches_the_twin() {
    let Some(w) = run(
        &Case {
            base: [180, 30, 30, 255],
            normal: None,
            orm: None,
            desc: PbrMaterialDesc {
                roughness: 0.3,
                clearcoat: 1.0,
                clearcoat_roughness: 0.2,
                ..desc()
            },
        },
        true,
    ) else {
        return;
    };
    println!("glossy coated: worst {w:.2}");
}

#[test]
fn a_metal_with_maps_and_a_tilted_normal_matches_the_twin() {
    let Some(w) = run(
        &Case {
            base: [230, 200, 120, 255],
            // Tilt towards +x and +y: tangent-space (0.38, 0.2, 0.9) quantised to 8 bits.
            normal: Some([176, 153, 242, 255]),
            orm: Some([200, 180, 255, 255]),
            desc: PbrMaterialDesc {
                roughness: 0.5,
                metallic: 1.0,
                normal_strength: 0.8,
                occlusion_strength: 0.7,
                emissive: [0.0; 3],
                ..desc()
            },
        },
        true,
    ) else {
        return;
    };
    println!("metal with maps: worst {w:.2}");
}

#[test]
fn a_plain_texture_keeps_the_original_shading() {
    let Some(mut b) = support::any_or_skip(N, N, "pbr_gpu") else {
        return;
    };
    let mesh = quad(&mut b);
    let pipeline = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .unwrap();
    let tex = b
        .create_texture(
            &TextureDesc {
                label: "plain",
                width: 1,
                height: 1,
            },
            &[200, 150, 90, 255],
        )
        .unwrap();
    let packet = FramePacket {
        frame_index: 0,
        light: SUN,
        fog: DistanceFog::default(),
        passes: vec![PassPacket {
            name: "main".into(),
            color_target: TextureId::BACKBUFFER,
            depth_target: Some(TextureId::DEPTH),
            clear_color: [0.0, 0.0, 0.0, 1.0],
            clear_depth: 0.0,
            draws: vec![DrawCommand {
                blend: false,
                pipeline,
                mesh,
                mvp: Mat4::IDENTITY,
                model: Mat4::IDENTITY,
                normal: Mat3::IDENTITY,
                base_color: [1.0; 4],
                texture: Some(tex),
                morph: 0.0,
            }],
        }],
        ..Default::default()
    };
    b.submit(&packet).unwrap();
    let rgba = b.read_offscreen_rgba8().unwrap();
    let i = ((32 * N + 32) * 4) as usize;
    let e = SUN.ambient[0] + SUN.color[0] * SUN.intensity;
    let want = encode_srgb(decode_srgb(200) * e) * 255.0;
    assert!(
        (f32::from(rgba[i]) - want).abs() <= 2.0,
        "{} vs {want}",
        rgba[i]
    );
    // Both the quad and the quad's `TextureId` are untouched by the PBR extras.
    let _ = encode_indices(&[0]);
}

#[test]
fn a_destroyed_pbr_material_is_gone_and_a_bad_desc_is_rejected() {
    let Some(mut b) = support::any_or_skip(N, N, "pbr_gpu") else {
        return;
    };
    let base = constant([255; 4], 4);
    let mut d = desc();
    d.base = PbrMap {
        width: 4,
        height: 4,
        rgba8: &base,
    };
    let id = b.create_pbr_material(&d).unwrap();
    b.destroy_texture(id).unwrap();
    assert!(b.destroy_texture(id).is_err());
    d.base.width = 3;
    assert!(b.create_pbr_material(&d).is_err());
}

/// Parallax occlusion mapping (v1.23, ADR-0131) against `engine_render::parallax_uv`: a quad seen
/// from the origin whose base red and height (the orm alpha) both ramp along u. The view ray slides
/// the uv outwards from the centre, so the red of a pixel only matches the twin when the march, the
/// tangent frame and the sign of v agree.
#[test]
fn parallax_occlusion_mapping_matches_the_twin() {
    use engine_render::parallax_uv;
    use glam::Vec2;
    const T: u32 = 64;
    let Some(mut b) = support::any_or_skip(N, N, "pbr_gpu_pom") else {
        return;
    };
    let mesh = quad(&mut b);
    let pipeline = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .unwrap();
    let ramp = |x: u32| (x * 4) as u8;
    let (mut base, mut orm) = (Vec::new(), Vec::new());
    for _y in 0..T {
        for x in 0..T {
            base.extend([ramp(x), 100, 60, 255]);
            orm.extend([255, 255, 0, ramp(x)]);
        }
    }
    fn map(d: &[u8]) -> PbrMap<'_> {
        PbrMap {
            width: T,
            height: T,
            rgba8: d,
        }
    }
    let depth = 0.3;
    let mut d = desc();
    d.base = map(&base);
    d.orm = Some(map(&orm));
    d.parallax = depth;
    let tex = b.create_pbr_material(&d).unwrap();
    let model = Mat4::from_translation(Vec3::new(0.0, 0.0, -1.0));
    let packet = FramePacket {
        frame_index: 0,
        light: SUN,
        fog: DistanceFog::default(),
        passes: vec![PassPacket {
            name: "main".into(),
            color_target: TextureId::BACKBUFFER,
            depth_target: Some(TextureId::DEPTH),
            clear_color: [0.0, 0.0, 0.0, 1.0],
            clear_depth: 0.0,
            draws: vec![DrawCommand {
                blend: false,
                pipeline,
                mesh,
                mvp: Mat4::IDENTITY,
                model,
                normal: Mat3::IDENTITY,
                base_color: [1.0; 4],
                texture: Some(tex),
                morph: 0.0,
            }],
        }],
        ..Default::default()
    };
    b.set_lights(&[]);
    b.submit(&packet).unwrap();
    let rgba = b.read_offscreen_rgba8().unwrap();

    // Bilinear, repeating, texel centres at (i + 0.5) / T: the filter of the pbr sampler.
    let bilinear = |uv: Vec2, f: &dyn Fn(u32) -> f32| {
        let x = uv.x * T as f32 - 0.5;
        let i = x.floor();
        let at = |k: f32| f(k.rem_euclid(T as f32) as u32);
        at(i) + (at(i + 1.0) - at(i)) * (x - i)
    };
    let height = |uv: Vec2| bilinear(uv, &|x| f32::from(ramp(x)) / 255.0);
    let red = |uv: Vec2| bilinear(uv, &|x| decode_srgb(ramp(x)));
    let sun = Vec3::from(SUN.color) * SUN.intensity;
    let (mut shifted, mut checked) = (0, 0);
    for py in (6..N).step_by(9) {
        for px in (4..N).step_by(5) {
            let p = Vec3::new(
                (px as f32 + 0.5) / N as f32 * 2.0 - 1.0,
                1.0 - (py as f32 + 0.5) / N as f32 * 2.0,
                -0.5,
            );
            let uv = Vec2::new((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
            let e = -p.normalize();
            let uv2 = parallax_uv(height, uv, Vec3::new(e.x, -e.y, e.z), depth);
            // Away from the texture seam, where the repeat wraps.
            if !(0.05..0.95).contains(&uv2.x) {
                continue;
            }
            let surface = PbrSurface {
                albedo: Vec3::new(red(uv2), decode_srgb(100), decode_srgb(60)),
                roughness: d.roughness,
                metallic: 0.0,
                clearcoat: 0.0,
                clearcoat_roughness: 0.1,
                reflectance: d.reflectance,
                occlusion: 1.0,
            };
            let lin = pbr_shade(
                &surface,
                Vec3::Z,
                e,
                &[(Vec3::Z, sun)],
                Vec3::from(SUN.ambient),
            );
            checked += 1;
            if (uv2.x - uv.x).abs() > 0.03 {
                shifted += 1;
            }
            for c in 0..3 {
                let want = encode_srgb(lin[c]) * 255.0;
                let got = f32::from(rgba[((py * N + px) * 4) as usize + c]);
                assert!(
                    (want - got).abs() <= 3.0,
                    "pixel ({px},{py}) channel {c}: gpu {got} cpu {want} (uv {uv} -> {uv2})"
                );
            }
        }
    }
    assert!(checked >= 12, "{checked} pixels compared");
    assert!(shifted >= 4, "only {shifted} pixels moved by the parallax");
}

/// Anti-tiling re-reads the maps through the hex tiling and scales the albedo by the large-scale
/// mask: on a textured quad the picture changes, stays lit (mean within 25 per cent) and a
/// material with `anti_tile` 0 is untouched (the other tests in this file match the twin).
#[test]
fn anti_tiling_changes_a_textured_quad_without_darkening_it() {
    const T: u32 = 64;
    let render = |anti: f32| -> Option<Vec<u8>> {
        let mut b = support::any_or_skip(N, N, "pbr_gpu_anti_tile")?;
        let mesh = quad(&mut b);
        let pipeline = b
            .create_pipeline(&PipelineDesc {
                double_sided: false,
                label: "lit",
                shader: ShaderId::LitTextured,
                vertex_layout: VertexLayout::PosNormalUv,
            })
            .unwrap();
        let mut base = Vec::new();
        for y in 0..T {
            for x in 0..T {
                base.extend([(x * 4) as u8, (y * 4) as u8, 90, 255]);
            }
        }
        let mut d = desc();
        d.base = PbrMap {
            width: T,
            height: T,
            rgba8: &base,
        };
        d.anti_tile = anti;
        let tex = b.create_pbr_material(&d).unwrap();
        let packet = FramePacket {
            frame_index: 0,
            light: SUN,
            fog: DistanceFog::default(),
            passes: vec![PassPacket {
                name: "main".into(),
                color_target: TextureId::BACKBUFFER,
                depth_target: Some(TextureId::DEPTH),
                clear_color: [0.0, 0.0, 0.0, 1.0],
                clear_depth: 0.0,
                draws: vec![DrawCommand {
                    blend: false,
                    pipeline,
                    mesh,
                    mvp: Mat4::IDENTITY,
                    model: Mat4::IDENTITY,
                    normal: Mat3::IDENTITY,
                    base_color: [1.0; 4],
                    texture: Some(tex),
                    morph: 0.0,
                }],
            }],
            ..Default::default()
        };
        b.set_lights(&[]);
        b.submit(&packet).unwrap();
        Some(b.read_offscreen_rgba8().unwrap())
    };
    let (Some(off), Some(on)) = (render(0.0), render(1.0)) else {
        return;
    };
    let mean = |p: &[u8]| p.iter().map(|v| f64::from(*v)).sum::<f64>() / p.len() as f64;
    let changed = off.iter().zip(&on).filter(|(a, b)| a != b).count();
    assert!(
        changed * 4 > off.len(),
        "anti-tiling changed {changed} channels"
    );
    let (a, b) = (mean(&off), mean(&on));
    assert!((b / a - 1.0).abs() < 0.25, "mean {a} against {b}");
}

/// Close-range detail (v1.44, ADR-0157) adds a relief to the normal and a mottling to the albedo of a
/// surface within a few metres of the eye: on a textured quad the picture changes, stays lit (mean
/// within 15 per cent) and a material with `detail` 0 is untouched (the other tests in this file
/// match the twin). The maths is checked against its twins in `detail.rs`.
#[test]
fn close_range_detail_changes_a_near_quad_without_darkening_it() {
    const T: u32 = 64;
    let render = |detail: f32| -> Option<Vec<u8>> {
        let mut b = support::any_or_skip(N, N, "pbr_gpu_detail")?;
        let mesh = quad(&mut b);
        let pipeline = b
            .create_pipeline(&PipelineDesc {
                double_sided: false,
                label: "lit",
                shader: ShaderId::LitTextured,
                vertex_layout: VertexLayout::PosNormalUv,
            })
            .unwrap();
        let mut base = Vec::new();
        for y in 0..T {
            for x in 0..T {
                base.extend([(x * 4) as u8, (y * 4) as u8, 90, 255]);
            }
        }
        let mut d = desc();
        d.base = PbrMap {
            width: T,
            height: T,
            rgba8: &base,
        };
        d.detail = detail;
        d.detail_metres = [0.5, 0.5];
        let tex = b.create_pbr_material(&d).unwrap();
        let packet = FramePacket {
            frame_index: 0,
            light: SUN,
            fog: DistanceFog::default(),
            passes: vec![PassPacket {
                name: "main".into(),
                color_target: TextureId::BACKBUFFER,
                depth_target: Some(TextureId::DEPTH),
                clear_color: [0.0, 0.0, 0.0, 1.0],
                clear_depth: 0.0,
                draws: vec![DrawCommand {
                    blend: false,
                    pipeline,
                    mesh,
                    mvp: Mat4::IDENTITY,
                    model: Mat4::IDENTITY,
                    normal: Mat3::IDENTITY,
                    base_color: [1.0; 4],
                    texture: Some(tex),
                    morph: 0.0,
                }],
            }],
            ..Default::default()
        };
        b.set_lights(&[]);
        b.submit(&packet).unwrap();
        Some(b.read_offscreen_rgba8().unwrap())
    };
    let (Some(off), Some(on)) = (render(0.0), render(1.0)) else {
        return;
    };
    let mean = |p: &[u8]| p.iter().map(|v| f64::from(*v)).sum::<f64>() / p.len() as f64;
    let changed = off.iter().zip(&on).filter(|(a, b)| a != b).count();
    assert!(changed * 4 > off.len(), "detail changed {changed} channels");
    let (a, b) = (mean(&off), mean(&on));
    assert!((b / a - 1.0).abs() < 0.15, "mean {a} against {b}");
}
