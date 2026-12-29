//! Smooth surfaces from grids of points: the cloth of awnings, banners and washing, and the thin
//! shells of gutters and pipes (village redesign, WP3). The grid is `g[i][j]`: `j` runs along a row,
//! `i` from row to row, and the front faces the way `d(j) x d(i)` points.

use engine_sdk::{Vec3, VertexPosNormalUv};

use crate::kit::MeshBuilder;

/// Area-weighted vertex normals of the grid; with `wrap` the first and last column are one seam.
pub(crate) fn grid_normals(g: &[Vec<Vec3>], wrap: bool) -> Vec<Vec<Vec3>> {
    let (rows, cols) = (g.len(), g[0].len());
    let mut n = vec![vec![Vec3::ZERO; cols]; rows];
    for i in 0..rows - 1 {
        for j in 0..cols - 1 {
            let (a, b, c, d) = (g[i][j], g[i][j + 1], g[i + 1][j + 1], g[i + 1][j]);
            let f = (b - a).cross(c - a) + (c - a).cross(d - a);
            for (ii, jj) in [(i, j), (i, j + 1), (i + 1, j + 1), (i + 1, j)] {
                n[ii][jj] += f;
            }
        }
    }
    if wrap {
        for row in &mut n {
            let s = row[0] + row[cols - 1];
            row[0] = s;
            row[cols - 1] = s;
        }
    }
    for row in &mut n {
        for q in row {
            *q = q.try_normalize().unwrap_or(Vec3::Z);
        }
    }
    n
}

/// Add the grid as one smooth surface with isotropic UVs (metres over `tile`); `flip` turns it
/// inside out.
pub(crate) fn skin(m: &mut MeshBuilder, g: &[Vec<Vec3>], tile: f32, flip: bool, wrap: bool) {
    let (rows, cols) = (g.len(), g[0].len());
    if rows < 2 || cols < 2 {
        return;
    }
    let normals = grid_normals(g, wrap);
    let mut u = vec![vec![0.0f32; cols]; rows];
    let mut v = vec![vec![0.0f32; cols]; rows];
    for i in 0..rows {
        for j in 0..cols {
            if j > 0 {
                u[i][j] = u[i][j - 1] + (g[i][j] - g[i][j - 1]).length();
            }
            if i > 0 {
                v[i][j] = v[i - 1][j] + (g[i][j] - g[i - 1][j]).length();
            }
        }
    }
    let base = m.vertices.len() as u32;
    let sign = if flip { -1.0 } else { 1.0 };
    for i in 0..rows {
        for j in 0..cols {
            m.vertices.push(VertexPosNormalUv {
                position: g[i][j].to_array(),
                normal: (normals[i][j] * sign).to_array(),
                uv: [u[i][j] / tile, -v[i][j] / tile],
            });
        }
    }
    let at = |i: usize, j: usize| base + (i * cols + j) as u32;
    for i in 0..rows - 1 {
        for j in 0..cols - 1 {
            let (a, b, c, d) = (at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j));
            if flip {
                m.indices.extend_from_slice(&[a, c, b, a, d, c]);
            } else {
                m.indices.extend_from_slice(&[a, b, c, a, c, d]);
            }
        }
    }
}

/// Cloth seen from both sides: the grid and a copy `thick` metres behind it, turned the other way
/// (a hem's worth of thickness, so a fold's edge is never a hole).
pub(crate) fn cloth(m: &mut MeshBuilder, g: &[Vec<Vec3>], tile: f32, thick: f32) {
    skin(m, g, tile, false, false);
    let n = grid_normals(g, false);
    let back: Vec<Vec<Vec3>> = g
        .iter()
        .zip(&n)
        .map(|(row, nr)| row.iter().zip(nr).map(|(p, q)| *p - *q * thick).collect())
        .collect();
    skin(m, &back, tile, true, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_grid_faces_where_dj_cross_di_points() {
        let g = vec![
            vec![Vec3::ZERO, Vec3::X],
            vec![Vec3::new(0.0, -1.0, 0.0), Vec3::new(1.0, -1.0, 0.0)],
        ];
        let mut m = MeshBuilder::new();
        skin(&mut m, &g, 1.0, false, false);
        // dj = +X, di = -Y: X x -Y = -Z.
        assert!(m.vertices.iter().all(|v| v.normal[2] < -0.99));
        let mut f = MeshBuilder::new();
        skin(&mut f, &g, 1.0, true, false);
        assert!(f.vertices.iter().all(|v| v.normal[2] > 0.99));
    }
}
