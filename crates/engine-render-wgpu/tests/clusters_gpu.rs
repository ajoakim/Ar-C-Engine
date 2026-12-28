//! The cluster-cull compute kernel against its CPU twin (Phase 26, CLUS-01). The GPU lists must
//! contain every light the CPU lists with a 1 percent smaller radius and nothing the CPU lists
//! with a 1 percent larger radius (the documented tolerance: the kernel's `pow`/`exp` and the
//! twin's `powf` differ in the last bits at cluster boundaries). Skips without a hardware
//! adapter.

use engine_render::{
    ClusterFrame, ClusterSettings, ExtractedLight, LightKind, MAX_PER_CLUSTER, RenderBackend,
    assign_lights,
};
use engine_render_wgpu::WgpuBackend;
use glam::{Quat, Vec3};

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 40) as f32) / 16_777_216.0
    }
}

fn frame(grid: [u32; 3]) -> ClusterFrame {
    let q = Quat::from_rotation_y(0.4) * Quat::from_rotation_x(-0.2);
    let tan_y = (60f32.to_radians() * 0.5).tan();
    ClusterFrame {
        settings: ClusterSettings {
            enabled: true,
            grid,
            max_distance: 200.0,
        },
        right: q * Vec3::X,
        up: q * Vec3::Y,
        forward: q * Vec3::NEG_Z,
        tan_x: tan_y * 16.0 / 9.0,
        tan_y,
        near: 0.1,
        far: 200.0,
    }
}

fn lights(f: &ClusterFrame, n: usize, scale: f32, seed: u64) -> Vec<ExtractedLight> {
    let mut g = Lcg(seed);
    (0..n)
        .map(|i| {
            let z = 0.5 + g.next() * 150.0;
            let p = f.right * ((g.next() * 2.0 - 1.0) * z * f.tan_x)
                + f.up * ((g.next() * 2.0 - 1.0) * z * f.tan_y)
                + f.forward * z;
            ExtractedLight {
                kind: if i % 3 == 0 {
                    LightKind::Spot
                } else {
                    LightKind::Point
                },
                position: p,
                direction: Vec3::NEG_Y,
                color: [1.0; 3],
                range: (0.5 + g.next() * 12.0) * scale,
                cos_inner: 0.9,
                cos_outer: 0.5,
            }
        })
        .collect()
}

fn hardware_backend() -> Option<WgpuBackend> {
    let b = WgpuBackend::new_offscreen(64, 64).ok()?;
    if b.capabilities().software || b.adapter_summary().to_lowercase().contains("paravirtual") {
        println!("SKIP: software or paravirtual adapter");
        return None;
    }
    Some(b)
}

#[test]
fn gpu_lists_match_the_cpu_twin_within_the_radius_band() {
    if let Some(mut b) = hardware_backend() {
        check_lists(&mut b);
    }
}

#[test]
fn software_adapter_lists_match_the_cpu_twin() {
    match WgpuBackend::new_offscreen_software(64, 64) {
        Ok(mut b) => check_lists(&mut b),
        Err(e) => println!("SKIP: no software adapter: {e}"),
    }
}

fn check_lists(b: &mut WgpuBackend) {
    for (grid, n) in [([16, 9, 24], 1000), ([8, 4, 12], 300), ([24, 14, 24], 1000)] {
        let f = frame(grid);
        let l = lights(&f, n, 1.0, 5);
        let gpu = match b.run_cluster_kernel(&f, &l) {
            Ok(g) => g,
            Err(e) => {
                println!("SKIP: {e}");
                return;
            }
        };
        println!("adapter {}", b.adapter_summary());
        let small = assign_lights(&f, &lights(&f, n, 0.99, 5));
        let big = assign_lights(&f, &lights(&f, n, 1.01, 5));
        let exact = assign_lights(&f, &l);
        let (mut equal, mut cells_total) = (0usize, 0usize);
        for c in 0..f.settings.cell_count() {
            let g = gpu.cell(c);
            assert!(g.windows(2).all(|w| w[0] < w[1]), "ascending in cell {c}");
            if small.counts[c] as usize == MAX_PER_CLUSTER
                || big.counts[c] as usize == MAX_PER_CLUSTER
            {
                continue; // a full cluster drops lights; the band argument needs complete lists
            }
            for i in small.cell(c) {
                assert!(
                    g.contains(i),
                    "grid {grid:?}: GPU misses light {i} in cell {c}"
                );
            }
            for i in g {
                assert!(
                    big.cell(c).contains(i),
                    "grid {grid:?}: GPU has extra light {i} in cell {c}"
                );
            }
            cells_total += 1;
            equal += usize::from(g == exact.cell(c));
        }
        println!(
            "grid {grid:?}, {n} lights: {equal}/{cells_total} cells identical to the CPU twin"
        );
        assert!(
            equal * 100 >= cells_total * 99,
            "more than 1% of cells differ"
        );
    }
}

