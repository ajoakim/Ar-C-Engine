//! The metallic x roughness matrix (ADR-0155) on the CPU renderer, the truth of the lab: the
//! picture obeys the physics a reader of the sheet expects.

use conventional_3d::lab::{RenderedImage, render_sheet};
use conventional_3d::lab_sheets::{MATRIX_COLUMNS, MATRIX_ROWS, matrix};

const CELL: u32 = 96;

fn render() -> RenderedImage {
    let (mut sheet, mats) = matrix();
    sheet.resolution = (MATRIX_COLUMNS * CELL, MATRIX_ROWS * CELL);
    render_sheet(&sheet, &mats).expect("render")
}

/// Mean of the three channels of every pixel of cell (`col`, `row`) that is not background.
fn cell(img: &RenderedImage, col: u32, row: u32) -> Vec<f32> {
    let mut out = Vec::new();
    for y in row * CELL..(row + 1) * CELL {
        for x in col * CELL..(col + 1) * CELL {
            let o = ((y * img.width + x) * 3) as usize;
            let v = img.rgb[o..o + 3].iter().map(|c| f32::from(*c)).sum::<f32>() / 3.0;
            if v > 3.0 {
                out.push(v);
            }
        }
    }
    out
}

fn median(mut v: Vec<f32>) -> f32 {
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}

#[test]
fn highlights_shrink_and_brighten_as_roughness_falls_and_dielectrics_stay_diffuse() {
    let img = render();
    // Metal row: the lit area (pixels above 200) shrinks monotonically from column 4 to 10 while
    // the peak rises to the clip level.
    let area = |c: u32, r: u32| cell(&img, c, r).iter().filter(|v| **v > 200.0).count();
    let peak = |c: u32, r: u32| cell(&img, c, r).iter().copied().fold(0.0, f32::max);
    for c in 4..MATRIX_COLUMNS - 1 {
        assert!(area(c + 1, 0) < area(c, 0), "metal highlight area at {c}");
        assert!(peak(c + 1, 0) >= peak(c, 0), "metal highlight peak at {c}");
    }
    assert!(
        peak(MATRIX_COLUMNS - 1, 0) >= 250.0,
        "point highlight is bright"
    );
    // A smooth metal is a dark body with point highlights: its median is far below the median
    // of the rough metal, which is a lit beige disc, and below a smooth dielectric.
    let body = |c, r| median(cell(&img, c, r));
    assert!(body(MATRIX_COLUMNS - 1, 0) < 0.35 * body(0, 0));
    assert!(body(MATRIX_COLUMNS - 1, 0) < 0.35 * body(MATRIX_COLUMNS - 1, MATRIX_ROWS - 1));
    // A rough metal is dim but not black, and not brighter than the diffuse body of the same
    // colour (energy conservation: F0 = albedo here).
    assert!(body(0, 0) > 60.0);
    assert!(body(0, 0) <= body(0, MATRIX_ROWS - 1) + 4.0);
    // A dielectric keeps its diffuse body at every roughness and its highlight is weaker than the
    // metal's at the same roughness.
    let d: Vec<f32> = (0..MATRIX_COLUMNS)
        .map(|c| body(c, MATRIX_ROWS - 1))
        .collect();
    let (lo, hi) = (
        d.iter().copied().fold(f32::MAX, f32::min),
        d.iter().copied().fold(0.0, f32::max),
    );
    assert!(hi - lo < 6.0, "dielectric body changes by {}", hi - lo);
    assert!(
        peak(5, MATRIX_ROWS - 1) < peak(5, 0),
        "Fresnel-weak dielectric highlight"
    );
}

/// The lab's WGSL carries the hex tiling of the engine's lit shader verbatim (ADR-0155), so the
/// two cannot drift apart unnoticed.
#[test]
fn the_lab_shader_carries_the_engines_hex_tiling_verbatim() {
    let engine = include_str!("../../../crates/engine-render-wgpu/src/shaders/anti_tile.wgsl");
    let lab = include_str!("../src/lab_pbr.wgsl");
    let (from, to) = (
        engine.find("struct HexTile").expect("struct"),
        engine.find("// Large-scale variation").expect("end"),
    );
    assert!(lab.contains(&engine[from..to]));
}

/// The fitted albedo polynomials of the lab's WGSL and of the engine's lit shader are the same text
/// (ADR-0156; both twin `engine_sdk::dfg`), so the lab and the village cannot drift apart.
#[test]
fn the_lab_and_the_lit_shader_carry_the_same_albedo_fit() {
    let lit = include_str!("../../../crates/engine-render-wgpu/src/shaders/lit_textured.wgsl");
    let lab = include_str!("../src/lab_pbr.wgsl");
    let body = |src: &str, name: &str| {
        let from = src.find(&format!("fn {name}(")).expect(name);
        let end = from + src[from..].find("\n}").expect("end");
        src[from..end]
            .replace("dfg_poly_", "poly_")
            .split_whitespace()
            .collect::<String>()
    };
    for (lit_name, lab_name) in [("dfg_poly_a", "poly_a"), ("dfg_poly_b", "poly_b")] {
        assert_eq!(body(lit, lit_name), body(lab, lab_name), "{lab_name}");
    }
}
