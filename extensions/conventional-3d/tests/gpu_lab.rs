//! Phase 47 (GPB-01, GPB-02, GPB-07): the WGSL PBR pass of the material lab against the CPU
//! reference renderer, and per-OS goldens of the GPU image on the software adapter.
//!
//! Parity: the CPU renderer is platform independent (no libm calls), so the same CPU image is the
//! truth on every operating system; the GPU image must stay within the tolerance below. The
//! parity test also runs on the hardware adapter (it needs no golden) and skips on paravirtual
//! adapters. Goldens come from the software adapter only (WARP on Windows, lavapipe on Linux; no
//! software Metal adapter exists, so macOS has none) and never from hardware. Environment, as in
//! `image_diff.rs`: `ARC_REQUIRE_ADAPTER=1` (a missing adapter fails), `ARC_UPDATE_GOLDENS=1`
//! (rewrite goldens), `ARC_REQUIRE_GOLDENS=1` (a missing golden fails). On Windows,
//! `WGPU_DX12_COMPILER=fxc|dxc` selects the shader compiler.

use std::path::{Path, PathBuf};

use conventional_3d::lab::{
    Depth, FilterMode, Projection, RenderedImage, Sheet, load_sheet, load_sheet_slots,
    render_sheet, sheet_materials_dir, sheet_models_dir,
};
use conventional_3d::lab_env::EnvMode;
use conventional_3d::lab_gpu::{GpuSheet, STORAGE_BUFFERS};
use engine_render::RenderBackend;
use engine_render_wgpu::WgpuBackend;

fn env_flag(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v == "1")
}

fn sheet_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets/sheets")
        .join(format!("{name}.sheet.ron"))
}

/// A shipped sheet at a test resolution (the grid and look are the file's).
fn load(name: &str, w: u32, h: u32) -> (Sheet, Vec<conventional_3d::material_file::MaterialData>) {
    let path = sheet_path(name);
    let mut sheet = load_sheet(&path).expect("sheet");
    sheet.resolution = (w, h);
    sheet.validate().expect("valid");
    let mats = load_sheet_slots(
        &sheet,
        &sheet_materials_dir(&sheet, Some(&path)),
        &sheet_models_dir(&sheet, Some(&path)),
    )
    .expect("materials");
    (sheet, mats)
}

/// The shipped reference sheet turns the Phase 56 options on; the older parity scenes below keep
/// their strict bound by pinning the Phase 55 look (the shipped look is `deep_relief`'s).
fn pin_phase55(sheet: &mut Sheet) {
    sheet.depth = Depth::Standard;
    sheet.self_shadow = false;
    sheet.projection = Projection::LatLong;
    sheet.auto_exposure = false;
}

fn gpu_render(
    b: &mut WgpuBackend,
    sheet: &Sheet,
    mats: &[conventional_3d::material_file::MaterialData],
) -> RenderedImage {
    GpuSheet::new(sheet, mats)
        .expect("pack")
        .run_blocking(|bufs, passes, read| b.run_program(bufs, passes, read))
        .expect("gpu run")
        .0
}

#[derive(Debug)]
struct Delta {
    max: u8,
    mean: f64,
    /// Pixels whose largest channel delta is above 1.
    over1: usize,
    /// Pixels whose largest channel delta is above 2.
    over2: usize,
    pixels: usize,
}

fn delta(a: &RenderedImage, b: &RenderedImage) -> Delta {
    assert_eq!((a.width, a.height), (b.width, b.height));
    let (mut max, mut sum, mut over1, mut over2) = (0u8, 0u64, 0usize, 0usize);
    for (pa, pb) in a
        .rgb
        .as_chunks::<3>()
        .0
        .iter()
        .zip(b.rgb.as_chunks::<3>().0)
    {
        let d = (0..3).map(|c| pa[c].abs_diff(pb[c])).max().unwrap_or(0);
        max = max.max(d);
        sum += pa
            .iter()
            .zip(pb)
            .map(|(x, y)| u64::from(x.abs_diff(*y)))
            .sum::<u64>();
        over1 += usize::from(d > 1);
        over2 += usize::from(d > 2);
    }
    Delta {
        max,
        mean: sum as f64 / a.rgb.len() as f64,
        over1,
        over2,
        pixels: a.rgb.len() / 3,
    }
}

