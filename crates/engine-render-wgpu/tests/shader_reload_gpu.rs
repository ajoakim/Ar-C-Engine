//! Phase 50 (HOT-01): render pipelines reload from edited WGSL (ADR-0065). A temp copy of the
//! shader is watched, edited on disk, and the next `submit` draws with the new pipeline; a bad
//! edit keeps the old one and lists the error. Runs on any adapter, software included.

mod support;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use engine_render::{
    BufferDesc, BufferUsage, DirectionalLight, DistanceFog, DrawCommand, FramePacket, Mat3, Mat4,
    MeshHandle, PassPacket, PipelineDesc, RenderBackend, ShaderId, TextureId, VertexLayout,
    VertexPosColor, encode_vertices,
};
use engine_render_wgpu::WgpuBackend;

const W: usize = 64;

fn env_flag(n: &str) -> bool {
    std::env::var(n).is_ok_and(|v| v == "1")
}

fn backend() -> Option<WgpuBackend> {
    let b = support::any(W as u32, W as u32);
    if b.is_none() {
        assert!(!env_flag("ARC_REQUIRE_ADAPTER"), "no adapter");
        println!("SKIP: no adapter");
    }
    b
}

fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/shaders")
}

/// A scratch directory holding a byte-exact copy of one shipped shader.
struct Watched {
    dir: PathBuf,
    file: PathBuf,
    text: String,
    secs: u64,
}

impl Watched {
    fn new(name: &str, tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("arc_hot_{tag}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(name);
        std::fs::copy(src_dir().join(name), &file).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let w = Self {
            dir,
            file,
            text,
            secs: 1000,
        };
        w.stamp();
        w
    }

    fn stamp(&self) {
        let f = std::fs::OpenOptions::new()
            .write(true)
            .open(&self.file)
            .unwrap();
        f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(self.secs))
            .unwrap();
    }

    /// Write `text` with a fresh modified time (the watcher compares time and length).
    fn write(&mut self, text: &str) {
        std::fs::write(&self.file, text).unwrap();
        self.secs += 1000;
        self.stamp();
    }

    /// The shipped text with `from` replaced by `to` (line endings normalised first).
    fn edited(&self, from: &str, to: &str) -> String {
        let t = self.text.replace("\r\n", "\n");
        assert!(t.contains(from), "shader no longer contains {from:?}");
        t.replacen(from, to, 1)
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn frame(draw: DrawCommand) -> FramePacket {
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
            clear_color: [0.0, 0.0, 0.0, 1.0],
            clear_depth: 0.0,
            draws: vec![draw],
        }],
        ..Default::default()
    }
}

fn centre(b: &mut WgpuBackend, p: &FramePacket) -> [u8; 4] {
    b.submit(p).expect("submit");
    let img = b.read_offscreen_rgba8().expect("readback");
    support::px(&img, W, W / 2, W / 2)
}

fn notes_name(b: &WgpuBackend, file: &str) -> bool {
    b.shader_notes()
        .iter()
        .any(|n| n.starts_with(&format!("shader {file}:")))
}

/// Edit sequence shared by both shaders: a valid edit swaps, a syntax error and a wgpu-only error
/// (missing entry point) keep the previous pipeline and list the error, a good edit recovers.
fn run_sequence(
    b: &mut WgpuBackend,
    w: &mut Watched,
    name: &str,
    p: &FramePacket,
    fragment: &str,
    colour_of: impl Fn(&str) -> String,
    dominant: impl Fn([u8; 4]) -> usize,
) {
    b.watch_shaders(std::slice::from_ref(&w.dir), 1);
    let before = centre(b, p);
    assert!(b.shader_notes().is_empty());

    // Valid edit: the fragment returns a flat colour.
    let green = w.edited(fragment, &colour_of("0.0, 1.0, 0.0"));
    w.write(&green);
    let c = centre(b, p);
    assert_ne!(c, before, "the valid edit changed the picture");
    assert_eq!(dominant(c), 1, "green after the edit: {c:?}");
    assert!(b.shader_notes().is_empty());

    // Syntax error: old pipeline stays, error names the file.
    w.write("fn fs_main( {\n");
    assert_eq!(centre(b, p), c, "syntax error kept the old pipeline");
    assert!(notes_name(b, name), "{:?}", b.shader_notes());

    // Valid WGSL that wgpu rejects (no `fs_main` entry point): the error scope path.
    w.write(&green.replace("fn fs_main(", "fn fs_other("));
    assert_eq!(
        centre(b, p),
        c,
        "wgpu validation error kept the old pipeline"
    );
    assert!(notes_name(b, name), "{:?}", b.shader_notes());

    // A good edit clears the error and shows.
    w.write(&w.edited(fragment, &colour_of("0.0, 0.0, 1.0")));
    let c2 = centre(b, p);
    assert_eq!(dominant(c2), 2, "blue after recovery: {c2:?}");
    assert!(b.shader_notes().is_empty(), "{:?}", b.shader_notes());
}

fn dominant(c: [u8; 4]) -> usize {
    (0..3).max_by_key(|i| c[*i]).unwrap()
}