/// A quad lit by many small lights through the loop and through the cluster lists draws the same
/// image (the shaders compile and run on the software adapter too).
#[test]
fn software_adapter_clustered_frame_equals_the_loop() {
    use engine_render::LightingFrame;
    use engine_render::{
        BufferDesc, BufferUsage, DirectionalLight, DistanceFog, DrawCommand, FramePacket, Mat3,
        Mat4, MeshHandle, PassPacket, PipelineDesc, ShaderId, TextureId, VertexLayout,
        VertexPosNormalUv, encode_indices, encode_lit_vertices,
    };
    let Ok(mut b) = WgpuBackend::new_offscreen_software(64, 64) else {
        println!("SKIP: no software adapter");
        return;
    };
    let v = |x: f32, y: f32| VertexPosNormalUv {
        position: [x, y, 0.5],
        normal: [0.0, 0.0, 1.0],
        uv: [0.0, 0.0],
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
    let mesh = MeshHandle::new(VertexLayout::PosNormalUv, vb, 4).with_indices(ib, 6);
    let pipeline = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .unwrap();
    let packet = FramePacket {
        frame_index: 0,
        light: DirectionalLight {
            direction: Vec3::new(0.0, 0.0, -1.0),
            color: [1.0; 3],
            intensity: 0.1,
            ambient: [0.03; 3],
            specular: 0.0,
        },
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
                base_color: [0.8, 0.8, 0.8, 1.0],
                texture: None,
                morph: 0.0,
            }],
        }],
        ..Default::default()
    };
    let mut g = Lcg(3);
    let lights: Vec<ExtractedLight> = (0..60)
        .map(|_| ExtractedLight {
            kind: LightKind::Point,
            position: Vec3::new(
                g.next() * 2.0 - 1.0,
                g.next() * 2.0 - 1.0,
                0.2 + g.next() * 0.5,
            ),
            direction: Vec3::NEG_Y,
            color: [0.1 + g.next() * 0.1, 0.1, 0.1 + g.next() * 0.1],
            range: 0.3 + g.next() * 0.6,
            cos_inner: 1.0,
            cos_outer: 1.0,
        })
        .collect();
    let frame = ClusterFrame {
        settings: ClusterSettings {
            enabled: true,
            grid: [8, 8, 6],
            max_distance: 4.0,
        },
        right: Vec3::X,
        up: Vec3::Y,
        forward: Vec3::Z,
        tan_x: 4.0,
        tan_y: 4.0,
        near: 0.1,
        far: 4.0,
    };
    b.set_lights(&lights);
    b.submit(&packet).unwrap();
    let looped = b.read_offscreen_rgba8().unwrap();
    b.set_lights(&lights);
    b.set_lighting(&LightingFrame {
        cluster: Some(frame),
        local_shadows: None,
        ao: None,
        probes: None,
        ibl: None,
    });
    b.submit(&packet).unwrap();
    let clustered = b.read_offscreen_rgba8().unwrap();
    let worst = looped
        .iter()
        .zip(&clustered)
        .map(|(a, c)| a.abs_diff(*c))
        .max()
        .unwrap();
    println!("software adapter: loop vs clustered worst difference {worst}/255");
    assert!(
        worst <= 1,
        "clustered frame differs from the loop by {worst}"
    );
    assert!(looped.iter().any(|&c| c > 40), "the quad is lit");
}