/// Scenes: shipped sheets at a small resolution (grid and look are the file's).
/// `model` is the Phase 48 sheet: a sphere, the Blender sample GLB with its own material and with a
/// starter material.
const SCENES: [(&str, u32, u32); 4] = [
    ("starter", 288, 192),
    ("relief", 384, 192),
    ("model", 576, 192),
    // Nine scans, the photo-rim preset and name labels (Phase 53).
    ("reference", 480, 480),
];

/// GPU against CPU. The software adapters (WARP under FXC and DXC) measured bit-identical to the CPU
/// image and the hardware adapter (Intel Arc, Vulkan) differed by one level in a few hundredths of
/// a percent of the pixels: both run the same f32 operations in the same order and differ only in
/// the last bits of `sqrt`, division and fused multiply-add, which can flip an 8-bit rounding. So
/// the bound is one level of rounding plus one of margin for other drivers: every channel within 2,
/// at most 0.02 percent of the pixels off by more than 1, mean error below 0.01 level. A wrong
/// formula, a mis-indexed map or a lost parallax step moves whole regions by many levels and fails
/// all three (see the negative control).
const MAX_DELTA: u8 = 2;
const MAX_OVER1_FRACTION: f64 = 0.0002;
const MAX_MEAN: f64 = 0.01;

/// The `reference` sheet at its shipped 1200 x 1200 is checked against a measured noise floor instead
/// (ADR-0068). Its remaining GPU/CPU differences are not rounding of the shading: a parallax march
/// that grazes a height step to within one ulp takes the other branch. The CPU renderer does the
/// same against itself: moving the camera distance by 1 to 3 ulp changes 2 to 3 of its 1.44 million
/// pixels by 8 to 57 levels (always parallax materials; the same pixel, (491, 650), is the one the
/// Intel Arc differs on by 8). So: at most 8 pixels may differ by more than 2 levels (floor 3),
/// none by more than 64 (floor 57), and the mean bound stays.
const FULL_MAX_BAD: usize = 8;
const FULL_MAX_DELTA: u8 = 64;

fn assert_within(label: &str, d: &Delta) {
    println!("{label}: {d:?}");
    assert!(d.max <= MAX_DELTA, "{label}: max channel delta {}", d.max);
    assert!(
        (d.over1 as f64) <= MAX_OVER1_FRACTION * d.pixels as f64,
        "{label}: {} of {} pixels off by more than 1",
        d.over1,
        d.pixels
    );
    assert!(d.mean <= MAX_MEAN, "{label}: mean delta {}", d.mean);
}

/// Deep relief variants (ADR-0071). Same as `assert_within` except for the branch flips of
/// ADR-0068 (4): at the shipped sheet's 480 x 480 one pixel of the hardware image differs by 13
/// levels, and the CPU renderer differs from itself on that very pixel by 13 when the camera
/// distance moves by one ulp (`lab_reference::branch_flips_are_the_cpu_noise_floor`). So up to two
/// pixels may exceed 2 levels, none 32, and the mean bound stays.
const RELIEF_MAX_BAD: usize = 2;
const RELIEF_MAX_DELTA: u8 = 32;

fn assert_within_relief(label: &str, d: &Delta) {
    println!("{label}: {d:?}");
    assert!(
        d.max <= RELIEF_MAX_DELTA,
        "{label}: max channel delta {}",
        d.max
    );
    assert!(
        d.over2 <= RELIEF_MAX_BAD,
        "{label}: {} pixels over 2",
        d.over2
    );
    assert!(d.mean <= MAX_MEAN, "{label}: mean delta {}", d.mean);
}

fn parity(label: &str, b: &mut WgpuBackend) {
    println!("{label}: adapter {}", b.adapter_summary());
    for (name, w, h) in SCENES {
        let (mut sheet, mats) = load(name, w, h);
        pin_phase55(&mut sheet);
        let cpu = render_sheet(&sheet, &mats).expect("cpu");
        let gpu = gpu_render(b, &sheet, &mats);
        assert_within(&format!("{label} {name} {w}x{h}"), &delta(&cpu, &gpu));
        if let Ok(dir) = std::env::var("ARC_LAB_PNG_DIR") {
            std::fs::create_dir_all(&dir).expect("dir");
            let at = |kind: &str| Path::new(&dir).join(format!("{label}_{name}_{kind}.png"));
            gpu.write_png(&at("gpu")).expect("png");
            cpu.write_png(&at("cpu")).expect("png");
        }
    }
}

