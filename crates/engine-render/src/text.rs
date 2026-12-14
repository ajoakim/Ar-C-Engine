//! Text for the 3D scene: a built-in 5x7 bitmap font, laid out into glyph quads, with a CPU
//! rasteriser that is the reference of the GPU text pass (ADR-0096).
//!
//! Everything is integer pixels: a glyph is `5 * scale` by `7 * scale` framebuffer pixels at an
//! integer position, and a pixel is either the text colour or untouched. The GPU pass samples an
//! atlas of the same glyph rows with `textureLoad` and `discard`, so the two paths agree to the
//! byte on a non-sRGB target (`engine-render-wgpu/tests/text_gpu.rs`). Characters outside the font
//! (upper case letters, digits and ``-_.:/(),+?%=<>![]``) draw as `?`; lower case is
//! upper-cased.

use crate::camera::Camera;
use crate::error::RenderError;
use engine_math::{FrameRegistry, WorldPos};
use glam::{Mat4, Vec4};

/// Glyph width in font pixels.
pub const GLYPH_W: u32 = 5;
/// Glyph height in font pixels.
pub const GLYPH_H: u32 = 7;
/// Pixels from glyph to glyph at scale 1 (5 wide plus 1 gap).
pub const ADVANCE: u32 = GLYPH_W + 1;
/// Largest glyph scale a label may ask for.
pub const MAX_SCALE: u32 = 16;
/// Side of one atlas cell in texels (the glyph sits in its top left 5x7).
pub const ATLAS_CELL: u32 = 8;
/// Atlas size in cells: 16 columns by 8 rows, one cell per ASCII code.
pub const ATLAS_COLS: u32 = 16;
pub const ATLAS_ROWS: u32 = 8;

/// Rows of a glyph, top first; bit 4 is the leftmost column.
pub fn glyph(c: char) -> [u8; 7] {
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
        '%' => [
            0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011,
        ],
        '=' => [0, 0, 0b11111, 0, 0b11111, 0, 0],
        '>' => [
            0b10000, 0b01000, 0b00100, 0b00010, 0b00100, 0b01000, 0b10000,
        ],
        '<' => [
            0b00001, 0b00010, 0b00100, 0b01000, 0b00100, 0b00010, 0b00001,
        ],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0, 0b00100],
        '[' => [
            0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110,
        ],
        ']' => [
            0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110,
        ],
        _ => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0, 0b00100],
    }
}

/// Width in pixels of `chars` characters at `scale` (no trailing gap).
pub fn text_width(chars: usize, scale: u32) -> u32 {
    if chars == 0 {
        0
    } else {
        (chars as u32 * ADVANCE - 1) * scale
    }
}

/// The atlas cell (ASCII code) a character is drawn from: lower case maps to upper case, anything
/// without a glyph to `?`.
pub fn atlas_code(c: char) -> u8 {
    let u = c.to_ascii_uppercase();
    if u.is_ascii() && glyph(u) != glyph('\u{1}') {
        u as u8
    } else {
        b'?'
    }
}

/// The glyph atlas as one coverage byte (0 or 255) per texel, `ATLAS_COLS * ATLAS_CELL` wide and
/// `ATLAS_ROWS * ATLAS_CELL` high, row-major: the glyph of ASCII code `n` is at cell
/// `(n % 16, n / 16)`. The GPU pass uploads exactly these bytes.
pub fn atlas_bytes() -> Vec<u8> {
    let (w, h) = (ATLAS_COLS * ATLAS_CELL, ATLAS_ROWS * ATLAS_CELL);
    let mut out = vec![0u8; (w * h) as usize];
    for code in 0u8..128 {
        let rows = glyph(char::from(code));
        let (cx, cy) = (u32::from(code) % ATLAS_COLS, u32::from(code) / ATLAS_COLS);
        for (gy, bits) in rows.iter().enumerate() {
            for gx in 0..GLYPH_W {
                if bits >> (GLYPH_W - 1 - gx) & 1 != 0 {
                    let (x, y) = (cx * ATLAS_CELL + gx, cy * ATLAS_CELL + gy as u32);
                    out[(y * w + x) as usize] = 255;
                }
            }
        }
    }
    out
}

/// One glyph to draw: its top left corner in framebuffer pixels (y down), its scale and colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlyphQuad {
    pub x: i32,
    pub y: i32,
    pub scale: u32,
    /// Atlas cell: an ASCII code (see [`atlas_code`]).
    pub code: u8,
    /// Straight RGBA written to every covered pixel (no blending: coverage is 0 or 1).
    pub colour: [u8; 4],
}

