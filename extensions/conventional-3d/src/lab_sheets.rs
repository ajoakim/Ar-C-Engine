//! Built-in reference sheets (ADR-0155): the metallic x roughness matrix and, built from the
//! procedural generators, the material sheet. Both are made in memory (no files of their own; `all` reads the starter materials from the crate's assets folder), so
//! `material_lab --sheet matrix` renders the same picture on every machine.

use crate::import::ImportedTexture;
use crate::lab::{LabError, LabelMode, LightSpec, Sheet, SkySpec};
use crate::material_file::{MaterialData, MaterialFile, parse_material};
use crate::texgen::MaterialMaps;

/// Columns of the matrix sheet: roughness 1.0 down to 0.0 in steps of 0.1, left to right.
pub const MATRIX_COLUMNS: u32 = 11;
/// Rows of the matrix sheet: metallic 1.0, 0.8, ... 0.0, top to bottom.
pub const MATRIX_ROWS: u32 = 6;
/// Pixels per matrix cell edge.
pub const MATRIX_CELL: u32 = 160;
/// Linear base colour of every matrix sphere (a neutral light beige).
pub const MATRIX_BASE: [f32; 3] = [0.70, 0.62, 0.50];

/// Roughness of matrix column `c` (0 = left).
#[must_use]
pub fn matrix_roughness(c: u32) -> f32 {
    1.0 - c as f32 / (MATRIX_COLUMNS - 1) as f32
}

/// Metallic of matrix row `r` (0 = top).
#[must_use]
pub fn matrix_metallic(r: u32) -> f32 {
    1.0 - r as f32 / (MATRIX_ROWS - 1) as f32
}

/// A material with factors only: no maps.
fn factor_material(name: &str, base: [f32; 3], roughness: f32, metallic: f32) -> MaterialData {
    let file: MaterialFile = parse_material(&format!(
        "(version: 1, base_color: ({}, {}, {}), roughness: {roughness}, metallic: {metallic})",
        base[0], base[1], base[2]
    ))
    .expect("factors are in range");
    MaterialData {
        name: name.to_owned(),
        file,
        albedo: None,
        normal: None,
        roughness: None,
        metallic: None,
        ao: None,
        height: None,
        source: None,
        mesh: None,
        mips: Default::default(),
    }
}

/// The light rig of the built-in sheets: a warm key from the upper left and a cool fill from the
/// lower right, both in front, so every smooth sphere shows two highlights.
fn rig(sheet: &mut Sheet) {
    sheet.lights = vec![
        LightSpec {
            direction: [0.55, -0.55, -0.63],
            color: [1.0, 0.92, 0.80],
            intensity: 4.0,
        },
        LightSpec {
            direction: [-0.7, 0.4, -0.59],
            color: [0.55, 0.68, 1.0],
            intensity: 2.2,
        },
    ];
    sheet.sky = SkySpec {
        top: [0.10, 0.12, 0.16],
        bottom: [0.02, 0.02, 0.02],
    };
}

/// The metallic x roughness matrix: `MATRIX_COLUMNS` x `MATRIX_ROWS` spheres of one beige base
/// colour, roughness 1.0..0.0 left to right, metallic 1.0..0.0 top to bottom, on black.
#[must_use]
pub fn matrix() -> (Sheet, Vec<MaterialData>) {
    let mut sheet = Sheet::single("m", MATRIX_CELL);
    sheet.columns = MATRIX_COLUMNS;
    sheet.rows = MATRIX_ROWS;
    sheet.resolution = (MATRIX_COLUMNS * MATRIX_CELL, MATRIX_ROWS * MATRIX_CELL);
    sheet.camera.fill = 0.9;
    rig(&mut sheet);
    sheet.materials.clear();
    let mut mats = Vec::new();
    for r in 0..MATRIX_ROWS {
        for c in 0..MATRIX_COLUMNS {
            let name = format!("m{}_r{}", r, c);
            mats.push(factor_material(
                &name,
                MATRIX_BASE,
                matrix_roughness(c),
                matrix_metallic(r),
            ));
            sheet.materials.push(name);
        }
    }
    sheet.labels = LabelMode::Off;
    (sheet, mats)
}