/// Phase 55 variants of the shipped sheets: trilinear mips and the two environments, on spheres
/// (normal map, bump, parallax) and on the mesh path.
const FIDELITY: [(&str, &str, u32, u32, FilterMode, EnvMode); 5] = [
    (
        "relief-trilinear",
        "relief",
        384,
        192,
        FilterMode::Trilinear,
        EnvMode::Off,
    ),
    (
        "relief-studio",
        "relief",
        384,
        192,
        FilterMode::Bilinear,
        EnvMode::Studio,
    ),
    (
        "model-trilinear-daylight",
        "model",
        576,
        192,
        FilterMode::Trilinear,
        EnvMode::Daylight,
    ),
    (
        "reference-trilinear-studio",
        "reference",
        480,
        480,
        FilterMode::Trilinear,
        EnvMode::Studio,
    ),
    (
        "reference-trilinear-daylight",
        "reference",
        480,
        480,
        FilterMode::Trilinear,
        EnvMode::Daylight,
    ),
];

fn fidelity(label: &str, b: &mut WgpuBackend) {
    for (name, sheet_name, w, h, filter, env) in FIDELITY {
        let (mut sheet, mats) = load(sheet_name, w, h);
        pin_phase55(&mut sheet);
        sheet.filter = filter;
        sheet.environment = env;
        let cpu = render_sheet(&sheet, &mats).expect("cpu");
        let gpu = gpu_render(b, &sheet, &mats);
        assert_within(&format!("{label} {name} {w}x{h}"), &delta(&cpu, &gpu));
        if let Ok(dir) = std::env::var("ARC_LAB_PNG_DIR") {
            std::fs::create_dir_all(&dir).expect("dir");
            gpu.write_png(&Path::new(&dir).join(format!("{label}_{name}_gpu.png")))
                .expect("png");
            cpu.write_png(&Path::new(&dir).join(format!("{label}_{name}_cpu.png")))
                .expect("png");
        }
    }
}

/// Phase 56 variants (ADR-0071): deep parallax with self-shadow, true displacement, the sinusoidal
/// projection and metered exposure, on spheres, on the mesh path (displacement falls back to deep
/// parallax) and on the shipped reference sheet (which turns them all on).
const DEEP: [(&str, &str, u32, u32, &str); 5] = [
    ("relief-deep-shadow", "relief", 384, 192, "deep+shadow"),
    ("relief-displace", "relief", 384, 192, "displace"),
    ("starter-sinusoidal", "starter", 288, 192, "sinusoidal"),
    (
        "model-displace-shadow",
        "model",
        576,
        192,
        "displace+shadow",
    ),
    ("reference-shipped", "reference", 480, 480, "shipped"),
];

fn apply_depth_variant(sheet: &mut Sheet, how: &str) {
    for part in how.split('+') {
        match part {
            "deep" => sheet.depth = Depth::Deep,
            "displace" => sheet.depth = Depth::Displace,
            "shadow" => sheet.self_shadow = true,
            "sinusoidal" => sheet.projection = Projection::Sinusoidal,
            "shipped" => {}
            other => panic!("unknown variant {other}"),
        }
    }
}

fn deep_relief(label: &str, b: &mut WgpuBackend) {
    for (name, sheet_name, w, h, how) in DEEP {
        let (mut sheet, mats) = load(sheet_name, w, h);
        apply_depth_variant(&mut sheet, how);
        let cpu = render_sheet(&sheet, &mats).expect("cpu");
        let gpu = gpu_render(b, &sheet, &mats);
        assert_within_relief(&format!("{label} {name} {w}x{h}"), &delta(&cpu, &gpu));
        if let Ok(dir) = std::env::var("ARC_LAB_PNG_DIR") {
            std::fs::create_dir_all(&dir).expect("dir");
            gpu.write_png(&Path::new(&dir).join(format!("{label}_{name}_gpu.png")))
                .expect("png");
            cpu.write_png(&Path::new(&dir).join(format!("{label}_{name}_cpu.png")))
                .expect("png");
        }
    }
}