/// A run of text in framebuffer pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextRun {
    pub text: String,
    /// Top left of the first glyph.
    pub x: i32,
    pub y: i32,
    pub scale: u32,
    pub colour: [u8; 4],
    /// A one-pixel-per-scale shadow toward the bottom right, for legibility over a lit scene.
    pub shadow: Option<[u8; 4]>,
}

impl TextRun {
    /// Width in pixels.
    pub fn width(&self) -> u32 {
        text_width(self.text.chars().count(), self.scale)
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        GLYPH_H * self.scale
    }
}

/// The text of one frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextBatch {
    pub runs: Vec<TextRun>,
}

impl TextBatch {
    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    /// Glyph quads in draw order (a run's shadow before its glyphs, runs in order, spaces and runs
    /// that ask for scale 0 skipped). Later quads win where they overlap.
    pub fn quads(&self) -> Vec<GlyphQuad> {
        let mut out = Vec::new();
        for r in &self.runs {
            let scale = r.scale.min(MAX_SCALE);
            if scale == 0 {
                continue;
            }
            let passes = r
                .shadow
                .map(|c| (c, scale as i32))
                .into_iter()
                .chain([(r.colour, 0)]);
            for (colour, off) in passes {
                for (i, ch) in r.text.chars().enumerate() {
                    let code = atlas_code(ch);
                    if code == b' ' {
                        continue;
                    }
                    out.push(GlyphQuad {
                        x: r.x + (i as u32 * ADVANCE * scale) as i32 + off,
                        y: r.y + off,
                        scale,
                        code,
                        colour,
                    });
                }
            }
        }
        out
    }
}

/// The CPU reference of the text pass: draw `quads` into a `width` x `height` RGBA8 image (row 0
/// at the top). Covered pixels get the quad colour, all four channels; others are left alone.
pub fn rasterize_rgba8(quads: &[GlyphQuad], width: u32, height: u32, pixels: &mut [u8]) {
    assert_eq!(pixels.len(), (width * height * 4) as usize);
    let atlas = atlas_bytes();
    let aw = ATLAS_COLS * ATLAS_CELL;
    for q in quads {
        let (cx, cy) = (
            u32::from(q.code) % ATLAS_COLS * ATLAS_CELL,
            u32::from(q.code) / ATLAS_COLS * ATLAS_CELL,
        );
        for gy in 0..GLYPH_H * q.scale {
            for gx in 0..GLYPH_W * q.scale {
                let (px, py) = (q.x + gx as i32, q.y + gy as i32);
                if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                    continue;
                }
                let texel = (cy + gy / q.scale) * aw + cx + gx / q.scale;
                if atlas[texel as usize] != 0 {
                    let o = ((py as u32 * width + px as u32) * 4) as usize;
                    pixels[o..o + 4].copy_from_slice(&q.colour);
                }
            }
        }
    }
}

/// Where a label sits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LabelAnchor {
    /// Framebuffer pixels from the top left.
    Screen { x: f32, y: f32 },
    /// A point in the world: the label is drawn at its projection, facing the screen (a
    /// billboard), and not at all when the point is behind the camera or off screen.
    World(WorldPos),
}

/// How the text sits on its anchor horizontally (it is always centred vertically on it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LabelAlign {
    Left,
    #[default]
    Center,
    Right,
}

/// How big a label is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LabelSize {
    /// A fixed integer scale (font pixels to screen pixels).
    Scale(u32),
    /// A glyph height of this many metres at the anchor: the scale follows the distance to the
    /// camera, rounded to a whole number and kept in `1..=max`. A world anchor only.
    World { height_m: f32, max: u32 },
}

/// A text label for the next frame (`SceneState::labels`).
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub text: String,
    pub anchor: LabelAnchor,
    pub align: LabelAlign,
    pub size: LabelSize,
    pub colour: [u8; 4],
    pub shadow: Option<[u8; 4]>,
    /// Pixels added to the anchor's projection (x right, y down).
    pub offset: (i32, i32),
}

impl Label {
    /// Light text with a dark shadow at a screen position, scale 2, centred.
    pub fn screen(text: impl Into<String>, x: f32, y: f32) -> Self {
        Self {
            text: text.into(),
            anchor: LabelAnchor::Screen { x, y },
            align: LabelAlign::Center,
            size: LabelSize::Scale(2),
            colour: [240, 240, 240, 255],
            shadow: Some([0, 0, 0, 255]),
            offset: (0, 0),
        }
    }