/// A point light above a small occluder quad shadows the floor quad below it, through the local
/// shadow atlas, on the software adapter (the lit shader with the shadow slots compiles and runs
/// there). Both quads face +z; the space is "clip space as world" (identity matrices).
#[test]
fn software_adapter_local_shadow_darkens_the_floor_behind_an_occluder() {
    match WgpuBackend::new_offscreen_software(64, 64) {
        Ok(b) => local_shadow_check(b),
        Err(e) => println!("SKIP: no software adapter: {e}"),
    }
}

#[test]
fn hardware_adapter_local_shadow_darkens_the_floor_behind_an_occluder() {
    if let Some(b) = hardware_backend() {
        local_shadow_check(b);
    }
}

fn local_shadow_check(mut b: WgpuBackend) {
    use engine_render::{
        BufferDesc, BufferUsage, DirectionalLight, DistanceFog, DrawCommand, FramePacket,
        LightingFrame, LocalShadowSettings, Mat3, Mat4, MeshHandle, PassPacket, PipelineDesc,
        ShaderId, TextureId, VertexLayout, VertexPosNormalUv, build_local_shadow_frame,
        encode_indices, encode_lit_vertices,
    };
    let mut quad = |z: f32, half: f32| {
        let v = |x: f32, y: f32| VertexPosNormalUv {
            position: [x, y, z],
            normal: [0.0, 0.0, 1.0],
            uv: [0.0, 0.0],
        };
        let verts = [
            v(-half, -half),
            v(half, -half),
            v(half, half),
            v(-half, half),
        ];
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
    };
    let (floor, blocker) = (quad(0.4, 1.0), quad(0.6, 0.3));
    let pipeline = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .unwrap();
    let draw = |mesh| DrawCommand {
        blend: false,
        pipeline,
        mesh,
        mvp: Mat4::IDENTITY,
        model: Mat4::IDENTITY,
        normal: Mat3::IDENTITY,
        base_color: [0.8, 0.8, 0.8, 1.0],
        texture: None,
        morph: 0.0,
    };
    let packet = FramePacket {
        frame_index: 0,
        light: DirectionalLight {
            direction: Vec3::new(0.0, 0.0, -1.0),
            color: [1.0; 3],
            intensity: 0.0,
            ambient: [0.02; 3],
            specular: 0.0,
        },
        fog: DistanceFog::default(),
        passes: vec![PassPacket {
            name: "main".into(),
            color_target: TextureId::BACKBUFFER,
            depth_target: Some(TextureId::DEPTH),
            clear_color: [0.0, 0.0, 0.0, 1.0],
            clear_depth: 0.0,
            draws: vec![draw(floor), draw(blocker)],
        }],
        ..Default::default()
    };
    let light = ExtractedLight {
        kind: LightKind::Point,
        position: Vec3::new(0.0, 0.0, 1.2),
        direction: Vec3::NEG_Z,
        color: [0.3; 3],
        range: 6.0,
        cos_inner: 1.0,
        cos_outer: 1.0,
    };
    let local = build_local_shadow_frame(
        &LocalShadowSettings {
            enabled: true,
            ..LocalShadowSettings::default()
        },
        &[light],
    )
    .unwrap();
    let pixel = |img: &[u8], x: f32| {
        let px = ((x * 0.5 + 0.5) * 64.0) as usize;
        img[(32 * 64 + px) * 4]
    };
    b.set_lights(&[light]);
    b.set_lighting(&LightingFrame {
        cluster: None,
        local_shadows: None,
        ao: None,
        probes: None,
        ibl: None,
    });
    b.submit(&packet).unwrap();
    let off = b.read_offscreen_rgba8().unwrap();
    b.set_lights(&[light]);
    b.set_lighting(&LightingFrame {
        cluster: None,
        local_shadows: Some(local),
        ao: None,
        probes: None,
        ibl: None,
    });
    b.submit(&packet).unwrap();
    let on = b.read_offscreen_rgba8().unwrap();
    let (shadowed, lit) = (0.35, 0.8);
    println!(
        "software adapter: floor at {shadowed}: {} -> {}, at {lit}: {} -> {}",
        pixel(&off, shadowed),
        pixel(&on, shadowed),
        pixel(&off, lit),
        pixel(&on, lit)
    );
    assert!(
        pixel(&on, shadowed) < pixel(&off, shadowed) / 2,
        "no shadow"
    );
    assert!(
        pixel(&on, lit).abs_diff(pixel(&off, lit)) <= 1,
        "lit floor changed"
    );
    // A one-probe volume of ambient 0.5 lights the whole floor, shadowed part included.
    let mut coeffs = [[0.0f32; 3]; 4];
    coeffs[0] = [0.5; 3];
    let vol =
        engine_render::ProbeVolume::new(glam::DVec3::ZERO, 1.0, [1, 1, 1], vec![coeffs]).unwrap();
    let probes = engine_render::ProbeFrame::of(
        &vol,
        glam::DVec3::ZERO,
        &engine_render::ProbeSettings {
            enabled: true,
            strength: 1.0,
            fade: 0.0,
        },
    )
    .unwrap();
    b.set_lights(&[light]);
    b.set_lighting(&LightingFrame {
        cluster: None,
        local_shadows: None,
        ao: None,
        probes: Some(probes),
        ibl: None,
    });
    b.submit(&packet).unwrap();
    let amb = b.read_offscreen_rgba8().unwrap();
    println!(
        "probe ambient: floor {} -> {}",
        pixel(&off, lit),
        pixel(&amb, lit)
    );
    assert!(
        pixel(&amb, shadowed) > pixel(&off, shadowed) + 40,
        "probe ambient missing"
    );
}