#[test]
fn deep_relief_variants_match_on_the_software_adapter() {
    if let Some(mut b) = software() {
        deep_relief("software", &mut b);
    }
}

#[test]
fn deep_relief_variants_match_on_the_hardware_adapter() {
    let Ok(mut b) = WgpuBackend::new_offscreen(16, 16) else {
        println!("SKIP gpu_lab: no hardware adapter");
        return;
    };
    if b.capabilities().software
        || b.adapter_summary().to_lowercase().contains("paravirtual")
        || !b.program_supported(STORAGE_BUFFERS)
    {
        println!("SKIP gpu_lab: no suitable hardware adapter");
        return;
    }
    deep_relief("hardware", &mut b);
}

#[test]
fn fidelity_variants_match_on_the_software_adapter() {
    if let Some(mut b) = software() {
        fidelity("software", &mut b);
    }
}

#[test]
fn fidelity_variants_match_on_the_hardware_adapter() {
    let Ok(mut b) = WgpuBackend::new_offscreen(16, 16) else {
        println!("SKIP gpu_lab: no hardware adapter");
        return;
    };
    if b.capabilities().software
        || b.adapter_summary().to_lowercase().contains("paravirtual")
        || !b.program_supported(STORAGE_BUFFERS)
    {
        println!("SKIP gpu_lab: no suitable hardware adapter");
        return;
    }
    fidelity("hardware", &mut b);
}

fn software() -> Option<WgpuBackend> {
    match WgpuBackend::new_offscreen_software(16, 16) {
        Ok(b) if b.program_supported(STORAGE_BUFFERS) => Some(b),
        Ok(_) => {
            println!("SKIP gpu_lab: software adapter cannot run compute programs");
            None
        }
        Err(e) => {
            assert!(!env_flag("ARC_REQUIRE_ADAPTER"), "no software adapter: {e}");
            println!("SKIP gpu_lab: no software adapter ({e})");
            None
        }
    }
}

#[test]
fn gpu_matches_cpu_on_the_software_adapter() {
    if let Some(mut b) = software() {
        parity("software", &mut b);
    }
}

#[test]
fn gpu_matches_cpu_on_the_hardware_adapter() {
    let Ok(mut b) = WgpuBackend::new_offscreen(16, 16) else {
        println!("SKIP gpu_lab: no hardware adapter");
        return;
    };
    if b.capabilities().software || b.adapter_summary().to_lowercase().contains("paravirtual") {
        println!("SKIP gpu_lab: software or paravirtual adapter");
        return;
    }
    if !b.program_supported(STORAGE_BUFFERS) {
        println!("SKIP gpu_lab: adapter cannot run compute programs");
        return;
    }
    parity("hardware", &mut b);
}

/// The metallic x roughness matrix (ADR-0155) through both renderers at 96 px per cell: 66 spheres
/// from a mirror-smooth metal to a rough dielectric, the strictest check of the specular lobe, the
/// multiple-scattering compensation and the ambient albedo fit.
fn matrix_parity(label: &str, b: &mut WgpuBackend) {
    use conventional_3d::lab_sheets::{all, matrix};
    // The procedural sheet (99 generated materials, trilinear, metered exposure) at 64 px a cell.
    for (name, (mut sheet, mats), cell) in
        [("matrix", matrix(), 96), ("all", all().expect("all"), 64)]
    {
        sheet.resolution = (sheet.columns * cell, sheet.rows * cell);
        sheet.validate().expect("valid");
        let cpu = render_sheet(&sheet, &mats).expect("cpu");
        let gpu = gpu_render(b, &sheet, &mats);
        assert_within(&format!("{label} {name}"), &delta(&cpu, &gpu));
        if let Ok(dir) = std::env::var("ARC_LAB_PNG_DIR") {
            std::fs::create_dir_all(&dir).expect("dir");
            gpu.write_png(&Path::new(&dir).join(format!("{label}_{name}_gpu.png")))
                .expect("png");
            cpu.write_png(&Path::new(&dir).join(format!("{label}_{name}_cpu.png")))
                .expect("png");
        }
    }
}

#[test]
fn matrix_matches_cpu_on_the_software_adapter() {
    if let Some(mut b) = software() {
        matrix_parity("software", &mut b);
    }
}

