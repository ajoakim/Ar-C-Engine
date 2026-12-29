//! Phase 56 (DSP-01..03, ADR-0071): deep parallax, height-field self-shadow, true displacement,
//! the sinusoidal projection and metered exposure on the CPU renderer. GPU parity of the same
//! features is `gpu_lab.rs`.

use std::path::Path;
use std::sync::Arc;

use conventional_3d::MaterialData;
use conventional_3d::import::ImportedTexture;
use conventional_3d::lab::{
    Depth, FilterMode, Projection, RenderedImage, Sheet, load_sheet, load_sheet_slots, parse_sheet,
    render_jobs, render_sheet, render_sheet_jobs, sheet_materials_dir, sheet_models_dir,
};
use conventional_3d::lab_env::EnvMode;
use conventional_3d::material_file::parse_material;

/// Deterministic white noise in `0..=255`.
fn hash(x: u32, y: u32) -> u8 {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 255) as u8
}

fn texture(size: u32, f: impl Fn(u32, u32) -> [u8; 3]) -> ImportedTexture {
    let mut rgba8 = Vec::new();
    for y in 0..size {
        for x in 0..size {
            let c = f(x, y);
            rgba8.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    ImportedTexture {
        width: size,
        height: size,
        rgba8,
    }
}

/// A rough pebble-like height field (4 x 4 cell noise) on a white material.
fn pebbles(ron: &str) -> MaterialData {
    MaterialData {
        name: "pebbles".into(),
        file: parse_material(ron).unwrap(),
        albedo: Some(texture(64, |x, y| {
            let v = hash(x / 4 + 7, y / 4 + 3);
            [v, v, v]
        })),
        normal: None,
        roughness: None,
        metallic: None,
        ao: None,
        height: Some(texture(64, |x, y| {
            let v = hash(x / 4, y / 4);
            [v, v, v]
        })),
        source: None,
        mesh: None,
        mips: Default::default(),
    }
}

fn striped(ron: &str) -> MaterialData {
    MaterialData {
        albedo: Some(texture(64, |x, _| {
            if (x / 4) % 2 == 0 { [255; 3] } else { [0; 3] }
        })),
        height: None,
        ..pebbles(ron)
    }
}

/// One sphere lit by one grazing light from the left.
fn sheet(size: u32) -> Sheet {
    let mut s = Sheet::single("x", size);
    s.lights.truncate(1);
    s.lights[0].direction = [0.95, -0.15, -0.3];
    s.lights[0].intensity = 3.0;
    s.ambient = 0.0;
    s.tiling = 2;
    s
}

fn lit(img: &RenderedImage) -> usize {
    img.rgb
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|p| p.iter().any(|c| *c > 0))
        .count()
}

fn mean(img: &RenderedImage) -> f64 {
    img.rgb.iter().map(|c| f64::from(*c)).sum::<f64>() / img.rgb.len() as f64
}

fn diff(a: &RenderedImage, b: &RenderedImage) -> f64 {
    a.rgb
        .iter()
        .zip(&b.rgb)
        .map(|(x, y)| f64::from(x.abs_diff(*y)))
        .sum::<f64>()
        / a.rgb.len() as f64
}

const PEBBLES: &str = "(version: 1, roughness: 0.8, parallax_scale: 0.12, relief: Flat)";

#[test]
fn defaults_leave_everything_as_before_and_materials_may_choose() {
    let s =
        parse_sheet("(version: 1, materials: [\"a\"], columns: 1, rows: 1, resolution: (64, 64))")
            .unwrap();
    assert_eq!(
        (s.depth, s.self_shadow, s.projection, s.auto_exposure),
        (Depth::Standard, false, Projection::LatLong, false)
    );
    let s = parse_sheet(
        "(version: 1, materials: [\"a\"], columns: 1, rows: 1, resolution: (64, 64), depth: Displace, self_shadow: true, projection: Sinusoidal, auto_exposure: true)",
    )
    .unwrap();
    assert_eq!(
        (s.depth, s.self_shadow, s.projection, s.auto_exposure),
        (Depth::Displace, true, Projection::Sinusoidal, true)
    );
    let f = parse_material("(version: 1, depth: Some(Deep), self_shadow: Some(false))").unwrap();
    assert_eq!((f.depth, f.self_shadow), (Some(Depth::Deep), Some(false)));
    assert_eq!(parse_material("(version: 1)").unwrap().depth, None);
    let mut s = Sheet::single("x", 32);
    s.set_option("depth", "deep").unwrap();
    s.set_option("self-shadow", "on").unwrap();
    assert_eq!((s.depth, s.self_shadow), (Depth::Deep, true));
    for bad in [
        ("depth", "x"),
        ("self-shadow", "yes"),
        ("projection", "x"),
        ("nope", "on"),
    ] {
        assert!(s.set_option(bad.0, bad.1).is_err(), "{bad:?}");
    }
}

/// DSP-01: the height field shadows the light, softly, and only where the material has depth.
#[test]
fn self_shadow_darkens_a_relief_and_does_nothing_without_depth() {
    let mut s = sheet(160);
    s.depth = Depth::Deep;
    let m = [pebbles(PEBBLES)];
    let open = render_sheet(&s, &m).unwrap();
    s.self_shadow = true;
    let shadowed = render_sheet(&s, &m).unwrap();
    let (a, b) = (mean(&open), mean(&shadowed));
    assert!(b < 0.85 * a, "shadowed {b} against open {a}");
    // No parallax_scale, no depth: the switch has nothing to work on.
    let flat = [pebbles("(version: 1, roughness: 0.8, relief: Flat)")];
    let off = render_sheet(
        &Sheet {
            self_shadow: false,
            ..s.clone()
        },
        &flat,
    )
    .unwrap();
    assert_eq!(off, render_sheet(&s, &flat).unwrap());
    // Standard parallax shadows too.
    s.depth = Depth::Standard;
    let std_shadow = render_sheet(&s, &m).unwrap();
    s.self_shadow = false;
    assert!(mean(&std_shadow) < 0.9 * mean(&render_sheet(&s, &m).unwrap()));
}

/// DSP-02: displacement moves the silhouette, and without a height map or on its own it is inert.
#[test]
fn displacement_changes_the_silhouette() {
    let mut s = sheet(160);
    s.lights[0].intensity = 0.0;
    s.ambient = 1.0;
    let m = [pebbles(
        "(version: 1, roughness: 0.8, parallax_scale: 0.2, relief: Flat)",
    )];
    let standard = render_sheet(&s, &m).unwrap();
    s.depth = Depth::Displace;
    let displaced = render_sheet(&s, &m).unwrap();
    let (a, b) = (lit(&standard), lit(&displaced));
    // The shell is 20 percent of the radius deep and its outline is noisy.
    assert!(b < a - a / 40, "covered pixels {a} -> {b}");
    assert!(b > a / 2, "the sphere is still there: {b} of {a}");
    // No height map: nothing to displace, same picture as Standard.
    let none = [striped("(version: 1, roughness: 0.8, parallax_scale: 0.2)")];
    assert_eq!(render_sheet(&s, &none).unwrap(), {
        s.depth = Depth::Standard;
        render_sheet(&s, &none).unwrap()
    });
}

#[test]
fn a_material_choice_beats_the_sheet() {
    let mut s = sheet(96);
    s.depth = Depth::Displace;
    s.self_shadow = true;
    let own = [pebbles(
        "(version: 1, roughness: 0.8, parallax_scale: 0.12, relief: Flat, depth: Some(Standard), self_shadow: Some(false))",
    )];
    let plain = Sheet {
        depth: Depth::Standard,
        self_shadow: false,
        ..s.clone()
    };
    let m = [pebbles(PEBBLES)];
    assert_eq!(
        render_sheet(&s, &own).unwrap(),
        render_sheet(&plain, &m).unwrap()
    );
    assert_ne!(
        render_sheet(&s, &m).unwrap(),
        render_sheet(&plain, &m).unwrap()
    );
}

/// DSP-01: deep parallax is a different, finer search than the 16-step one.
#[test]
fn deep_parallax_differs_from_the_standard_search() {
    let mut s = sheet(128);
    let m = [pebbles(PEBBLES)];
    let standard = render_sheet(&s, &m).unwrap();
    s.depth = Depth::Deep;
    let deep = render_sheet(&s, &m).unwrap();
    assert!(diff(&standard, &deep) > 0.5, "{}", diff(&standard, &deep));
}

/// The sinusoidal layout equals the default one on the equator and stops the pinching at the
/// poles: stripes of the same width everywhere on the sphere instead of converging.
#[test]
fn sinusoidal_projection_keeps_the_equator_and_unpinches_the_poles() {
    let mut s = sheet(256);
    s.lights[0].intensity = 0.0;
    s.ambient = 1.0;
    s.sky.top = [1.0; 3];
    s.sky.bottom = [1.0; 3];
    let m = [striped("(version: 1, roughness: 1.0)")];
    let a = render_sheet(&s, &m).unwrap();
    s.projection = Projection::Sinusoidal;
    let b = render_sheet(&s, &m).unwrap();
    let band = |img: &RenderedImage, y0: u32, y1: u32| {
        let mut out = Vec::new();
        for y in y0..y1 {
            let o = ((y * 256 + 96) * 3) as usize;
            out.extend_from_slice(&img.rgb[o..o + 64 * 3]);
        }
        out
    };
    let d = |x: &[u8], y: &[u8]| {
        x.iter()
            .zip(y)
            .map(|(p, q)| f64::from(p.abs_diff(*q)))
            .sum::<f64>()
            / x.len() as f64
    };
    let equator = d(&band(&a, 126, 130), &band(&b, 126, 130));
    let pole = d(&band(&a, 40, 60), &band(&b, 40, 60));
    assert!(equator < 12.0, "equator differs by {equator}");
    assert!(
        pole > 3.0 * equator.max(1.0),
        "pole {pole} against equator {equator}"
    );
}

/// The metered exposure pulls a blown-out sheet below clipping, leaves the default alone, and is
/// the same number for every thread count.
#[test]
fn auto_exposure_stops_clipping_and_is_deterministic() {
    let mut s = sheet(128);
    s.lights[0].intensity = 40.0;
    let m = [pebbles("(version: 1, roughness: 0.9, relief: Flat)")];
    let clipped = |img: &RenderedImage| {
        img.rgb
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|p| p.iter().all(|c| *c >= 250))
            .count()
    };
    let before = render_sheet(&s, &m).unwrap();
    s.auto_exposure = true;
    let after = render_sheet(&s, &m).unwrap();
    assert!(clipped(&before) > 500, "setup: {}", clipped(&before));
    assert!(
        clipped(&after) * 10 < clipped(&before),
        "{} -> {}",
        clipped(&before),
        clipped(&after)
    );
    let jobs = render_jobs(4).unwrap();
    let threaded = render_sheet_jobs(&jobs, &Arc::new(s.clone()), &Arc::new(m.to_vec())).unwrap();
    assert_eq!(after, threaded);
    // Off by default: the flag alone changes the picture, the sheet without it is unchanged.
    s.auto_exposure = false;
    assert_eq!(render_sheet(&s, &m).unwrap(), before);
}

