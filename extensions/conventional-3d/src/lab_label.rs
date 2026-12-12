//! Sheet labels: a built-in 5x7 bitmap font composited onto a rendered sheet (Phase 53, ADR-0067).
//!
//! Both renderers hand their finished [`RenderedImage`] to [`draw_labels`], so label pixels are the
//! same bytes on the CPU and the GPU path whatever the shading did. Characters outside the font
//! (upper case letters, digits and ` -_.:/(),+?`) draw as `?`; lower case is upper-cased.

use crate::lab::{LabelMode, RenderedImage, Sheet};
use crate::material_file::MaterialData;

const GLYPH_W: u32 = 5;
const GLYPH_H: u32 = 7;
/// Pixels from glyph to glyph at scale 1 (5 wide plus 1 gap).
const ADVANCE: u32 = GLYPH_W + 1;
const TEXT_COLOUR: [u8; 3] = [226, 226, 226];

/// Rows of a glyph, top first; bit 4 is the leftmost column.
fn glyph(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        ' ' => [0; 7],
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b10101, 0b01010,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        '_' => [0, 0, 0, 0, 0, 0, 0b11111],
        '.' => [0, 0, 0, 0, 0, 0b01100, 0b01100],
        ':' => [0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        '(' => [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
        ')' => [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
        ',' => [0, 0, 0, 0, 0b01100, 0b00100, 0b01000],
        '+' => [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
        _ => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0, 0b00100],
    }
}

fn text_width(chars: usize, scale: u32) -> u32 {
    if chars == 0 {
        0
    } else {
        (chars as u32 * ADVANCE - 1) * scale
    }
}

/// The text lines of every cell, in sheet order: the material name, and for [`LabelMode::Source`]
/// the credit and licence of its sidecar. Empty for [`LabelMode::Off`].
pub fn label_lines(sheet: &Sheet, materials: &[MaterialData]) -> Vec<Vec<String>> {
    if sheet.labels == LabelMode::Off {
        return Vec::new();
    }
    sheet
        .materials
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let mut lines = vec![name.clone()];
            if sheet.labels == LabelMode::Source
                && let Some(s) = materials.get(i).and_then(|m| m.source.as_ref())
            {
                lines.push(format!("{} {}", s.credit, s.licence));
            }
            lines
        })
        .collect()
}

/// Draw `lines[i]` (one or two lines) centred at the bottom of grid cell `i` of an image divided
/// into `columns` x `rows` equal cells (the renderers' split). The glyph scale follows the cell:
/// the first line is `cell height / 120` pixels per font pixel (at least 1), the second one less;
/// a line wider than its cell shrinks, then is cut. Nothing is drawn for an empty `lines`.
pub fn draw_labels(img: &mut RenderedImage, columns: u32, rows: u32, lines: &[Vec<String>]) {
    let (w, h) = (img.width, img.height);
    for (i, cell_lines) in lines.iter().enumerate() {
        let (col, row) = (i as u32 % columns, i as u32 / columns);
        if row >= rows {
            break;
        }
        let (x0, x1) = (col * w / columns, (col + 1) * w / columns);
        let (y0, y1) = (row * h / rows, (row + 1) * h / rows);
        let base = ((y1 - y0) / 120).max(1);
        let mut bottom = y1.saturating_sub(base * 4);
        for (k, line) in cell_lines.iter().enumerate().rev() {
            let mut scale = if k == 0 {
                base
            } else {
                base.saturating_sub(1).max(1)
            };
            let mut chars: Vec<char> = line.chars().collect();
            while text_width(chars.len(), scale) + 4 > x1 - x0 && scale > 1 {
                scale -= 1;
            }
            while text_width(chars.len(), scale) + 4 > x1 - x0 && !chars.is_empty() {
                chars.pop();
            }
            let top = bottom.saturating_sub(GLYPH_H * scale);
            let left = x0 + (x1 - x0 - text_width(chars.len(), scale)) / 2;
            for (ci, c) in chars.iter().enumerate() {
                let g = glyph(*c);
                for (gy, bits) in g.iter().enumerate() {
                    for gx in 0..GLYPH_W {
                        if bits >> (GLYPH_W - 1 - gx) & 1 == 0 {
                            continue;
                        }
                        let px = left + ci as u32 * ADVANCE * scale + gx * scale;
                        let py = top + gy as u32 * scale;
                        for dy in 0..scale {
                            for dx in 0..scale {
                                let (x, y) = (px + dx, py + dy);
                                if x < x1 && y < y1 && y >= y0 {
                                    let o = ((y * w + x) * 3) as usize;
                                    img.rgb[o..o + 3].copy_from_slice(&TEXT_COLOUR);
                                }
                            }
                        }
                    }
                }
            }
            bottom = top.saturating_sub(base * 2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn black(w: u32, h: u32) -> RenderedImage {
        RenderedImage {
            width: w,
            height: h,
            rgb: vec![0; (w * h * 3) as usize],
        }
    }

    fn lit(img: &RenderedImage) -> usize {
        img.rgb
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|p| p[0] > 0)
            .count()
    }

    #[test]
    fn glyphs_are_distinct_and_unknown_is_a_question_mark() {
        let all: Vec<[u8; 7]> = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_.:/(),+?"
            .chars()
            .map(glyph)
            .collect();
        for (i, a) in all.iter().enumerate() {
            assert!(a.iter().all(|r| *r < 32), "five columns only");
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
        assert_eq!(glyph('~'), glyph('?'));
        assert_eq!(glyph('q'), glyph('Q'));
    }

    #[test]
    fn labels_land_in_their_cell_bottom_and_are_deterministic() {
        let mut a = black(240, 120);
        let lines = vec![
            vec!["ROCK030".to_owned(), "AMBIENTCG.COM CC0-1.0".to_owned()],
            vec![],
        ];
        draw_labels(&mut a, 2, 1, &lines);
        let mut b = black(240, 120);
        draw_labels(&mut b, 2, 1, &lines);
        assert_eq!(a, b);
        assert!(lit(&a) > 100);
        // Cell 1 has no lines; cell 0's text stays in its half and in the lower part.
        let rows_lit: Vec<u32> = (0..120)
            .filter(|y| (0..240).any(|x| a.rgb[((y * 240 + x) * 3) as usize] > 0))
            .collect();
        assert!(*rows_lit.first().unwrap() > 70, "text sits at the bottom");
        assert!((120..240).all(|x| (0..120).all(|y| a.rgb[((y * 240 + x) * 3) as usize] == 0)));
        // A long line shrinks and is cut instead of leaving the cell.
        let mut c = black(60, 60);
        draw_labels(
            &mut c,
            1,
            1,
            &[vec!["A VERY LONG MATERIAL NAME INDEED".to_owned()]],
        );
        assert!(lit(&c) > 0);
    }
}
