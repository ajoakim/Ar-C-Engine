//! Phase 47 (GPB-03): the live viewer app run headless on the software adapter. The window is an
//! offscreen target of the image size, so the quad fills it and the picture must equal the lab
//! image; `lab.sheet`, `lab.material` and `lab.gpu` change what is shown.

use conventional_3d::lab::{self, load_sheet, load_sheet_materials, sheet_materials_dir};
use conventional_3d::lab_live::{LabViewConfig, LabViewer};
use engine_render_wgpu::WgpuBackend;
use engine_sdk::{Engine, EngineConfig, InputEvent, KeyCode, Runtime};

const W: u32 = 192;

fn expected(sheet_name: &str, material: Option<&str>, w: u32) -> lab::RenderedImage {
    let cfg = LabViewConfig::default();
    let (mut sheet, dir) = match material {
        None => {
            let path = cfg.sheets_dir.join(format!("{sheet_name}.sheet.ron"));
            let s = load_sheet(&path).unwrap();
            let d = sheet_materials_dir(&s, Some(&path));
            (s, d)
        }
        Some(m) => (lab::Sheet::single(m, w), cfg.materials_dir.clone()),
    };
    let h = w * sheet.rows / sheet.columns;
    sheet.resolution = (w, h);
    let mats = load_sheet_materials(&sheet, &dir).unwrap();
    lab::render_sheet(&sheet, &mats).unwrap()
}

/// Mean absolute channel difference between the window pixels and a lab image of the same size.
fn mean_diff(rgba: &[u8], img: &lab::RenderedImage) -> f64 {
    let n = (img.width * img.height) as usize;
    assert_eq!(rgba.len(), n * 4);
    let mut sum = 0u64;
    for (px, p) in rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(img.rgb.as_chunks::<3>().0)
    {
        sum += (0..3).map(|c| u64::from(px[c].abs_diff(p[c]))).sum::<u64>();
    }
    sum as f64 / (n * 3) as f64
}

fn frames(rt: &mut Runtime<WgpuBackend>, app: &mut LabViewer, n: usize) {
    for _ in 0..n {
        rt.frame(app, 1.0 / 60.0).expect("frame");
    }
}

#[test]
fn viewer_shows_the_selected_sheet_material_and_renderer() {
    // A 3 x 2 sheet is 192 x 128; keep the window that size so the quad fills it.
    let Ok(backend) = WgpuBackend::new_offscreen_software(W, W * 2 / 3) else {
        println!("SKIP lab_live: no software adapter");
        return;
    };
    let cfg = LabViewConfig {
        width: W,
        window: (W, W * 2 / 3),
        ..LabViewConfig::default()
    };
    let mut app = LabViewer::new(cfg);
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    frames(&mut rt, &mut app, 2);

    let shown = rt.backend().read_offscreen_rgba8().expect("read");
    let d = mean_diff(&shown, &expected("starter", None, W));
    println!("starter vs window: mean diff {d:.3}");
    assert!(d < 1.0, "the window shows the lab image (mean diff {d})");
    if let Ok(dir) = std::env::var("ARC_LAB_PNG_DIR") {
        std::fs::create_dir_all(&dir).expect("dir");
        let img = image::RgbaImage::from_raw(W, W * 2 / 3, shown.clone()).expect("size");
        img.save(std::path::Path::new(&dir).join("live_window.png"))
            .expect("png");
    }
    let first = shown;

    // A different sheet through Vars. `relief` is 4 x 2, so its aspect differs; compare only that
    // the picture changed and no error was reported.
    rt.scene_mut().vars.set("lab.sheet", "relief").unwrap();
    frames(&mut rt, &mut app, 2);
    assert!(!app.status().starts_with("error"), "{}", app.status());
    let relief = rt.backend().read_offscreen_rgba8().expect("read");
    assert_ne!(first, relief, "the sheet changed");

    // The keys cycle the same variables: Down moves to the next sheet name.
    rt.scene_mut().vars.set("lab.sheet", "relief").unwrap();
    rt.handle_input(
        &mut app,
        &InputEvent::KeyPressed {
            key: KeyCode::Right,
            repeat: false,
        },
    );
    frames(&mut rt, &mut app, 2);
    let material = rt.scene().vars.get_text("lab.material").unwrap().to_owned();
    assert!(!material.is_empty(), "Right selects the first material");
    assert!(!app.status().starts_with("error"), "{}", app.status());

    // GPU renderer: the picture stays within the parity tolerance of the CPU one.
    rt.scene_mut().vars.set("lab.material", "").unwrap();
    rt.scene_mut().vars.set("lab.sheet", "starter").unwrap();
    frames(&mut rt, &mut app, 2);
    let cpu = rt.backend().read_offscreen_rgba8().expect("read");
    rt.scene_mut().vars.set("lab.gpu", "true").unwrap();
    frames(&mut rt, &mut app, 2);
    println!("status: {}", app.status());
    if app.status().starts_with("error") {
        // Only acceptable when the adapter cannot run compute programs at all.
        assert!(app.status().contains("cannot run"), "{}", app.status());
        return;
    }
    let gpu = rt.backend().read_offscreen_rgba8().expect("read");
    let n = cpu.len();
    let d = cpu
        .iter()
        .zip(&gpu)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum::<u64>() as f64
        / n as f64;
    println!("cpu vs gpu viewer: mean diff {d:.4}");
    assert!(d < 0.05);
    assert!(app.uploads() >= 4);
}

