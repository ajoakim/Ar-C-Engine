//! Phase 53 (SHT-01..03, ADR-0067): the reference sheet, presets and labels on the CPU renderer.
//! The GPU twin of the same sheet is compared in `gpu_lab.rs`.

use std::path::Path;

use conventional_3d::lab::{
    LabelMode, PRESETS, RenderedImage, Sheet, load_sheet, load_sheet_slots, parse_sheet,
    render_sheet, sheet_materials_dir, sheet_models_dir,
};
use conventional_3d::lab_env::EnvMode;

fn reference(w: u32) -> (Sheet, Vec<conventional_3d::MaterialData>) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sheets/reference.sheet.ron");
    let mut sheet = load_sheet(&path).unwrap();
    sheet.resolution = (w, w);
    let mats = load_sheet_slots(
        &sheet,
        &sheet_materials_dir(&sheet, Some(&path)),
        &sheet_models_dir(&sheet, Some(&path)),
    )
    .unwrap();
    (sheet, mats)
}

fn luma(img: &RenderedImage, x0: u32, x1: u32, y0: u32, y1: u32) -> f64 {
    let mut sum = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let o = ((y * img.width + x) * 3) as usize;
            sum += img.rgb[o..o + 3].iter().map(|v| u64::from(*v)).sum::<u64>();
        }
    }
    sum as f64 / f64::from((x1 - x0) * (y1 - y0) * 3)
}

#[test]
fn reference_sheet_is_nine_scans_under_the_rim_preset() {
    let (mut sheet, mats) = reference(240);
    assert_eq!(
        (sheet.columns, sheet.rows, sheet.materials.len()),
        (3, 3, 9)
    );
    assert_eq!(sheet.preset.as_deref(), Some("photo-rim"));
    assert_eq!(sheet.labels, LabelMode::Name);
    // The preset won over the defaults: a light travelling towards the camera is the rim light.
    assert!(sheet.lights.iter().any(|l| l.direction[2] > 0.0));
    assert!(
        mats.iter()
            .all(|m| m.albedo.is_some() && m.normal.is_some())
    );
    // Bright left, dark right on the white plaster sphere (cell 6: x 0..80, y 160..240). With the
    // sheet's studio environment the dark side gets a soft fill (Phase 55), so the contrast is
    // lower than under the lights alone.
    let sides = |img: &RenderedImage| (luma(img, 14, 30, 184, 212), luma(img, 48, 62, 190, 215));
    assert_ne!(sheet.environment, EnvMode::Off);
    let (left, right) = sides(&render_sheet(&sheet, &mats).unwrap());
    assert!(
        left > 1.15 * right,
        "key from the left, with fill: {left} vs {right}"
    );
    sheet.environment = EnvMode::Off;
    let (left, right) = sides(&render_sheet(&sheet, &mats).unwrap());
    assert!(left > 1.4 * right, "key from the left: {left} vs {right}");
}

#[test]
fn labels_only_touch_the_lower_part_of_each_cell() {
    let (mut sheet, mats) = reference(240);
    sheet.labels = LabelMode::Off;
    let plain = render_sheet(&sheet, &mats).unwrap();
    sheet.labels = LabelMode::Source;
    let labelled = render_sheet(&sheet, &mats).unwrap();
    let cell = 80u32;
    let mut changed = 0;
    for y in 0..240u32 {
        for x in 0..240u32 {
            let o = ((y * 240 + x) * 3) as usize;
            if plain.rgb[o..o + 3] != labelled.rgb[o..o + 3] {
                changed += 1;
                assert!(
                    y % cell >= cell * 2 / 3,
                    "label pixel above the cell's lower third"
                );
            }
        }
    }
    assert!(changed > 200, "labels drawn: {changed}");
}

#[test]
fn presets_replace_the_rig_and_reject_unknown_names() {
    let mut s = Sheet::single("x", 64);
    let studio = s.clone();
    for p in PRESETS {
        s.apply_preset(p).unwrap();
        s.validate().unwrap();
        assert_eq!(s.preset.as_deref(), Some(p));
    }
    s.apply_preset("studio").unwrap();
    assert_eq!((&s.lights, s.camera), (&studio.lights, studio.camera));
    assert!(s.apply_preset("nope").is_err());
    let bad = "(version: 1, materials: [\"a\"], columns: 1, rows: 1, resolution: (64, 64), preset: Some(\"nope\"))";
    assert!(parse_sheet(bad).is_err());
    let ok = "(version: 1, materials: [\"a\"], columns: 1, rows: 1, resolution: (64, 64), preset: Some(\"overcast\"), labels: Source)";
    let p = parse_sheet(ok).unwrap();
    assert_eq!((p.lights.len(), p.labels), (1, LabelMode::Source));
    assert_eq!(LabelMode::parse("name"), Some(LabelMode::Name));
    assert_eq!(LabelMode::parse("x"), None);
}