#[test]
fn matrix_matches_cpu_on_the_hardware_adapter() {
    let Ok(mut b) = WgpuBackend::new_offscreen(16, 16) else {
        println!("SKIP gpu_lab: no hardware adapter");
        return;
    };
    if b.capabilities().software
        || b.adapter_summary().to_lowercase().contains("paravirtual")
        || !b.program_supported(STORAGE_BUFFERS)
    {
        println!("SKIP gpu_lab: no suitable hardware adapter");
        return;
    }
    matrix_parity("hardware", &mut b);
}

/// The reference sheet at its shipped size against the measured noise floor (see `FULL_MAX_BAD`).
fn full_reference(b: &mut WgpuBackend, label: &str) {
    let (sheet, mats) = load("reference", 1200, 1200);
    let d = delta(
        &render_sheet(&sheet, &mats).expect("cpu"),
        &gpu_render(b, &sheet, &mats),
    );
    println!("{label} reference 1200x1200: {d:?}");
    assert!(d.max <= FULL_MAX_DELTA, "{label}: max delta {}", d.max);
    assert!(
        d.over2 <= FULL_MAX_BAD,
        "{label}: {} pixels over 2",
        d.over2
    );
    assert!(d.mean <= MAX_MEAN, "{label}: mean delta {}", d.mean);
}

#[test]
fn reference_sheet_at_full_size_stays_within_the_noise_floor() {
    if let Some(mut b) = software() {
        full_reference(&mut b, "software");
    }
    if let Ok(mut b) = WgpuBackend::new_offscreen(16, 16)
        && !b.capabilities().software
        && !b.adapter_summary().to_lowercase().contains("paravirtual")
        && b.program_supported(STORAGE_BUFFERS)
    {
        full_reference(&mut b, "hardware");
    }
}

/// The comparison is not vacuous: the GPU image of a sheet with 3 percent more exposure, a
/// 5 degree different key light or no parallax is far outside the tolerance of the CPU image.
#[test]
fn comparison_fails_on_small_differences() {
    let Some(mut b) = software() else { return };
    let (sheet, mats) = load("relief", 384, 192);
    let cpu = render_sheet(&sheet, &mats).expect("cpu");
    let mut brighter = sheet.clone();
    brighter.exposure *= 1.03;
    let d = delta(&cpu, &gpu_render(&mut b, &brighter, &mats));
    println!("exposure +3 percent: {d:?}");
    assert!(d.max > MAX_DELTA || d.mean > MAX_MEAN);
    let mut turned = sheet.clone();
    turned.lights[0].direction[1] -= 0.08;
    let d = delta(&cpu, &gpu_render(&mut b, &turned, &mats));
    println!("key light turned: {d:?}");
    assert!(d.max > MAX_DELTA || d.mean > MAX_MEAN);
    let mut flat = mats.clone();
    for m in &mut flat {
        m.file.parallax_scale = 0.0;
    }
    let d = delta(&cpu, &gpu_render(&mut b, &sheet, &flat));
    println!("parallax off: {d:?}");
    assert!(d.max > MAX_DELTA || d.mean > MAX_MEAN);
    // The Phase 56 switches are not vacuous either: a GPU image with self-shadow, or with
    // displacement, is far from the CPU image without it.
    for (what, depth, shadow) in [
        ("self-shadow", Depth::Standard, true),
        ("displacement", Depth::Displace, false),
    ] {
        let mut other = sheet.clone();
        (other.depth, other.self_shadow) = (depth, shadow);
        let d = delta(&cpu, &gpu_render(&mut b, &other, &mats));
        println!("{what} only on the GPU: {d:?}");
        assert!(d.max > MAX_DELTA || d.mean > MAX_MEAN, "{what}");
    }
}

