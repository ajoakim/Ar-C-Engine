//! Phase 55 (FID-01..04, ADR-0070): mip filtering, the ambient occlusion switch and the
//! environment on the CPU renderer. GPU parity of the same features is `gpu_lab.rs`.

use std::path::Path;

use conventional_3d::MaterialData;
use conventional_3d::import::ImportedTexture;
use conventional_3d::lab::{
    FilterMode, RenderedImage, Sheet, load_sheet, load_sheet_slots, parse_sheet, render_sheet,
    sheet_materials_dir, sheet_models_dir,
};
use conventional_3d::lab_env::EnvMode;
use conventional_3d::material_file::parse_material;

fn material(
    ron: &str,
    albedo: Option<ImportedTexture>,
    ao: Option<ImportedTexture>,
) -> MaterialData {
    MaterialData {
        name: "t".into(),
        file: parse_material(ron).unwrap(),
        albedo,
        normal: None,
        roughness: None,
        metallic: None,
        ao,
        height: None,
        source: None,
        mesh: None,
        mips: Default::default(),
    }
}

fn checker(size: u32) -> ImportedTexture {
    let mut rgba8 = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let v = if (x + y) % 2 == 0 { 0 } else { 255 };
            rgba8.extend_from_slice(&[v, v, v, 255]);
        }
    }
    ImportedTexture {
        width: size,
        height: size,
        rgba8,
    }
}

/// Sheet lit by a uniform grey sky only, so any texture variation on the sphere is the map.
fn sky_only(size: u32) -> Sheet {
    let mut s = Sheet::single("t", size);
    s.supersample = 1;
    for l in &mut s.lights {
        l.intensity = 0.0;
    }
    s.sky.top = [0.5; 3];
    s.sky.bottom = [0.5; 3];
    s
}

/// Root mean square difference of the green channel inside the middle 80 percent of the disc.
fn rms_inside(a: &RenderedImage, b: &RenderedImage) -> f64 {
    let (w, c) = (a.width as i32, a.width as f64 / 2.0);
    let (mut sum, mut n) = (0.0, 0.0);
    for y in 0..a.height as i32 {
        for x in 0..w {
            let (dx, dy) = (f64::from(x) + 0.5 - c, f64::from(y) + 0.5 - c);
            if (dx * dx + dy * dy).sqrt() < 0.8 * 0.5 * 0.86 * c * 2.0 {
                let o = ((y * w + x) * 3 + 1) as usize;
                let d = f64::from(a.rgb[o]) - f64::from(b.rgb[o]);
                sum += d * d;
                n += 1.0;
            }
        }
    }
    (sum / n).sqrt()
}

/// FID-01: a 2048 x 2048 one-texel checker on a 96-pixel sphere. The ideal picture is the sphere
/// with the map's mean colour (linear 0.5, which only sRGB-correct downsampling gets right);
/// bilinear sampling of the base level aliases against it, trilinear mip sampling does not.
#[test]
fn mips_remove_the_aliasing_of_a_2k_map_on_a_small_sphere() {
    let mut s = sky_only(96);
    let textured = material("(version: 1, roughness: 1.0)", Some(checker(2048)), None);
    let mean = material(
        "(version: 1, roughness: 1.0, base_color: (0.5, 0.5, 0.5))",
        None,
        None,
    );
    let ideal = render_sheet(&s, std::slice::from_ref(&mean)).unwrap();
    let bilinear = render_sheet(&s, std::slice::from_ref(&textured)).unwrap();
    s.filter = FilterMode::Trilinear;
    let trilinear = render_sheet(&s, std::slice::from_ref(&textured)).unwrap();
    let (rb, rt) = (
        rms_inside(&bilinear, &ideal),
        rms_inside(&trilinear, &ideal),
    );
    println!(
        "alias error against the mean-colour sphere: bilinear {rb:.2} levels, trilinear {rt:.2}"
    );
    assert!(rb > 20.0, "the checker aliases without mips: {rb}");
    assert!(
        rt < rb / 8.0 && rt < 3.0,
        "trilinear {rt} against bilinear {rb}"
    );
}

