//! Bicubic (Catmull-Rom) interpolation on the tile lattice (plan 14-05).
//!
//! Catmull-Rom interpolates: at a lattice node the weights are exactly `[0, 1, 0, 0]`, so the
//! stored node value comes back bit for bit and edge nodes shared between tiles and cube faces
//! stay identical. Between nodes the surface is C1 (no creases along lattice lines as with
//! bilinear). A cubic B-spline was rejected because it does not return the node values.
//!
//! The 4 x 4 stencil of a cell reaches one node beyond the cell on each side. Beyond a cube face
//! edge the missing node is extrapolated linearly from the two nearest nodes of the same row or
//! column (`2 p0 - p1`), which uses only nodes on that row, so two faces that share an edge row
//! agree on it. When a neighbouring tile is not available the caller falls back to
//! [`bilinear`] on the four nodes of its own tile.
//!
//! Only `+ - * /` are used (ADR-0008). Catmull-Rom can overshoot the neighbouring node values by
//! at most 7.5 percent of the local node difference per axis; [`CUBIC_DEVIATION`] bounds the
//! total deviation from the bilinear surface (see `LocalBound`).

pub use planetary_core::CUBIC_DEVIATION;

/// Catmull-Rom weights of the four stencil nodes at fraction `t` in `[0, 1]`.
#[must_use]
pub fn cr_weights(t: f64) -> [f64; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [
        0.5 * (-t3 + 2.0 * t2 - t),
        0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
        0.5 * (-3.0 * t3 + 4.0 * t2 + t),
        0.5 * (t3 - t2),
    ]
}

/// Tensor-product Catmull-Rom of a stencil `p[j][i]` (`j` along `v`, `i` along `u`).
#[must_use]
pub fn bicubic(p: &[[f64; 4]; 4], fu: f64, fv: f64) -> f64 {
    let (wu, wv) = (cr_weights(fu), cr_weights(fv));
    let mut out = 0.0;
    for (row, w) in p.iter().zip(wv) {
        out += w * (wu[0] * row[0] + wu[1] * row[1] + wu[2] * row[2] + wu[3] * row[3]);
    }
    out
}

/// Bilinear interpolation of the four inner stencil nodes (`p[1..=2][1..=2]`).
#[must_use]
pub fn bilinear(p: &[[f64; 4]; 4], fu: f64, fv: f64) -> f64 {
    let bottom = p[1][1] * (1.0 - fu) + p[1][2] * fu;
    let top = p[2][1] * (1.0 - fu) + p[2][2] * fu;
    bottom * (1.0 - fv) + top * fv
}

/// Assembles the stencil of cell `(cx, cy)` on a lattice of `0..=last` nodes per axis, for nodes
/// of `N` channels (1 for heights, 3 for colour).
///
/// `fetch(gx, gy)` returns the node at lattice coordinates inside `0..=last` or `None` when it is
/// not available. Returns `None` when a node of the 4 x 4 stencil (after face-edge extrapolation)
/// cannot be fetched; the caller then uses the four nodes of the cell alone.
pub fn stencil_n<const N: usize>(
    cx: u64,
    cy: u64,
    last: u64,
    fetch: &mut dyn FnMut(u64, u64) -> Option<[f64; N]>,
) -> Option<[[[f64; N]; 4]; 4]> {
    let mut p = [[[0.0f64; N]; 4]; 4];
    // Rows with a valid `gy`, columns extrapolated beyond the lattice along the row.
    for (jj, row) in p.iter_mut().enumerate() {
        let gy = cy as i64 - 1 + jj as i64;
        if gy < 0 || gy > last as i64 {
            continue;
        }
        let gy = gy as u64;
        for (ii, cell) in row.iter_mut().enumerate() {
            let gx = cx as i64 - 1 + ii as i64;
            *cell = if gx < 0 {
                let (a, b) = (fetch(0, gy)?, fetch(1, gy)?);
                std::array::from_fn(|c| 2.0 * a[c] - b[c])
            } else if gx > last as i64 {
                let (a, b) = (fetch(last, gy)?, fetch(last - 1, gy)?);
                std::array::from_fn(|c| 2.0 * a[c] - b[c])
            } else {
                fetch(gx as u64, gy)?
            };
        }
    }
    // Rows beyond the lattice, extrapolated along the column from the two nearest valid rows.
    if cy == 0 {
        p[0] = std::array::from_fn(|i| std::array::from_fn(|c| 2.0 * p[1][i][c] - p[2][i][c]));
    }
    if cy + 2 > last {
        p[3] = std::array::from_fn(|i| std::array::from_fn(|c| 2.0 * p[2][i][c] - p[1][i][c]));
    }
    Some(p)
}

/// Single-channel [`stencil_n`].
pub fn stencil(
    cx: u64,
    cy: u64,
    last: u64,
    fetch: &mut dyn FnMut(u64, u64) -> Option<f64>,
) -> Option<[[f64; 4]; 4]> {
    let p = stencil_n::<1>(cx, cy, last, &mut |x, y| fetch(x, y).map(|v| [v]))?;
    Some(std::array::from_fn(|j| std::array::from_fn(|i| p[j][i][0])))
}