/// GPB-07 on both renderers: flat, normal-map, bump and parallax cells of one material differ
/// from each other, and the GPU shows the same differences as the CPU (parity is asserted above).
#[test]
fn relief_modes_change_the_picture() {
    let (sheet, mats) = load("relief", 384, 192);
    let cpu = render_sheet(&sheet, &mats).expect("cpu");
    let cell = |img: &RenderedImage, col: u32, row: u32| -> Vec<u8> {
        let (cw, ch) = (img.width / 4, img.height / 2);
        let mut out = Vec::new();
        for y in row * ch..(row + 1) * ch {
            let o = ((y * img.width + col * cw) * 3) as usize;
            out.extend_from_slice(&img.rgb[o..o + (cw * 3) as usize]);
        }
        out
    };
    let mean_diff = |a: &[u8], b: &[u8]| {
        a.iter()
            .zip(b)
            .map(|(x, y)| f64::from(x.abs_diff(*y)))
            .sum::<f64>()
            / a.len() as f64
    };
    for row in 0..2 {
        let c: Vec<Vec<u8>> = (0..4).map(|col| cell(&cpu, col, row)).collect();
        // flat vs normal, flat vs bump and normal vs parallax are clearly different pictures;
        // normal and bump come from the same height field so they are close but not identical.
        assert!(mean_diff(&c[0], &c[1]) > 2.0, "row {row} flat vs normal");
        assert!(mean_diff(&c[0], &c[2]) > 2.0, "row {row} flat vs bump");
        assert!(
            mean_diff(&c[1], &c[3]) > 2.0,
            "row {row} normal vs parallax"
        );
        assert_ne!(c[1], c[2], "row {row} normal vs bump");
    }
}

// ------------------------------------------------------------------------------------ goldens

fn platform_dir() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

fn golden_path(dir: &str, scene: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(dir)
        .join(format!("{scene}.png"))
}

fn read_rgb(path: &Path) -> RenderedImage {
    let img = image::open(path).expect("golden png").to_rgb8();
    RenderedImage {
        width: img.width(),
        height: img.height(),
        rgb: img.into_raw(),
    }
}

/// Compare with the golden, write it in update mode, skip (or fail when required) when missing.
/// `tol` is the largest channel delta and `max_bad` the most pixels allowed above it.
fn check_golden(dir: &str, scene: &str, img: &RenderedImage, tol: u8, max_bad: usize) {
    let path = golden_path(dir, scene);
    if env_flag("ARC_UPDATE_GOLDENS") {
        // Rewritten by `update_goldens_and_write_the_contact_sheet`, in one place.
        println!("SKIP golden check: update mode");
        return;
    }
    if !path.exists() {
        assert!(
            !env_flag("ARC_REQUIRE_GOLDENS"),
            "missing golden {}",
            path.display()
        );
        println!("SKIP golden: {} does not exist", path.display());
        return;
    }
    let golden = read_rgb(&path);
    assert_eq!(
        (golden.width, golden.height),
        (img.width, img.height),
        "{scene}: size"
    );
    let (mut max, mut bad) = (0u8, 0usize);
    for (a, g) in img
        .rgb
        .as_chunks::<3>()
        .0
        .iter()
        .zip(golden.rgb.as_chunks::<3>().0)
    {
        let d = (0..3).map(|c| a[c].abs_diff(g[c])).max().unwrap_or(0);
        max = max.max(d);
        bad += usize::from(d > tol);
    }
    println!("golden {dir}/{scene}: max delta {max}, {bad} pixels above {tol}");
    assert!(
        bad <= max_bad,
        "{scene}: {bad} pixels differ by more than {tol} (max {max})"
    );
}

/// The CPU renderer is deterministic across platforms (no libm), so one golden serves every
/// operating system and compares exactly.
#[test]
fn cpu_image_matches_the_shared_golden() {
    for (name, w, h) in SCENES {
        let (sheet, mats) = load(name, w, h);
        let cpu = render_sheet(&sheet, &mats).expect("cpu");
        check_golden("cpu", name, &cpu, 0, 0);
    }
}

/// Per-OS golden of the GPU image on the software adapter (WARP, lavapipe); never hardware.
#[test]
fn gpu_image_matches_the_per_os_golden() {
    let Some(mut b) = software() else { return };
    // `reference` has a CPU golden and the parity bound above, but no per-OS golden: none can be
    // made for Linux from a Windows machine and parity already pins the GPU image to the CPU's.
    for (name, w, h) in SCENES.into_iter().filter(|s| s.0 != "reference") {
        let (sheet, mats) = load(name, w, h);
        let gpu = gpu_render(&mut b, &sheet, &mats);
        // Same tolerance as the image-diff suite: 2 of 255, a few pixels.
        check_golden(platform_dir(), name, &gpu, 2, 4);
    }
}

// ------------------------------------------------------------------------ visual regression gate

/// Where CI collects images (`image-diff` artifacts), as for the other image tests.
fn artifact_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/image-diff")
}