/// Columns of the procedural sheet.
pub const ALL_COLUMNS: u32 = 11;
/// Rows of the procedural sheet.
pub const ALL_ROWS: u32 = 9;
/// Pixels per procedural cell edge.
pub const ALL_CELL: u32 = 128;
/// Edge of the generated maps. 99 materials of five maps must fit one 128 MiB GPU texel binding.
pub const ALL_MAP: u32 = 192;

/// One channel of `src` as the red channel of a new map.
fn channel(src: &ImportedTexture, c: usize) -> ImportedTexture {
    ImportedTexture {
        width: src.width,
        height: src.height,
        rgba8: src
            .rgba8
            .chunks(4)
            .flat_map(|p| [p[c], p[c], p[c], 255])
            .collect(),
    }
}

/// A lab material from generated maps: albedo, the normal map (green flipped: the generators run
/// `v` down, the lab's maps are OpenGL, +Y up), roughness, ambient occlusion and, when any texel is
/// metal, metallic.
fn from_maps(name: &str, maps: &MaterialMaps) -> MaterialData {
    let metal = maps.orm.rgba8.chunks(4).any(|p| p[2] > 0);
    let mut m = factor_material(name, [1.0; 3], 1.0, if metal { 1.0 } else { 0.0 });
    m.file = parse_material(&format!(
        "(version: 1, roughness: 1.0, metallic: {}, relief: Normal)",
        if metal { 1.0 } else { 0.0 }
    ))
    .expect("factors are in range");
    m.albedo = Some(maps.albedo.clone());
    let mut normal = maps.normal.clone();
    for p in normal.rgba8.chunks_mut(4) {
        p[1] = 255 - p[1];
    }
    m.normal = Some(normal);
    m.roughness = Some(channel(&maps.orm, 1));
    m.ao = Some(channel(&maps.orm, 0));
    m.metallic = metal.then(|| channel(&maps.orm, 2));
    m
}