/// A shadowed local light adds nothing to a PBR surface (v1.43, ADR-0156): its specular, coat and
/// diffuse terms accumulate inside the light's evaluation and the shadow slot scales all of them.
/// A white metal floor facing the viewer (normal -z, the shader's view vector points to -z in this
/// identity-matrix space) under a point light: with the light's shadow on, the floor behind the
/// occluder equals the same floor with no light at all, while without shadows the light shows.
fn local_shadow_pbr_check(mut b: WgpuBackend, blocker_casts: bool) {
    use engine_render::{
        BufferDesc, BufferUsage, DirectionalLight, DistanceFog, DrawCommand, FramePacket,
        LightingFrame, LocalShadowSettings, Mat3, Mat4, MeshHandle, PassPacket, PbrMap,
        PbrMaterialDesc, PipelineDesc, ShaderId, TextureId, VertexLayout, VertexPosNormalUv,
        build_local_shadow_frame, encode_indices, encode_lit_vertices,
    };
    let mut quad = |z: f32, half: f32| {
        let v = |x: f32, y: f32| VertexPosNormalUv {
            position: [x, y, z],
            normal: [0.0, 0.0, -1.0],
            uv: [0.0, 0.0],
        };
        let verts = [
            v(-half, -half),
            v(half, -half),
            v(half, half),
            v(-half, half),
        ];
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
    };
    let (floor, blocker) = (quad(0.4, 1.0), quad(-0.1, 0.3));
    let pipeline = b
        .create_pipeline(&PipelineDesc {
            double_sided: true,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .unwrap();
    let white = [255u8; 16];
    let mut make = |casts_shadow: bool| {
        b.create_pbr_material(&PbrMaterialDesc {
            alpha_cutoff: 0.0,
            parallax: 0.0,
            sway: 0.0,
            anti_tile: 0.0,
            detail: 0.0,
            detail_metres: [1.0, 1.0],
            casts_shadow,
            label: "metal",
            base: PbrMap {
                width: 2,
                height: 2,
                rgba8: &white,
            },
            normal: None,
            orm: None,
            roughness: 0.6,
            metallic: 1.0,
            clearcoat: 0.0,
            clearcoat_roughness: 0.1,
            reflectance: 0.5,
            normal_strength: 1.0,
            occlusion_strength: 1.0,
            emissive: [0.0; 3],
        })
        .unwrap()
    };
    let (metal, blocker_metal) = (make(true), make(blocker_casts));
    let draw = |mesh, texture| DrawCommand {
        blend: false,
        pipeline,
        mesh,
        mvp: Mat4::IDENTITY,
        model: Mat4::IDENTITY,
        normal: Mat3::IDENTITY,
        base_color: [1.0; 4],
        texture: Some(texture),
        morph: 0.0,
    };
    let packet = FramePacket {
        frame_index: 0,
        light: DirectionalLight {
            direction: Vec3::new(0.0, 0.0, 1.0),
            color: [1.0; 3],
            intensity: 0.0,
            ambient: [0.02; 3],
            specular: 0.0,
        },
        fog: DistanceFog::default(),
        passes: vec![PassPacket {
            name: "main".into(),
            color_target: TextureId::BACKBUFFER,
            depth_target: Some(TextureId::DEPTH),
            clear_color: [0.0, 0.0, 0.0, 1.0],
            clear_depth: 0.0,
            draws: vec![draw(floor, metal), draw(blocker, blocker_metal)],
        }],
        ..Default::default()
    };
    let light = ExtractedLight {
        kind: LightKind::Point,
        position: Vec3::new(0.0, 0.0, -0.6),
        direction: Vec3::Z,
        color: [3.0; 3],
        range: 6.0,
        cos_inner: 1.0,
        cos_outer: 1.0,
    };
    let local = build_local_shadow_frame(
        &LocalShadowSettings {
            enabled: true,
            ..LocalShadowSettings::default()
        },
        &[light],
    )
    .unwrap();
    let pixel = |img: &[u8], x: f32| {
        let px = ((x * 0.5 + 0.5) * 64.0) as usize;
        img[(32 * 64 + px) * 4]
    };
    let mut render = |lights: &[ExtractedLight], local_shadows| {
        b.set_lights(lights);
        b.set_lighting(&LightingFrame {
            cluster: None,
            local_shadows,
            ao: None,
            probes: None,
            ibl: None,
        });
        b.submit(&packet).unwrap();
        b.read_offscreen_rgba8().unwrap()
    };
    let none = render(&[], None);
    let unshadowed = render(&[light], None);
    let shadowed = render(&[light], Some(local));
    let (dark, lit) = (0.3, 0.85);
    println!(
        "pbr floor at {dark}: no light {}, light {}, light and shadow {}; at {lit}: {} {}",
        pixel(&none, dark),
        pixel(&unshadowed, dark),
        pixel(&shadowed, dark),
        pixel(&unshadowed, lit),
        pixel(&shadowed, lit)
    );
    assert!(
        pixel(&unshadowed, dark) > pixel(&none, dark) + 20,
        "the light must show on the floor behind the occluder, or the test proves nothing"
    );
    if !blocker_casts {
        // The blocker's material casts no shadow (v1.44): the shadowed light shows as if unshadowed.
        assert!(
            pixel(&shadowed, dark).abs_diff(pixel(&unshadowed, dark)) <= 1,
            "a material with casts_shadow off still shadows"
        );
        return;
    }
    assert!(
        pixel(&shadowed, dark).abs_diff(pixel(&none, dark)) <= 1,
        "a shadowed light still shows on a PBR surface"
    );
    assert!(
        pixel(&shadowed, lit).abs_diff(pixel(&unshadowed, lit)) <= 1,
        "the lit floor changed"
    );
}

#[test]
fn software_adapter_local_shadow_hides_the_pbr_terms_of_the_light() {
    match WgpuBackend::new_offscreen_software(64, 64) {
        Ok(b) => local_shadow_pbr_check(b, true),
        Err(e) => println!("SKIP: no software adapter: {e}"),
    }
}

#[test]
fn hardware_adapter_local_shadow_hides_the_pbr_terms_of_the_light() {
    if let Some(b) = hardware_backend() {
        local_shadow_pbr_check(b, true);
    }
}

/// A material with `casts_shadow` off (v1.44, ADR-0157) leaves no shadow in the local shadow atlas:
/// the same scene as above shows the light behind the blocker.
#[test]
fn a_material_that_casts_no_shadow_leaves_the_light_alone() {
    if let Some(b) = hardware_backend() {
        local_shadow_pbr_check(b, false);
    }
    if let Ok(b) = WgpuBackend::new_offscreen_software(64, 64) {
        local_shadow_pbr_check(b, false);
    }
}