/// The CPU renderer differs from itself on a few pixels when the camera moves by an ulp: a march
/// that grazes a height step takes the other branch (ADR-0068). This is the floor the GPU
/// comparison of the shipped sheet is judged against (`gpu_lab.rs`, `RELIEF_MAX_BAD`).
#[test]
fn branch_flips_are_the_cpu_noise_floor() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sheets/reference.sheet.ron");
    let mut sheet = load_sheet(&path).unwrap();
    sheet.resolution = (480, 480);
    let mats = load_sheet_slots(
        &sheet,
        &sheet_materials_dir(&sheet, Some(&path)),
        &sheet_models_dir(&sheet, Some(&path)),
    )
    .unwrap();
    let base = render_sheet(&sheet, &mats).unwrap();
    let mut worst = 0;
    for k in 1..=3u32 {
        let mut s = sheet.clone();
        s.camera.distance = f32::from_bits(s.camera.distance.to_bits() + k);
        let img = render_sheet(&s, &mats).unwrap();
        let over = base
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .zip(img.rgb.as_chunks::<3>().0)
            .filter(|(a, b)| (0..3).any(|c| a[c].abs_diff(b[c]) > 2))
            .count();
        println!("+{k} ulp: {over} pixels over 2 levels");
        worst = worst.max(over);
    }
    assert!(worst <= 4, "{worst}");
}