/// The 99 procedural materials of the `all` sheet, row-major, a family per row.
fn procedural_materials(n: u32) -> Vec<(&'static str, MaterialMaps)> {
    use crate::texgen::{tinted, *};
    let t = tinted;
    vec![
        // Stone
        ("rock_a", rock(n, 6.0, 1)),
        ("rock_b", rock(n, 4.0, 2)),
        ("rock_c", t(rock(n, 8.0, 3), [1.1, 1.0, 0.9])),
        ("ashlar_grey", ashlar(n, 1)),
        ("ashlar_warm", t(ashlar(n, 2), [1.15, 1.0, 0.8])),
        ("ashlar_cool", t(ashlar(n, 3), [0.85, 0.95, 1.1])),
        ("cobbles", cobbles(n, 5, 1, false)),
        ("cobbles_fine", cobbles(n, 8, 2, false)),
        ("cobbles_wet", cobbles(n, 6, 3, true)),
        ("carved_a", carved_relief(n, 1)),
        ("carved_warm", t(carved_relief(n, 2), [1.15, 1.0, 0.8])),
        // Masonry and plaster
        ("brick_red", brick(n, [0.55, 0.22, 0.14], 1)),
        ("brick_brown", brick(n, [0.42, 0.26, 0.17], 2)),
        ("brick_yellow", brick(n, [0.68, 0.55, 0.3], 3)),
        ("brick_dark", brick(n, [0.28, 0.16, 0.12], 4)),
        ("concrete", concrete(n, 1)),
        ("concrete_dark", t(concrete(n, 2), [0.7, 0.7, 0.72])),
        ("plaster_white", plaster(n, 1)),
        ("plaster_ochre", t(plaster(n, 2), [1.0, 0.82, 0.55])),
        ("plaster_rose", t(plaster(n, 3), [1.0, 0.78, 0.74])),
        ("plaster_sage", t(plaster(n, 4), [0.82, 0.9, 0.78])),
        ("plaster_grey", t(plaster(n, 5), [0.75, 0.75, 0.78])),
        // Roofs and tiles
        ("roof_clay", clay_tiles(n, 1)),
        ("roof_clay_dark", t(clay_tiles(n, 2), [0.8, 0.75, 0.72])),
        ("roof_clay_pale", t(clay_tiles(n, 3), [1.15, 1.1, 1.0])),
        ("roof_slate", slate(n, 1)),
        ("roof_slate_blue", t(slate(n, 2), [0.85, 0.95, 1.2])),
        ("thatch_a", thatch(n, 1)),
        ("thatch_old", t(thatch(n, 2), [0.7, 0.68, 0.62])),
        ("tile_white", ceramic_tiles(n, [0.88, 0.88, 0.85], 4, 1)),
        ("tile_blue", ceramic_tiles(n, [0.12, 0.3, 0.6], 4, 2)),
        ("tile_green", ceramic_tiles(n, [0.15, 0.45, 0.28], 6, 3)),
        ("tile_terracotta", ceramic_tiles(n, [0.62, 0.3, 0.17], 4, 4)),
        // Wood
        ("timber_oak", timber(n, 1)),
        ("timber_dark", t(timber(n, 2), [0.65, 0.6, 0.58])),
        ("timber_pale", t(timber(n, 3), [1.5, 1.45, 1.35])),
        ("parquet_oak", parquet(n, [0.55, 0.36, 0.2], 1)),
        ("parquet_walnut", parquet(n, [0.32, 0.2, 0.12], 2)),
        ("parquet_ash", parquet(n, [0.72, 0.58, 0.4], 3)),
        ("bark_a", bark(n, 1)),
        ("bark_b", bark(n, 2)),
        ("bark_moss", t(bark(n, 5), [0.9, 1.15, 0.9])),
        ("paint_red", painted_wood(n, [0.5, 0.1, 0.07], 1)),
        ("paint_blue", painted_wood(n, [0.15, 0.3, 0.5], 2)),
        // Cloth and leather
        ("cloth_linen", weave(n, [0.72, 0.66, 0.5], 24, 1)),
        ("cloth_wool_red", weave(n, [0.5, 0.1, 0.08], 16, 2)),
        ("cloth_denim", weave(n, [0.12, 0.2, 0.4], 32, 3)),
        ("cloth_canvas", weave(n, [0.4, 0.42, 0.3], 20, 4)),
        ("cloth_black", weave(n, [0.07, 0.07, 0.08], 28, 5)),
        ("cloth_sack", weave(n, [0.5, 0.38, 0.22], 12, 6)),
        ("leather_brown", leather(n, [0.35, 0.19, 0.1], 1)),
        ("leather_black", leather(n, [0.08, 0.07, 0.07], 2)),
        ("leather_tan", leather(n, [0.6, 0.4, 0.2], 3)),
        ("leather_red", leather(n, [0.4, 0.07, 0.06], 4)),
        ("leather_green", leather(n, [0.1, 0.22, 0.12], 5)),
        // Metal
        (
            "steel_brushed",
            brushed_metal(n, [0.78, 0.79, 0.8], 0.35, 1),
        ),
        (
            "copper_brushed",
            brushed_metal(n, [0.95, 0.55, 0.4], 0.3, 2),
        ),
        ("brass_brushed", brushed_metal(n, [0.9, 0.72, 0.35], 0.3, 3)),
        ("aluminium", brushed_metal(n, [0.9, 0.91, 0.92], 0.45, 4)),
        (
            "copper_hammered",
            hammered_metal(n, [0.95, 0.55, 0.4], 0.28, 1),
        ),
        (
            "gold_hammered",
            hammered_metal(n, [1.0, 0.78, 0.35], 0.22, 2),
        ),
        (
            "pewter_hammered",
            hammered_metal(n, [0.6, 0.6, 0.62], 0.4, 3),
        ),
        ("steel_rusted", rusted_metal(n, [0.55, 0.56, 0.58], 1)),
        ("iron_rusted", rusted_metal(n, [0.3, 0.3, 0.32], 2)),
        ("rust_heavy", rusted_metal(n, [0.4, 0.4, 0.42], 3)),
        ("iron_pitted", iron(n, 1)),
        // Ground
        ("sand_dune", sand(n, [0.82, 0.68, 0.46], 1)),
        ("sand_pale", sand(n, [0.9, 0.84, 0.7], 2)),
        ("sand_red", sand(n, [0.7, 0.4, 0.25], 3)),
        ("mud_dry", mud(n, false, 1)),
        ("mud_wet", mud(n, true, 2)),
        ("snow_a", snow(n, 1)),
        ("snow_b", t(snow(n, 2), [0.9, 0.96, 1.0])),
        ("moss_a", moss(n, [0.18, 0.34, 0.08], 1)),
        ("moss_dark", moss(n, [0.1, 0.22, 0.07], 2)),
        ("turf", turf(n, 1)),
        ("gravel", cobbles(n, 14, 4, false)),
        // Foliage and ice
        ("leaves_green", leaves(n, [0.18, 0.38, 0.08], 1)),
        ("leaves_olive", leaves(n, [0.3, 0.36, 0.1], 2)),
        ("leaves_autumn", leaves(n, [0.55, 0.28, 0.07], 3)),
        ("leaves_red", leaves(n, [0.5, 0.12, 0.07], 4)),
        ("leaves_yellow", leaves(n, [0.6, 0.5, 0.1], 5)),
        ("needles_a", needles(n, 1)),
        ("needles_b", t(needles(n, 2), [1.2, 1.1, 0.9])),
        ("ice_a", ice(n, 1)),
        ("ice_b", ice(n, 2)),
        ("snow_c", snow(n, 3)),
        ("moss_c", moss(n, [0.28, 0.4, 0.12], 3)),
        // Variants
        ("plaster_yellow", t(plaster(n, 6), [1.0, 0.9, 0.55])),
        ("steel_dark", brushed_metal(n, [0.4, 0.4, 0.42], 0.4, 5)),
        (
            "silver_hammered",
            hammered_metal(n, [0.95, 0.95, 0.96], 0.25, 4),
        ),
        ("leather_dark_tan", leather(n, [0.45, 0.28, 0.14], 6)),
        ("cloth_purple", weave(n, [0.3, 0.1, 0.35], 24, 7)),
        ("rock_dark", t(rock(n, 6.0, 4), [0.6, 0.6, 0.62])),
        ("brick_pink", brick(n, [0.7, 0.4, 0.34], 5)),
        ("cobbles_wet_b", cobbles(n, 9, 5, true)),
        ("tile_black", ceramic_tiles(n, [0.05, 0.05, 0.06], 4, 5)),
        ("dirt_path", dirt_path(n, 1)),
        ("paint_cream", painted_wood(n, [0.75, 0.7, 0.55], 3)),
    ]
}