    /// Light text with a dark shadow over a world point, a glyph 1.5 cm tall.
    pub fn world(text: impl Into<String>, at: WorldPos) -> Self {
        Self {
            anchor: LabelAnchor::World(at),
            size: LabelSize::World {
                height_m: 0.015,
                max: 6,
            },
            ..Self::screen(text, 0.0, 0.0)
        }
    }
}

/// Project a camera-relative point to framebuffer pixels: `(x, y, distance)`, or `None` behind
/// the camera. `view_proj` is the reverse-Z, camera-relative matrix of the frame.
pub fn project_to_pixels(
    view_proj: Mat4,
    rel: glam::Vec3,
    size: (u32, u32),
) -> Option<(f32, f32, f32)> {
    let c = view_proj * Vec4::new(rel.x, rel.y, rel.z, 1.0);
    if !(c.w.is_finite() && c.w > 1e-6) {
        return None;
    }
    let (nx, ny) = (c.x / c.w, c.y / c.w);
    Some((
        (nx * 0.5 + 0.5) * size.0 as f32,
        (0.5 - ny * 0.5) * size.1 as f32,
        c.w,
    ))
}

/// Turn labels into the frame's text: world anchors are projected with `view_proj` (the frame's
/// camera-relative matrix) and sized by distance when asked; labels that cannot be placed or lie
/// wholly outside the `size` image are dropped. Pure and deterministic (the CPU side of the pass).
///
/// # Errors
/// A world anchor in an unknown frame.
pub fn layout_labels(
    labels: &[Label],
    frames: &FrameRegistry,
    camera: &Camera,
    view_proj: Mat4,
    size: (u32, u32),
) -> Result<TextBatch, RenderError> {
    let mut batch = TextBatch::default();
    for l in labels {
        let ((x, y), dist) = match l.anchor {
            LabelAnchor::Screen { x, y } => ((x, y), None),
            LabelAnchor::World(p) => {
                let rel = frames.camera_relative_f32(p, camera.position)?;
                match project_to_pixels(view_proj, rel, size) {
                    Some((x, y, d)) => ((x, y), Some(d)),
                    None => continue,
                }
            }
        };
        if !(x.is_finite() && y.is_finite()) {
            continue;
        }
        let scale = match (l.size, dist) {
            (LabelSize::Scale(s), _) => s,
            (LabelSize::World { height_m, max }, Some(d)) => {
                // Pixels per metre at distance d from the projection's focal length.
                let focal = view_proj.y_axis.y * size.1 as f32 * 0.5;
                ((height_m * focal / d / GLYPH_H as f32).round() as u32).clamp(1, max.max(1))
            }
            (LabelSize::World { max, .. }, None) => max.clamp(1, MAX_SCALE),
        }
        .min(MAX_SCALE);
        let mut run = TextRun {
            text: l.text.clone(),
            x: 0,
            y: 0,
            scale,
            colour: l.colour,
            shadow: l.shadow,
        };
        let (w, h) = (run.width() as i32, run.height() as i32);
        run.x = x.round() as i32 + l.offset.0
            - match l.align {
                LabelAlign::Left => 0,
                LabelAlign::Center => w / 2,
                LabelAlign::Right => w,
            };
        run.y = y.round() as i32 + l.offset.1 - h / 2;
        let pad = (scale as i32).max(0) + 1;
        if run.x + w + pad < 0
            || run.y + h + pad < 0
            || run.x > size.0 as i32
            || run.y > size.1 as i32
        {
            continue;
        }
        batch.runs.push(run);
    }
    Ok(batch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_percent_and_lower_case_are_in_the_font() {
        for c in "0123456789%.-:/()mMsS=<>![]".chars() {
            assert_ne!(atlas_code(c), b'?', "{c}");
        }
        assert_eq!(atlas_code('m'), b'M');
        assert_eq!(atlas_code('\u{e9}'), b'?');
        assert_eq!(atlas_code('?'), b'?');
    }

    #[test]
    fn the_atlas_holds_each_glyph_row_in_its_cell() {
        let a = atlas_bytes();
        let w = (ATLAS_COLS * ATLAS_CELL) as usize;
        let at = |code: u8, gx: u32, gy: u32| {
            let (cx, cy) = (u32::from(code) % ATLAS_COLS, u32::from(code) / ATLAS_COLS);
            a[((cy * ATLAS_CELL + gy) as usize) * w + (cx * ATLAS_CELL + gx) as usize]
        };
        // '1': the stem is column 2 in every row but the first and the last.
        assert_eq!(at(b'1', 2, 3), 255);
        assert_eq!(at(b'1', 0, 3), 0);
        // Nothing outside the 5x7 box of a cell.
        assert_eq!(at(b'8', 5, 3), 0);
        assert_eq!(at(b'8', 2, 7), 0);
    }

    #[test]
    fn rasterising_draws_the_glyph_pixels_and_clips() {
        let quads = TextBatch {
            runs: vec![TextRun {
                text: "1".into(),
                x: 1,
                y: 1,
                scale: 2,
                colour: [10, 20, 30, 255],
                shadow: None,
            }],
        }
        .quads();
        let mut img = vec![0u8; 16 * 16 * 4];
        rasterize_rgba8(&quads, 16, 16, &mut img);
        let lit = img.chunks(4).filter(|p| p[3] == 255).count();
        // Every set font pixel of the '1' becomes a 2x2 block.
        let set: u32 = glyph('1').iter().map(|b| b.count_ones()).sum();
        assert_eq!(lit as u32, set * 4);
        // The stem column (font column 2 = pixels 5..7 + 1) is lit in the middle rows.
        let px = |x: usize, y: usize| &img[(y * 16 + x) * 4..(y * 16 + x) * 4 + 4];
        assert_eq!(px(6, 8), &[10, 20, 30, 255]);
        assert_eq!(px(2, 8), &[0, 0, 0, 0]);
        // A run half off the image clips instead of wrapping.
        let mut img2 = vec![0u8; 4 * 4 * 4];
        rasterize_rgba8(&quads, 4, 4, &mut img2);
        assert!(img2.chunks(4).any(|p| p[3] == 255));
    }

    #[test]
    fn a_shadow_goes_under_the_glyphs_and_is_drawn_first() {
        let b = TextBatch {
            runs: vec![TextRun {
                text: "A B".into(),
                x: 0,
                y: 0,
                scale: 1,
                colour: [255; 4],
                shadow: Some([0, 0, 0, 255]),
            }],
        };
        let q = b.quads();
        assert_eq!(
            q.len(),
            4,
            "two letters, each with a shadow; the space is skipped"
        );
        assert_eq!((q[0].colour[0], q[0].x, q[0].y), (0, 1, 1));
        assert_eq!((q[2].colour[0], q[2].x, q[2].y), (255, 0, 0));
        assert_eq!(q[3].x, 12, "the third character starts two advances in");
    }

    #[test]
    fn screen_labels_align_around_their_anchor() {
        let frames = FrameRegistry::new();
        let cam = Camera::new(WorldPos::from_xyz(frames.root(), 0.0, 0.0, 0.0).unwrap());
        let mut l = Label::screen("100", 50.0, 20.0);
        l.size = LabelSize::Scale(1);
        l.shadow = None;
        let mut run = |align| {
            l.align = align;
            let b = layout_labels(&[l.clone()], &frames, &cam, Mat4::IDENTITY, (100, 40)).unwrap();
            (b.runs[0].x, b.runs[0].y, b.runs[0].width())
        };
        assert_eq!(run(LabelAlign::Left), (50, 17, 17));
        assert_eq!(run(LabelAlign::Center), (42, 17, 17));
        assert_eq!(run(LabelAlign::Right), (33, 17, 17));
        // Off screen: dropped.
        let far = Label::screen("X", 500.0, 20.0);
        let b = layout_labels(&[far], &frames, &cam, Mat4::IDENTITY, (100, 40)).unwrap();
        assert!(b.is_empty());
    }

    #[test]
    fn a_world_label_projects_scales_with_distance_and_hides_behind_the_camera() {
        let frames = FrameRegistry::new();
        let cam = Camera::new(WorldPos::from_xyz(frames.root(), 0.0, 0.0, 0.0).unwrap());
        let size = (640, 480);
        let vp = cam.projection(640.0 / 480.0).unwrap() * cam.view();
        let at = |z: f64| {
            let mut l = Label::world("7", WorldPos::from_xyz(frames.root(), 0.0, 0.0, z).unwrap());
            l.shadow = None;
            layout_labels(&[l], &frames, &cam, vp, size).unwrap()
        };
        let near = at(-0.3);
        let far = at(-3.0);
        assert_eq!(near.runs.len(), 1);
        assert!(near.runs[0].scale > far.runs[0].scale, "{near:?} {far:?}");
        // On the optical axis: the middle of the image.
        let r = &far.runs[0];
        assert_eq!(r.x + r.width() as i32 / 2, 320);
        assert!(at(2.0).is_empty(), "behind the camera");
    }
}