/// Channel `c` of a multi-channel stencil as a single-channel one.
#[must_use]
pub fn channel<const N: usize>(p: &[[[f64; N]; 4]; 4], c: usize) -> [[f64; 4]; 4] {
    std::array::from_fn(|j| std::array::from_fn(|i| p[j][i][c]))
}

/// Smallest and largest of the four inner nodes of a stencil (the cell's own corners).
#[must_use]
pub fn inner_range(p: &[[f64; 4]; 4]) -> (f64, f64) {
    let v = [p[1][1], p[1][2], p[2][1], p[2][2]];
    (
        v.iter().copied().fold(f64::INFINITY, f64::min),
        v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_are_exact_at_the_nodes_and_sum_to_one() {
        assert_eq!(cr_weights(0.0)[1], 1.0);
        assert_eq!(cr_weights(0.0)[0].abs(), 0.0);
        assert_eq!(cr_weights(0.0)[2], 0.0);
        assert_eq!(cr_weights(0.0)[3], 0.0);
        let w1 = cr_weights(1.0);
        assert_eq!([w1[0], w1[1], w1[2], w1[3]], [0.0, 0.0, 1.0, 0.0]);
        for i in 0..=100 {
            let t = f64::from(i) / 100.0;
            let s: f64 = cr_weights(t).iter().sum();
            assert!((s - 1.0).abs() < 1e-12, "t = {t}");
        }
    }

    #[test]
    fn a_plane_is_reproduced_exactly_and_nodes_come_back_bit_for_bit() {
        let mut p = [[0.0; 4]; 4];
        for (j, row) in p.iter_mut().enumerate() {
            for (i, v) in row.iter_mut().enumerate() {
                *v = 3.0 * i as f64 - 2.0 * j as f64 + 7.0;
            }
        }
        for (fu, fv) in [(0.25, 0.75), (0.5, 0.5), (0.1, 0.9)] {
            let want = 3.0 * (1.0 + fu) - 2.0 * (1.0 + fv) + 7.0;
            assert!((bicubic(&p, fu, fv) - want).abs() < 1e-12);
        }
        let q = [
            [1.5, 9.0, -3.0, 4.0],
            [2.0, 11.0, 8.0, -7.0],
            [5.0, -6.0, 13.0, 1.0],
            [0.5, 2.0, 3.0, 4.0],
        ];
        assert_eq!(bicubic(&q, 0.0, 0.0), q[1][1]);
        assert_eq!(bicubic(&q, 1.0, 0.0), q[1][2]);
        assert_eq!(bicubic(&q, 0.0, 1.0), q[2][1]);
        assert_eq!(bicubic(&q, 1.0, 1.0), q[2][2]);
    }

    #[test]
    fn deviation_from_bilinear_stays_inside_the_documented_bound() {
        // Random-ish stencils built from a deterministic generator.
        let mut s = 0x1234_5678_u64;
        let mut next = || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((s >> 33) as f64 / (1u64 << 31) as f64) * 200.0 - 100.0
        };
        for _ in 0..2000 {
            let mut p = [[0.0; 4]; 4];
            let mut g = 0.0f64;
            for row in &mut p {
                for v in row.iter_mut() {
                    *v = next();
                }
            }
            for j in 0..4 {
                for i in 0..4 {
                    if i < 3 {
                        g = g.max((p[j][i + 1] - p[j][i]).abs());
                    }
                    if j < 3 {
                        g = g.max((p[j + 1][i] - p[j][i]).abs());
                    }
                }
            }
            for (fu, fv) in [
                (0.3, 0.6),
                (0.5, 0.5),
                (0.85, 0.15),
                (0.5, 0.0),
                (1.0 / 3.0, 2.0 / 3.0),
                (2.0 / 3.0, 1.0 / 3.0),
                (0.25, 0.25),
            ] {
                let d = (bicubic(&p, fu, fv) - bilinear(&p, fu, fv)).abs();
                assert!(d <= CUBIC_DEVIATION * g + 1e-9, "{d} > {g}");
            }
        }
    }

    #[test]
    fn the_stencil_extrapolates_beyond_the_lattice_edge_and_fails_on_a_missing_node() {
        // A linear field is reproduced by the extrapolation on every side.
        let field = |x: u64, y: u64| 2.0 * x as f64 + 5.0 * y as f64;
        let last = 8;
        for (cx, cy) in [(0u64, 0u64), (7, 7), (0, 7), (3, 0), (4, 4)] {
            let p = stencil(cx, cy, last, &mut |x, y| Some(field(x, y))).expect("stencil");
            for (j, row) in p.iter().enumerate() {
                for (i, v) in row.iter().enumerate() {
                    let want =
                        2.0 * (cx as f64 - 1.0 + i as f64) + 5.0 * (cy as f64 - 1.0 + j as f64);
                    assert!((v - want).abs() < 1e-12, "cell ({cx},{cy}) node ({i},{j})");
                }
            }
        }
        assert!(stencil(3, 3, last, &mut |x, y| (x != 4 || y != 3).then_some(1.0)).is_none());
    }
}
