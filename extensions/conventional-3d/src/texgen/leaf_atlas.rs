//! The leaf atlas of ivy, rose, hedge and shrub cards (R23 to R26, village redesign WP4). Owner:
//! WP4. Leaves are 64 px cells of a 1024 atlas with a leaf-shaped alpha cutout; the plant builders
//! map each card to a cell.

/// Pixels per leaf cell side.
pub const CELL: u32 = 64;
/// Cells per atlas side (1024 px).
pub const CELLS: u32 = 16;

/// The uv rectangle `[u0, v0, u1, v1]` of leaf cell `index` (wrapping), row-major.
#[must_use]
pub fn cell_uv(index: u32) -> [f32; 4] {
    let i = index % (CELLS * CELLS);
    let (cx, cy) = (i % CELLS, i / CELLS);
    let d = 1.0 / CELLS as f32;
    [
        cx as f32 * d,
        cy as f32 * d,
        (cx + 1) as f32 * d,
        (cy + 1) as f32 * d,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_tile_the_atlas() {
        assert_eq!(cell_uv(0), [0.0, 0.0, 1.0 / 16.0, 1.0 / 16.0]);
        assert_eq!(cell_uv(255)[2..], [1.0, 1.0]);
        assert_eq!(cell_uv(256), cell_uv(0));
    }
}