#[test]
fn bilinear_stays_the_default_and_trilinear_changes_only_minified_maps() {
    let s = sky_only(96);
    assert_eq!(s.filter, FilterMode::Bilinear);
    assert_eq!(s.environment, EnvMode::Off);
    // A 4 x 4 map on a 96 pixel sphere is magnified: level 0 everywhere, identical pictures.
    let small = material("(version: 1, roughness: 1.0)", Some(checker(4)), None);
    let a = render_sheet(&s, std::slice::from_ref(&small)).unwrap();
    let mut t = s.clone();
    t.filter = FilterMode::Trilinear;
    // (Not at the limb, where the footprint of a grazing sample grows and picks coarser levels.)
    let b = render_sheet(&t, std::slice::from_ref(&small)).unwrap();
    assert_eq!(rms_inside(&a, &b), 0.0);
}

fn grey_ao() -> ImportedTexture {
    ImportedTexture {
        width: 2,
        height: 2,
        rgba8: [60, 60, 60, 255].repeat(4),
    }
}

/// FID-02: the occlusion map darkens the ambient light, `use_ao: false` ignores it, and with an
/// environment it darkens the specular part too.
#[test]
fn ao_map_and_its_switch() {
    let on = material("(version: 1, roughness: 0.3)", None, Some(grey_ao()));
    let off = material(
        "(version: 1, roughness: 0.3, use_ao: false)",
        None,
        Some(grey_ao()),
    );
    let none = material("(version: 1, roughness: 0.3)", None, None);
    for env in [EnvMode::Off, EnvMode::Studio] {
        let mut s = sky_only(64);
        s.environment = env;
        let img = |m: &MaterialData| render_sheet(&s, std::slice::from_ref(m)).unwrap();
        let sum = |i: &RenderedImage| i.rgb.iter().map(|v| u64::from(*v)).sum::<u64>();
        assert!(
            sum(&img(&on)) < sum(&img(&off)) * 3 / 4,
            "{env:?}: ao darkens"
        );
        assert!(
            img(&off) == img(&none),
            "{env:?}: the switch ignores the map"
        );
    }
}

/// FID-03/04: the environment lights the dark side and shows in reflections; off is the default.
#[test]
fn environment_fills_the_dark_side() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sheets/reference.sheet.ron");
    let mut sheet = load_sheet(&path).unwrap();
    sheet.resolution = (240, 240);
    sheet.labels = conventional_3d::lab::LabelMode::Off;
    let mats = load_sheet_slots(
        &sheet,
        &sheet_materials_dir(&sheet, Some(&path)),
        &sheet_models_dir(&sheet, Some(&path)),
    )
    .unwrap();
    // Plaster, bottom left: the right half of the sphere is the dark side of the rim preset.
    let dark = |img: &RenderedImage| {
        let mut sum = 0u64;
        for y in 190..220u32 {
            for x in 48..62u32 {
                let o = ((y * 240 + x) * 3) as usize;
                sum += img.rgb[o..o + 3].iter().map(|v| u64::from(*v)).sum::<u64>();
            }
        }
        sum
    };
    let mut off = sheet.clone();
    off.environment = EnvMode::Off;
    off.filter = FilterMode::Bilinear;
    let lit = render_sheet(&sheet, &mats).unwrap();
    let plain = render_sheet(&off, &mats).unwrap();
    assert_ne!(
        sheet.environment,
        EnvMode::Off,
        "the reference sheet uses an environment"
    );
    assert!(
        dark(&lit) > dark(&plain) * 13 / 10,
        "{} vs {}",
        dark(&lit),
        dark(&plain)
    );
}

#[test]
fn sheet_fields_parse_and_default() {
    let base = "(version: 1, materials: [\"a\"], columns: 1, rows: 1, resolution: (64, 64)";
    let s = parse_sheet(&format!("{base})")).unwrap();
    assert_eq!(
        (s.filter, s.environment),
        (FilterMode::Bilinear, EnvMode::Off)
    );
    let s = parse_sheet(&format!(
        "{base}, filter: Trilinear, environment: Daylight)"
    ))
    .unwrap();
    assert_eq!(
        (s.filter, s.environment),
        (FilterMode::Trilinear, EnvMode::Daylight)
    );
    assert!(parse_sheet(&format!("{base}, environment: Mars)")).is_err());
    assert_eq!(EnvMode::parse("studio"), Some(EnvMode::Studio));
    assert_eq!(EnvMode::parse("x"), None);
    assert_eq!(FilterMode::parse("trilinear"), Some(FilterMode::Trilinear));
}
