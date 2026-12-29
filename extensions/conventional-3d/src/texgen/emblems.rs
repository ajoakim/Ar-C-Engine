//! The emblem atlas of signs and banners (R29, village redesign WP3). Owner: WP3. The atlas is a
//! row-major grid of `COLUMNS` x `ROWS` cells of `CELL` pixels, one per [`Emblem`] in
//! [`Emblem::ALL`] order; the kit's sign builders map their board front to a cell.

use crate::kit::Emblem;

/// Cells across the atlas.
pub const COLUMNS: u32 = 4;
/// Cells down the atlas.
pub const ROWS: u32 = 4;
/// Pixels per cell side (section F: 256 x 256 per sign).
pub const CELL: u32 = 256;

/// The uv rectangle `[u0, v0, u1, v1]` of the cell of `emblem` in the atlas.
#[must_use]
pub fn cell_uv(emblem: Emblem) -> [f32; 4] {
    let i = Emblem::ALL.iter().position(|e| *e == emblem).unwrap_or(0) as u32;
    let (cx, cy) = (i % COLUMNS, i / COLUMNS);
    let (du, dv) = (1.0 / COLUMNS as f32, 1.0 / ROWS as f32);
    [
        cx as f32 * du,
        cy as f32 * dv,
        (cx + 1) as f32 * du,
        (cy + 1) as f32 * dv,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_emblem_has_its_own_cell_inside_the_atlas() {
        let mut seen = std::collections::HashSet::new();
        for e in Emblem::ALL {
            let r = cell_uv(e);
            assert!(r[0] >= 0.0 && r[2] <= 1.0 && r[1] >= 0.0 && r[3] <= 1.0);
            assert!(seen.insert(r.map(f32::to_bits)));
        }
    }
}