/// Phase 50 (HOT-01, HOT-03): edits of the lab's compute shader and of the quad's lit shader show
/// in the live viewer, and a bad edit keeps the picture and names the file in the window title.
#[test]
fn shader_edits_reach_the_live_lab_and_bad_ones_are_listed() {
    use std::path::Path;
    use std::time::{Duration, SystemTime};
    let Ok(backend) = WgpuBackend::new_offscreen_software(W, W * 2 / 3) else {
        println!("SKIP lab_live: no software adapter");
        return;
    };
    let tmp = std::env::temp_dir().join(format!("arc_lab_hot_{}", std::process::id()));
    let (pass_dir, quad_dir) = (tmp.join("pass"), tmp.join("quad"));
    std::fs::create_dir_all(&pass_dir).unwrap();
    std::fs::create_dir_all(&quad_dir).unwrap();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let pass_file = pass_dir.join("lab_pbr.wgsl");
    let quad_file = quad_dir.join("lit_textured.wgsl");
    std::fs::copy(manifest.join("src/lab_pbr.wgsl"), &pass_file).unwrap();
    std::fs::copy(
        manifest.join("../../crates/engine-render-wgpu/src/shaders/lit_textured.wgsl"),
        &quad_file,
    )
    .unwrap();
    let pass_text = std::fs::read_to_string(&pass_file).unwrap();
    let quad_text = std::fs::read_to_string(&quad_file).unwrap();
    let mut secs = 1000;
    let mut write = |f: &Path, text: &str| {
        std::fs::write(f, text).unwrap();
        secs += 1000;
        std::fs::OpenOptions::new()
            .write(true)
            .open(f)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
            .unwrap();
    };
    let edit = |t: &str, from: &str, to: &str| {
        let t = t.replace("\r\n", "\n");
        assert!(t.contains(from), "{from:?} not found");
        t.replacen(from, to, 1)
    };
    let mut backend = backend;
    backend.watch_shaders(std::slice::from_ref(&quad_dir), 1);
    let cfg = LabViewConfig {
        width: W,
        window: (W, W * 2 / 3),
        gpu: true,
        shader_dirs: vec![pass_dir.clone()],
        ..LabViewConfig::default()
    };
    let mut app = LabViewer::new(cfg);
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    frames(&mut rt, &mut app, 3);
    if app.status().starts_with("error") {
        assert!(app.status().contains("cannot run"), "{}", app.status());
        return;
    }
    let channel_means = |rgba: &[u8]| {
        let mut s = [0u64; 3];
        for p in rgba.as_chunks::<4>().0 {
            for c in 0..3 {
                s[c] += u64::from(p[c]);
            }
        }
        s.map(|v| v as f64 / (rgba.len() / 4) as f64)
    };
    let start = rt.backend().read_offscreen_rgba8().unwrap();
    let m0 = channel_means(&start);
    assert!(
        m0[1] > 5.0 && m0[2] > 5.0,
        "colour picture to start: {m0:?}"
    );

    // Compute pass: keep only red.
    let red = edit(
        &pass_text,
        "color = acc / f32(ss * ss);",
        "color = acc / f32(ss * ss) * vec3<f32>(1.0, 0.0, 0.0);",
    );
    write(&pass_file, &red);
    frames(&mut rt, &mut app, 2);
    let m1 = channel_means(&rt.backend().read_offscreen_rgba8().unwrap());
    assert!(
        m1[1] < 0.05 * m0[1] && m1[2] < 0.05 * m0[2],
        "{m0:?} -> {m1:?}"
    );
    assert!(m1[0] > 0.5 * m0[0], "red survives: {m0:?} -> {m1:?}");

    // Bad edit: picture unchanged, the file is named in the title.
    let before_bad = rt.backend().read_offscreen_rgba8().unwrap();
    write(&pass_file, "fn lab_main( {\n");
    frames(&mut rt, &mut app, 2);
    assert_eq!(rt.backend().read_offscreen_rgba8().unwrap(), before_bad);
    let title = rt.scene().window_title.clone().unwrap_or_default();
    assert!(title.contains("shader lab_pbr.wgsl:"), "{title}");

    // Back to the original text: colour returns and the error is gone.
    write(&pass_file, &pass_text);
    frames(&mut rt, &mut app, 2);
    let m2 = channel_means(&rt.backend().read_offscreen_rgba8().unwrap());
    assert!(m2[1] > 0.9 * m0[1], "{m0:?} -> {m2:?}");
    let title = rt.scene().window_title.clone().unwrap_or_default();
    assert!(!title.contains("shader "), "{title}");

    // The quad's own lit pipeline: a flat blue fragment.
    let blue = edit(
        &quad_text,
        "@fragment fn fs_main(i: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {\n  g_side = select(-1.0, 1.0, front);\n  return main_lit(i);",
        "@fragment fn fs_main(i: VsOut) -> @location(0) vec4<f32> {\n  return vec4<f32>(0.0, 0.0, 1.0, 1.0);",
    );
    write(&quad_file, &blue);
    // The window's own backend polls on submit; the viewer redraws only when dirty, so force it.
    rt.scene_mut().vars.set("lab.exposure", "1.01").unwrap();
    frames(&mut rt, &mut app, 2);
    let m3 = channel_means(&rt.backend().read_offscreen_rgba8().unwrap());
    assert!(m3[0] < 1.0 && m3[1] < 1.0 && m3[2] > 5.0, "{m3:?}");
    write(&quad_file, "fn fs_main( {\n");
    frames(&mut rt, &mut app, 2);
    assert_eq!(
        channel_means(&rt.backend().read_offscreen_rgba8().unwrap()),
        m3,
        "bad quad edit kept the old pipeline"
    );
    let title = rt.scene().window_title.clone().unwrap_or_default();
    assert!(title.contains("shader lit_textured.wgsl:"), "{title}");
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Phase 53 (SHT-04): `lab.preset` and `lab.labels` and the keys P and Enter change the picture,
/// and the window shows what the lab renders for the same preset.
#[test]
fn viewer_switches_preset_and_labels() {
    let Ok(backend) = WgpuBackend::new_offscreen_software(W, W) else {
        println!("SKIP lab_live: no software adapter");
        return;
    };
    let cfg = LabViewConfig {
        sheet: "reference".to_owned(),
        width: W,
        window: (W, W),
        ..LabViewConfig::default()
    };
    let mut app = LabViewer::new(cfg);
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    frames(&mut rt, &mut app, 2);
    let first = rt.backend().read_offscreen_rgba8().expect("read");
    assert!(!app.status().starts_with("error"), "{}", app.status());
    let key = |rt: &mut Runtime<WgpuBackend>, app: &mut LabViewer, key| {
        rt.handle_input(app, &InputEvent::KeyPressed { key, repeat: false });
    };
    // P: first preset after the sheet's own (empty) one is `studio`.
    key(&mut rt, &mut app, KeyCode::P);
    frames(&mut rt, &mut app, 2);
    assert_eq!(rt.scene().vars.get_text("lab.preset"), Some("studio"));
    assert!(!app.status().starts_with("error"), "{}", app.status());
    let studio = rt.backend().read_offscreen_rgba8().expect("read");
    assert_ne!(first, studio, "the rig changed");
    // The window equals the CPU lab image with that preset applied.
    let cfg = LabViewConfig::default();
    let path = cfg.sheets_dir.join("reference.sheet.ron");
    let mut sheet = load_sheet(&path).unwrap();
    sheet.apply_preset("studio").unwrap();
    sheet.resolution = (W, W);
    let mats = load_sheet_materials(&sheet, &sheet_materials_dir(&sheet, Some(&path))).unwrap();
    let d = mean_diff(&studio, &lab::render_sheet(&sheet, &mats).unwrap());
    assert!(d < 1.0, "window equals the lab image (mean diff {d})");
    // Enter: labels go from the sheet's (name) to `off`... the first stop is the empty value.
    key(&mut rt, &mut app, KeyCode::Enter);
    frames(&mut rt, &mut app, 2);
    assert_eq!(rt.scene().vars.get_text("lab.labels"), Some("off"));
    let unlabelled = rt.backend().read_offscreen_rgba8().expect("read");
    assert_ne!(studio, unlabelled, "labels switched off");
    // A bad value is reported and keeps the picture.
    rt.scene_mut().vars.set("lab.preset", "nope").unwrap();
    frames(&mut rt, &mut app, 2);
    assert!(app.status().starts_with("error"), "{}", app.status());
    assert_eq!(
        unlabelled,
        rt.backend().read_offscreen_rgba8().expect("read")
    );
}