/// The procedural material sheet: `ALL_COLUMNS` x `ALL_ROWS` spheres, one generator-made material
/// each, on black under the same warm key and cool fill as the matrix.
///
/// # Errors
/// A starter material that cannot be loaded from the checked-in folder.
pub fn all() -> Result<(Sheet, Vec<MaterialData>), LabError> {
    let list = procedural_materials(ALL_MAP);
    debug_assert_eq!(list.len(), (ALL_COLUMNS * ALL_ROWS) as usize);
    let mut sheet = Sheet::single("m", ALL_CELL);
    sheet.columns = ALL_COLUMNS;
    sheet.rows = ALL_ROWS;
    sheet.resolution = (ALL_COLUMNS * ALL_CELL, ALL_ROWS * ALL_CELL);
    sheet.camera.fill = 0.9;
    sheet.filter = crate::lab::FilterMode::Trilinear;
    rig(&mut sheet);
    sheet.lights[1].intensity = 0.8;
    sheet.auto_exposure = true;
    sheet.labels = LabelMode::Name;
    // Anti-tiling on, except for the materials whose pattern is the point (bonds, tiles, weaves).
    sheet.anti_tile = true;
    sheet.materials = list.iter().map(|(n, _)| (*n).to_owned()).collect();
    let mut mats: Vec<MaterialData> = list
        .iter()
        .map(|(n, m)| {
            let mut d = from_maps(n, m);
            d.file.anti_tile = Some(!REGULAR.iter().any(|p| n.starts_with(p)));
            d
        })
        .collect();
    // The starter set (`gen_materials`, procedural PNGs) and the straw maps take the places of
    // recoloured copies.
    let dir = crate::lab::default_materials_dir();
    for (slot, starter) in [
        ("rock_c", "stone"),
        ("cobbles_fine", "cobble"),
        ("roof_clay_pale", "clay"),
        ("timber_pale", "plank"),
        ("gravel", "gravel"),
        ("brick_pink", "brick"),
    ] {
        let i = sheet
            .materials
            .iter()
            .position(|n| n == slot)
            .expect("slot");
        let mut m = crate::material_file::load_material_named(&dir, starter).map_err(|source| {
            LabError::Material {
                name: starter.to_owned(),
                source,
            }
        })?;
        m.file.anti_tile = Some(!REGULAR.iter().any(|p| starter.starts_with(p)));
        sheet.materials[i] = format!("{starter}_starter");
        mats[i] = m;
    }
    let i = sheet
        .materials
        .iter()
        .position(|n| n == "thatch_old")
        .expect("slot");
    let (albedo, normal) = crate::procedural::straw_textures(ALL_MAP, [200, 170, 90]);
    let mut m = from_maps(
        "straw",
        &MaterialMaps {
            albedo,
            normal,
            orm: ImportedTexture {
                width: ALL_MAP,
                height: ALL_MAP,
                rgba8: [255, 230, 0, 255].repeat((ALL_MAP * ALL_MAP) as usize),
            },
        },
    );
    m.file.anti_tile = Some(false);
    sheet.materials[i] = "straw".to_owned();
    mats[i] = m;
    Ok((sheet, mats))
}