/// One row of a contact sheet: the image before, the image after, and their difference times 8.
fn contact_row(before: Option<&RenderedImage>, after: &RenderedImage) -> RenderedImage {
    let (w, h) = (after.width as usize, after.height as usize);
    let mut rgb = vec![40u8; w * 3 * h * 3];
    for y in 0..h {
        for x in 0..w {
            let o = (y * w + x) * 3;
            for c in 0..3 {
                let a = after.rgb[o + c];
                let b = before
                    .filter(|b| (b.width, b.height) == (after.width, after.height))
                    .map_or(a, |b| b.rgb[o + c]);
                let d = (u16::from(a.abs_diff(b)) * 8).min(255) as u8;
                for (k, v) in [b, a, d].into_iter().enumerate() {
                    rgb[(y * w * 3 + k * w + x) * 3 + c] = v;
                }
            }
        }
    }
    RenderedImage {
        width: (w * 3) as u32,
        height: h as u32,
        rgb,
    }
}

/// Stack rows (left aligned, grey padding) and write `target/image-diff/<name>.png`.
fn write_contact_sheet(name: &str, rows: &[RenderedImage]) -> PathBuf {
    let width = rows.iter().map(|r| r.width).max().unwrap_or(1);
    let height: u32 = rows.iter().map(|r| r.height).sum();
    let mut rgb = vec![40u8; (width * height * 3) as usize];
    let mut y0 = 0;
    for r in rows {
        for y in 0..r.height {
            let (src, dst) = (
                (y * r.width * 3) as usize,
                (((y0 + y) * width) * 3) as usize,
            );
            rgb[dst..dst + (r.width * 3) as usize]
                .copy_from_slice(&r.rgb[src..src + (r.width * 3) as usize]);
        }
        y0 += r.height;
    }
    let path = artifact_dir().join(format!("{name}.png"));
    std::fs::create_dir_all(artifact_dir()).expect("artifact dir");
    RenderedImage { width, height, rgb }
        .write_png(&path)
        .expect("contact sheet");
    path
}

/// REG-02: with `ARC_UPDATE_GOLDENS=1` rewrite every lab golden (the shared CPU goldens of all
/// scenes, and on a software adapter the per-OS GPU goldens) and write
/// `target/image-diff/lab-contact-sheet.png`: one row per golden, left to right the old golden
/// (grey when there was none), the new image and their difference times 8. Run it with
/// `scripts/update-lab-goldens.sh`; look at the sheet before committing the goldens.
#[test]
fn update_goldens_and_write_the_contact_sheet() {
    if !env_flag("ARC_UPDATE_GOLDENS") {
        println!("SKIP: set ARC_UPDATE_GOLDENS=1 (scripts/update-lab-goldens.sh) to regenerate");
        return;
    }
    let mut gpu = software();
    let mut rows = Vec::new();
    let mut rewrite = |dir: &str, scene: &str, img: &RenderedImage| {
        let path = golden_path(dir, scene);
        let before = path.exists().then(|| read_rgb(&path));
        std::fs::create_dir_all(path.parent().unwrap()).expect("dir");
        img.write_png(&path).expect("write golden");
        println!("wrote golden {}", path.display());
        rows.push(contact_row(before.as_ref(), img));
    };
    for (name, w, h) in SCENES {
        let (sheet, mats) = load(name, w, h);
        rewrite("cpu", name, &render_sheet(&sheet, &mats).expect("cpu"));
        if name != "reference"
            && let Some(b) = gpu.as_mut()
        {
            rewrite(platform_dir(), name, &gpu_render(b, &sheet, &mats));
        }
    }
    let path = write_contact_sheet("lab-contact-sheet", &rows);
    println!("contact sheet: {}", path.display());
}

/// REG-01 bound: the reference sheet as the GPU draws it (or any variant) against the shared CPU
/// golden. The relief bound of `deep_relief` (ADR-0071): at most two pixels over 2 levels, none
/// over 32, the common mean bound and the common 0.02 percent of pixels over 1. Tight enough
/// that every control in `visual_gate_catches_visible_changes` fails it.
fn gate(actual: &RenderedImage, golden: &RenderedImage) -> Result<Delta, String> {
    let d = delta(actual, golden);
    let bad = if d.max > RELIEF_MAX_DELTA {
        Some(format!("max channel delta {}", d.max))
    } else if d.over2 > RELIEF_MAX_BAD {
        Some(format!("{} pixels over 2 levels", d.over2))
    } else if d.over1 as f64 > MAX_OVER1_FRACTION * d.pixels as f64 {
        Some(format!("{} pixels over 1 level", d.over1))
    } else if d.mean > MAX_MEAN {
        Some(format!("mean delta {}", d.mean))
    } else {
        None
    };
    bad.map_or(Ok(d), Err)
}