fn unlit_frame(b: &mut WgpuBackend) -> FramePacket {
    let pipeline = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "unlit",
            shader: ShaderId::UnlitVertexColor,
            vertex_layout: VertexLayout::PosColor,
        })
        .unwrap();
    let v = |x: f32, y: f32| VertexPosColor {
        position: [x, y, 0.5],
        color: [1.0, 0.0, 0.0],
    };
    let buffer = b
        .create_buffer(
            &BufferDesc {
                label: "tri",
                usage: BufferUsage::Vertex,
            },
            &encode_vertices(&[v(0.0, 0.9), v(-0.9, -0.9), v(0.9, -0.9)]),
        )
        .unwrap();
    frame(DrawCommand {
        blend: false,
        pipeline,
        mesh: MeshHandle::new(VertexLayout::PosColor, buffer, 3),
        mvp: Mat4::IDENTITY,
        model: Mat4::IDENTITY,
        normal: Mat3::IDENTITY,
        base_color: [1.0; 4],
        texture: None,
        morph: 0.0,
    })
}

#[test]
fn unlit_render_pipeline_reloads_and_keeps_the_old_one_on_error() {
    let Some(mut b) = backend() else { return };
    let p = unlit_frame(&mut b);
    let mut w = Watched::new("unlit_vertex_color.wgsl", "unlit");
    assert_eq!(dominant(centre(&mut b, &p)), 0, "red triangle to start");
    run_sequence(
        &mut b,
        &mut w,
        "unlit_vertex_color.wgsl",
        &p,
        "return vec4<f32>(i.color, 1.0); }\nstruct HdrOut",
        |c| format!("return vec4<f32>({c}, 1.0); }}\nstruct HdrOut"),
        dominant,
    );
}

#[test]
fn lit_render_pipeline_reloads_and_keeps_the_old_one_on_error() {
    let Some(mut b) = backend() else { return };
    let pipe = support::lit_pipeline(&mut b);
    let q = support::quad(&mut b, -0.9, -0.9, 0.9, 0.9, 0.5);
    let p = frame(support::draw(pipe, q, Mat4::IDENTITY, [1.0, 0.0, 0.0, 1.0]));
    let mut w = Watched::new("lit_textured.wgsl", "lit");
    assert_eq!(dominant(centre(&mut b, &p)), 0, "red lit quad to start");
    let head = "@fragment fn fs_main(i: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {\n  g_side = select(-1.0, 1.0, front);\n  return main_lit(i);";
    run_sequence(
        &mut b,
        &mut w,
        "lit_textured.wgsl",
        &p,
        head,
        |c| {
            format!(
                "@fragment fn fs_main(i: VsOut) -> @location(0) vec4<f32> {{\n  return vec4<f32>({c}, 1.0);"
            )
        },
        dominant,
    );
}

#[test]
fn hdr_variant_of_a_table_pipeline_reloads_too() {
    let Some(mut b) = backend() else { return };
    let pipe = support::lit_pipeline(&mut b);
    let q = support::quad(&mut b, -0.9, -0.9, 0.9, 0.9, 0.5);
    let p = frame(support::draw(pipe, q, Mat4::IDENTITY, [1.0, 0.0, 0.0, 1.0]));
    let mut w = Watched::new("lit_textured.wgsl", "hdr");
    b.watch_shaders(std::slice::from_ref(&w.dir), 1);
    let post = support::post();
    let before = support::render(&mut b, &p, Some(&post));
    let red = support::px(&before, W, W / 2, W / 2);
    assert_eq!(dominant(red), 0);
    // fs_main_hdr returns `main_lit` through `HdrOut`; make it flat blue.
    let text = w.edited(
        "var o: HdrOut;\n  o.color = main_lit(i);",
        "var o: HdrOut;\n  o.color = vec4<f32>(0.0, 0.0, 1.0, 1.0);",
    );
    w.write(&text);
    let after = support::render(&mut b, &p, Some(&post));
    let blue = support::px(&after, W, W / 2, W / 2);
    assert_eq!(dominant(blue), 2, "{blue:?}");
    assert!(b.shader_notes().is_empty());
}

/// A file whose very first edit is bad must still reload once it is fixed: the pipelines hold the
/// text from before the bad edit, so that is the text the fix has to be matched against.
#[test]
fn first_edit_bad_then_fixed_reloads() {
    let Some(mut b) = backend() else { return };
    let p = unlit_frame(&mut b);
    let mut w = Watched::new("unlit_vertex_color.wgsl", "firstbad");
    b.watch_shaders(std::slice::from_ref(&w.dir), 1);
    let before = centre(&mut b, &p);
    w.write(
        "fn fs_main( {
",
    );
    assert_eq!(centre(&mut b, &p), before, "bad edit kept the old pipeline");
    assert!(notes_name(&b, "unlit_vertex_color.wgsl"));
    let frag = "return vec4<f32>(i.color, 1.0); }
struct HdrOut";
    w.write(&w.edited(
        frag,
        "return vec4<f32>(0.0, 1.0, 0.0, 1.0); }
struct HdrOut",
    ));
    let c = centre(&mut b, &p);
    assert_eq!(
        dominant(c),
        1,
        "the fix after a bad first edit reloaded: {c:?}"
    );
    assert!(b.shader_notes().is_empty(), "{:?}", b.shader_notes());
}