/// Name prefixes of the materials that are not hex-tiled: a brick bond, a tile grid or a weave
/// would be smeared by blending three shifted copies.
const REGULAR: [&str; 9] = [
    "brick", "ashlar", "roof", "tile", "parquet", "cloth", "carved", "paint", "straw",
];

/// A built-in sheet by name (`matrix` or `all`), or `None` for any other name.
///
/// # Errors
/// [`LabError`] if the sheet does not validate.
pub fn builtin(name: &str) -> Result<Option<(Sheet, Vec<MaterialData>)>, LabError> {
    let made = match name {
        "matrix" => matrix(),
        "all" => all()?,
        _ => return Ok(None),
    };
    made.0.validate()?;
    Ok(Some(made))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_sheets_are_named_and_valid() {
        assert!(builtin("nope").unwrap().is_none());
        let (m, mats) = builtin("matrix").unwrap().unwrap();
        assert_eq!((m.columns, m.rows, mats.len()), (11, 6, 66));
        // Roughness falls left to right, metallic falls top to bottom.
        assert_eq!(mats[0].file.roughness, 1.0);
        assert_eq!(mats[10].file.roughness, 0.0);
        assert_eq!(mats[0].file.metallic, 1.0);
        assert_eq!(mats[65].file.metallic, 0.0);
        let (a, mats) = builtin("all").unwrap().unwrap();
        assert_eq!((a.columns, a.rows, mats.len()), (11, 9, 99));
        let mut names = a.materials.clone();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 99, "names are unique");
        assert!(a.anti_tile);
        let anti = |n: &str| {
            mats[a.materials.iter().position(|m| m == n).unwrap()]
                .file
                .anti_tile
        };
        assert_eq!(
            (anti("brick_red"), anti("rock_a")),
            (Some(false), Some(true))
        );
    }

    #[test]
    fn the_procedural_sheet_has_distinct_materials_and_real_metal() {
        let (_, mats) = all().unwrap();
        let mut albedo: Vec<_> = mats
            .iter()
            .map(|m| m.albedo.as_ref().expect("albedo").rgba8.clone())
            .collect();
        albedo.sort();
        albedo.dedup();
        assert_eq!(albedo.len(), 99, "every material has its own albedo");
        let metal = mats.iter().filter(|m| m.metallic.is_some()).count();
        assert!((10..=20).contains(&metal), "{metal} metal materials");
        // Rust is rough and not metal where it blooms: both values occur in one map.
        let rust = mats.iter().find(|m| m.name == "steel_rusted").unwrap();
        let met = &rust.metallic.as_ref().unwrap().rgba8;
        assert!(met.iter().step_by(4).any(|v| *v < 40) && met.iter().step_by(4).any(|v| *v > 215));
    }
}
