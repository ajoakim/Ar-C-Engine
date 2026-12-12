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