fn reference_golden() -> RenderedImage {
    let path = golden_path("cpu", "reference");
    assert!(path.exists(), "missing {}", path.display());
    read_rgb(&path)
}

/// Gate a render; on failure write `target/image-diff/lab-gate-<name>.png` (golden, actual,
/// difference times 8) for the CI artifact before reporting.
fn gate_or_report(
    name: &str,
    actual: &RenderedImage,
    golden: &RenderedImage,
) -> Result<(), String> {
    gate(actual, golden).map(drop).inspect_err(|_| {
        let p = write_contact_sheet(
            &format!("lab-gate-{name}"),
            &[contact_row(Some(golden), actual)],
        );
        println!("gate failed, contact sheet {}", p.display());
    })
}

/// REG-01: the reference sheet, drawn by the GPU pass on the software adapter (WARP or lavapipe),
/// stays within the gate bound of the shared CPU golden on every operating system that has one.
#[test]
fn visual_gate_software_adapter_matches_the_reference_golden() {
    let Some(mut b) = software() else { return };
    let (w, h) = (480, 480);
    let (sheet, mats) = load("reference", w, h);
    let golden = reference_golden();
    assert_eq!((golden.width, golden.height), (w, h));
    let actual = gpu_render(&mut b, &sheet, &mats);
    gate_or_report("software-adapter", &actual, &golden).expect("visual gate");
    println!("visual gate: {:?}", delta(&actual, &golden));
}

/// REG-01, the same gate on the CPU image needs no adapter: it must be exactly the golden, and a
/// modest visible change of the sheet (each control below) must not get through the gate. These
/// are the negative controls: if the gate ever passes one of them it checks nothing.
#[test]
fn visual_gate_catches_visible_changes() {
    let (sheet, mats) = load("reference", 480, 480);
    let golden = reference_golden();
    let same = render_sheet(&sheet, &mats).expect("cpu");
    assert_eq!(same, golden, "the CPU image is the golden");
    gate(&same, &golden).expect("unchanged sheet passes");
    type Change = (&'static str, fn(&mut Sheet));
    // (A plain exposure change is no control here: the shipped sheet meters its exposure, which
    // divides a scale factor out again.)
    let changes: [Change; 8] = [
        ("ambient-10-percent", |s| s.ambient *= 1.1),
        ("auto-exposure-off", |s| s.auto_exposure = false),
        ("key-light-turned", |s| s.lights[0].direction[1] -= 0.08),
        ("depth-standard", |s| s.depth = Depth::Standard),
        ("self-shadow-off", |s| s.self_shadow = false),
        ("projection-latlong", |s| s.projection = Projection::LatLong),
        ("environment-daylight", |s| {
            s.environment = EnvMode::Daylight
        }),
        ("filter-bilinear", |s| s.filter = FilterMode::Bilinear),
    ];
    for (name, change) in changes {
        let mut s = sheet.clone();
        change(&mut s);
        let img = render_sheet(&s, &mats).expect("cpu");
        let verdict = gate(&img, &golden).map(drop);
        println!("control {name}: {verdict:?}");
        assert!(verdict.is_err(), "the gate let `{name}` through");
    }
    // A swapped pair of materials is a different picture, not a tolerance question.
    let mut s = sheet.clone();
    let mut swapped = mats.clone();
    s.materials.swap(0, 1);
    swapped.swap(0, 1);
    let img = render_sheet(&s, &swapped).expect("cpu");
    assert!(gate(&img, &golden).is_err());
    // On the software adapter too: the GPU image of a changed sheet fails the same gate.
    if let Some(mut b) = software() {
        let mut s = sheet.clone();
        s.ambient *= 1.1;
        let img = gpu_render(&mut b, &s, &mats);
        assert!(gate(&img, &golden).is_err());
    }
}
