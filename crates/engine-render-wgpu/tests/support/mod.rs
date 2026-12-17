//! Shared helpers of the Phase 27 GPU tests: adapter selection with the CI skip rules, a lit
//! quad scene and image helpers.
#![allow(dead_code)]

use engine_render::{
    BufferDesc, BufferUsage, DirectionalLight, DistanceFog, DrawCommand, FramePacket, Mat3, Mat4,
    MeshHandle, PassPacket, PipelineDesc, PipelineId, PostSettings, RenderBackend, ShaderId,
    TextureId, VertexLayout, VertexPosNormalUv, encode_indices, encode_lit_vertices,
};
use engine_render_wgpu::WgpuBackend;

/// A hardware adapter, or `None` (no adapter, a software rasteriser or a paravirtual GPU, where
/// compute and timestamp results are not trustworthy on CI).
pub fn hardware(w: u32, h: u32) -> Option<WgpuBackend> {
    let b = WgpuBackend::new_offscreen(w, h).ok()?;
    let name = b.adapter_summary().to_lowercase();
    if b.capabilities().software || name.contains("paravirtual") {
        return None;
    }
    Some(b)
}

/// Any adapter: hardware first, then the software one (WARP, lavapipe).
pub fn any(w: u32, h: u32) -> Option<WgpuBackend> {
    if std::env::var("ARC_SOFTWARE").is_ok_and(|v| v == "1") {
        return WgpuBackend::new_offscreen_software(w, h).ok();
    }
    WgpuBackend::new_offscreen(w, h)
        .or_else(|_| WgpuBackend::new_offscreen_software(w, h))
        .ok()
}

/// [`any`], or `None` with a printed skip reason; panics under `ARC_REQUIRE_ADAPTER=1` (CI jobs
/// that install a software adapter) so a missing adapter there fails instead of skipping.
pub fn any_or_skip(w: u32, h: u32, test: &str) -> Option<WgpuBackend> {
    let b = any(w, h);
    if b.is_none() {
        assert!(
            std::env::var("ARC_REQUIRE_ADAPTER").as_deref() != Ok("1"),
            "{test}: no adapter"
        );
        println!("SKIP {test}: no adapter");
    }
    b
}

/// A perspective whose inverse gives plausible sky directions for a clip-space scene.
pub fn inv_view_proj() -> Mat4 {
    glam::camera::rh::proj::directx::perspective_infinite_reverse(1.0, 1.0, 0.1).inverse()
}

pub fn lit_pipeline(b: &mut WgpuBackend) -> PipelineId {
    b.create_pipeline(&PipelineDesc {
        double_sided: false,
        label: "lit",
        shader: ShaderId::LitTextured,
        vertex_layout: VertexLayout::PosNormalUv,
    })
    .expect("pipeline")
}

/// A quad in clip space facing the camera at depth `z` (reverse-Z: larger is nearer).
pub fn quad(b: &mut WgpuBackend, x0: f32, y0: f32, x1: f32, y1: f32, z: f32) -> MeshHandle {
    let v = |x: f32, y: f32| VertexPosNormalUv {
        position: [x, y, z],
        normal: [0.0, 0.0, 1.0],
        uv: [0.0, 0.0],
    };
    let verts = [v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)];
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
    MeshHandle::new(VertexLayout::PosNormalUv, vb, 4).with_indices(ib, 6)
}

pub fn draw(pipeline: PipelineId, mesh: MeshHandle, mvp: Mat4, color: [f32; 4]) -> DrawCommand {
    DrawCommand {
        blend: false,
        pipeline,
        mesh,
        mvp,
        model: Mat4::IDENTITY,
        normal: Mat3::IDENTITY,
        base_color: color,
        texture: None,
        morph: 0.0,
    }
}

/// A frame of `draws` lit by a light along -z with intensity 1 and no ambient.
pub fn packet(draws: Vec<DrawCommand>, frame_index: u64) -> FramePacket {
    FramePacket {
        frame_index,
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
            clear_color: [0.0; 4],
            clear_depth: 0.0,
            draws,
        }],
        ..Default::default()
    }
}

pub fn post() -> PostSettings {
    PostSettings {
        inv_view_proj: inv_view_proj(),
        ..PostSettings::default()
    }
}

pub fn render(b: &mut WgpuBackend, p: &FramePacket, post: Option<&PostSettings>) -> Vec<u8> {
    b.set_post(post);
    b.submit(p).expect("submit");
    b.read_offscreen_rgba8().expect("readback")
}

pub fn px(img: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
    let i = (y * w + x) * 4;
    [img[i], img[i + 1], img[i + 2], img[i + 3]]
}

pub fn max_diff(a: &[u8], b: &[u8]) -> u8 {
    a.iter()
        .zip(b)
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0)
}

pub fn decode(v: u8) -> f32 {
    engine_render::srgb_to_linear(f32::from(v) / 255.0)
}

pub fn encode(v: f32) -> f32 {
    engine_render::linear_to_srgb(v) * 255.0
}

/// Write an RGBA8 image as a PNG (for the images the executor views).
pub fn save_png(path: &str, w: u32, h: u32, rgba: &[u8]) {
    std::fs::create_dir_all(std::path::Path::new(path).parent().expect("parent")).expect("png dir");
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).expect("png file"));
    let mut enc = png::Encoder::new(&mut f, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .expect("png header")
        .write_image_data(rgba)
        .expect("png data");
}