/// The same floor on the mesh path (ADR-0164). A sample ray through a shared edge of the model
/// (a UV or normal seam, or the silhouette) is inside both neighbours or neither to within the
/// rounding of the Moller-Trumbore test, and which it is changes by a few levels or a whole pixel
/// sample. Moving the camera by an ulp is enough to flip it on the CPU alone. Returns the most
/// pixels over 2 levels and the largest channel delta over the three perturbations.
fn mesh_noise_floor(name: &str, w: u32, h: u32, trilinear_daylight: bool) -> (usize, u8) {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("assets/sheets/{name}.sheet.ron"));
    let mut sheet = load_sheet(&path).unwrap();
    sheet.resolution = (w, h);
    sheet.depth = Depth::Standard;
    sheet.self_shadow = false;
    sheet.projection = Projection::LatLong;
    sheet.auto_exposure = false;
    if trilinear_daylight {
        sheet.filter = FilterMode::Trilinear;
        sheet.environment = EnvMode::Daylight;
    }
    let mats = load_sheet_slots(
        &sheet,
        &sheet_materials_dir(&sheet, Some(&path)),
        &sheet_models_dir(&sheet, Some(&path)),
    )
    .unwrap();
    let base = render_sheet(&sheet, &mats).unwrap();
    let (mut over_most, mut max_most) = (0, 0);
    for k in 1..=3u32 {
        let mut s = sheet.clone();
        s.camera.distance = f32::from_bits(s.camera.distance.to_bits() + k);
        let img = render_sheet(&s, &mats).unwrap();
        let (mut over, mut max) = (0, 0u8);
        for (a, b) in base
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .zip(img.rgb.as_chunks::<3>().0)
        {
            let d = (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap_or(0);
            over += usize::from(d > 2);
            max = max.max(d);
        }
        println!("{name} +{k} ulp: {over} pixels over 2 levels, max {max}");
        over_most = over_most.max(over);
        max_most = max_most.max(max);
    }
    (over_most, max_most)
}

#[test]
fn mesh_edge_flips_are_the_cpu_noise_floor() {
    for trilinear_daylight in [false, true] {
        let (over, max) = mesh_noise_floor("model", 576, 192, trilinear_daylight);
        assert!(over <= 4 && max <= 64, "{over} pixels, max {max}");
    }
}
