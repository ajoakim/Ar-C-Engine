//! Reprojection of a latitude/longitude mosaic onto cube-face tile nodes.
//!
//! Each tile node is a direction `vertex_dir(id, T, i, j)` (exact-op, shared with the runtime).
//! Here, and only here, the direction is converted to latitude and longitude with trigonometry
//! (polar axis +Y, longitude 0 at +X, east towards -Z, right-handed; see ADR-0021).
//!
//! The node value is an area-correct average over the node's footprint: a square of side equal to
//! the nominal node spacing (`(pi/2) / lattice size` radians) in the tangent plane at the node
//! direction, sampled on an `m x m` grid of points, each read from the source by bilinear
//! interpolation between cell centres. `m` is chosen so that the sample spacing is at most one
//! source cell, so the average is a box filter over every source cell under the footprint
//! (downsampling) and degenerates to plain bilinear interpolation when the source is coarser than
//! the node spacing (upsampling). The footprint depends only on the node direction and the level,
//! so a node shared by two tiles or two cube faces gets the identical value from both sides, and
//! the polar caps need no special case (a lat/lon-aligned box would be wrong there). Sample
//! spacing is chosen from the latitude cell size, so a source that is much finer in longitude at
//! high latitude is sampled, not box-filtered, along that axis (documented limitation).

use engine_sdk::DVec3;
use planetary_core::{PatchId, vertex_dir};
use planetary_dataset::build::quantise;
use planetary_dataset::{DatasetError, Tile, TileSource};

use crate::raster::{Mosaic, NODATA, Window};

/// Latitude and longitude in degrees of a unit direction (the engine's Earth convention).
pub fn dir_to_lat_lon(x: f64, y: f64, z: f64) -> (f64, f64) {
    let lat = y.clamp(-1.0, 1.0).asin().to_degrees();
    let lon = (-z).atan2(x).to_degrees();
    (lat, lon)
}

/// Inverse of [`dir_to_lat_lon`], used by tests.
pub fn lat_lon_to_dir(lat_deg: f64, lon_deg: f64) -> (f64, f64, f64) {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    (la.cos() * lo.cos(), la.sin(), -la.cos() * lo.sin())
}

/// Orthonormal tangent basis at unit direction `d`, a pure function of `d`.
pub(crate) fn tangent_basis(d: DVec3) -> (DVec3, DVec3) {
    let (ax, ay, az) = (d.x.abs(), d.y.abs(), d.z.abs());
    let helper = if ax <= ay && ax <= az {
        DVec3::new(1.0, 0.0, 0.0)
    } else if ay <= az {
        DVec3::new(0.0, 1.0, 0.0)
    } else {
        DVec3::new(0.0, 0.0, 1.0)
    };
    let c = d.cross(helper);
    let e1 = c / c.length();
    let e2 = d.cross(e1);
    (e1, e2)
}

/// Reprojects a mosaic to tiles. Holes in the source are an error unless `fill` is set.
pub struct RasterTileSource {
    pub mosaic: Mosaic,
    pub intervals: u32,
    pub fill: Option<i16>,
}

/// Source-space position (fractional cell coordinates, cell centres at integers) of a sample.
struct Pos {
    row: f64,
    col: f64,
}

impl RasterTileSource {
    /// Nominal node spacing in radians at tile level `level`.
    fn spacing(&self, level: u8) -> f64 {
        let g = (u64::from(self.intervals) << level) as f64;
        core::f64::consts::FRAC_PI_2 / g
    }

    /// Samples per axis for node footprints of `spacing` radians.
    fn subsamples(&self, spacing: f64) -> u32 {
        let cell = self.mosaic.dlat.to_radians();
        ((spacing / cell).ceil().max(1.0) as u32).min(16)
    }

    fn pos(&self, p: DVec3) -> Pos {
        let m = &self.mosaic;
        let (lat, lon) = dir_to_lat_lon(p.x, p.y, p.z);
        let lon_rel = (lon - m.west).rem_euclid(360.0);
        Pos {
            row: (m.north - lat) / m.dlat - 0.5,
            col: lon_rel / m.dlon - 0.5,
        }
    }

    /// Calls `f` for every sub-sample position of node direction `d`.
    fn for_each_sample(&self, d: DVec3, spacing: f64, m: u32, mut f: impl FnMut(Pos)) {
        let (e1, e2) = tangent_basis(d);
        for b in 0..m {
            let y = ((f64::from(b) + 0.5) / f64::from(m) - 0.5) * spacing;
            for a in 0..m {
                let x = ((f64::from(a) + 0.5) / f64::from(m) - 0.5) * spacing;
                let q = d + e1 * x + e2 * y;
                f(self.pos(q / q.length()));
            }
        }
    }

    /// Row and column ranges needed for the sub-samples of all nodes.
    fn window_bounds(&self, dirs: &[DVec3], spacing: f64, m: u32) -> (usize, usize, usize, usize) {
        let mo = &self.mosaic;
        let (mut r_lo, mut r_hi, mut c_lo, mut c_hi) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for &d in dirs {
            self.for_each_sample(d, spacing, m, |p| {
                r_lo = r_lo.min(p.row);
                r_hi = r_hi.max(p.row);
                c_lo = c_lo.min(p.col);
                c_hi = c_hi.max(p.col);
            });
        }
        let r0 = (r_lo.floor() - 1.0).max(0.0) as usize;
        let r1 = (r_hi.ceil() + 2.0).clamp(0.0, mo.height as f64) as usize;
        let wf = mo.width as f64;
        // Samples beyond a pole read the mirrored rows half a turn away, so they need every column.
        let over_pole = r_lo < 0.0 || r_hi > mo.height as f64 - 1.0;
        let wide =
            mo.wraps && (over_pole || c_lo < 0.0 || c_hi > wf - 1.0 || c_hi - c_lo > wf * 0.5);
        if wide {
            (r0, r1, 0, mo.width)
        } else {
            (
                r0,
                r1,
                (c_lo.floor() - 1.0).max(0.0) as usize,
                (c_hi.ceil() + 2.0).clamp(0.0, wf) as usize,
            )
        }
    }

    /// Bilinear value at a source position; `None` if every neighbour is missing.
    fn bilinear(&self, win: &Window, p: &Pos) -> Option<f64> {
        let m = &self.mosaic;
        let (r0, c0) = (p.row.floor(), p.col.floor());
        let (fr, fc) = (p.row - r0, p.col - c0);
        let mut sum = 0.0;
        let mut wsum = 0.0;
        for (dr, wr) in [(0i64, 1.0 - fr), (1, fr)] {
            // Beyond a pole a global grid continues on the opposite meridian; otherwise the edge
            // row repeats.
            let raw = r0 as i64 + dr;
            let h = m.height as i64;
            let (r, flip) = if raw < 0 && m.wraps {
                (-raw - 1, true)
            } else if raw >= h && m.wraps {
                (2 * h - raw - 1, true)
            } else {
                (raw.clamp(0, h - 1), false)
            };
            let r = r.clamp(0, h - 1);
            for (dc, wc) in [(0i64, 1.0 - fc), (1, fc)] {
                let c = c0 as i64 + dc + if flip { m.width as i64 / 2 } else { 0 };
                let c = if m.wraps {
                    c.rem_euclid(m.width as i64)
                } else if c < 0 || c >= m.width as i64 {
                    continue;
                } else {
                    c
                };
                let v = win.get(r, c);
                let w = wr * wc;
                if v != NODATA && w > 0.0 {
                    sum += w * f64::from(v);
                    wsum += w;
                }
            }
        }
        if wsum > 0.0 { Some(sum / wsum) } else { None }
    }
}

impl TileSource for RasterTileSource {
    fn finest_tile(&self, id: PatchId) -> Result<Tile, DatasetError> {
        let t = self.intervals;
        let dirs: Vec<DVec3> = (0..=t)
            .flat_map(|j| (0..=t).map(move |i| vertex_dir(id, t, i, j)))
            .collect();
        let spacing = self.spacing(id.level());
        let m = self.subsamples(spacing);
        let (r0, r1, c0, c1) = self.window_bounds(&dirs, spacing, m);
        let win = self
            .mosaic
            .read_window(r0, r1, c0, c1)
            .map_err(|e| DatasetError::Source(e.to_string()))?;
        let mut data = Vec::with_capacity(dirs.len());
        for (k, &d) in dirs.iter().enumerate() {
            let (mut sum, mut count) = (0.0, 0u32);
            self.for_each_sample(d, spacing, m, |p| {
                if let Some(v) = self.bilinear(&win, &p) {
                    sum += v;
                    count += 1;
                }
            });
            let v = if count > 0 {
                quantise(sum / f64::from(count))
            } else {
                self.fill.ok_or_else(|| {
                    let (lat, lon) = dir_to_lat_lon(d.x, d.y, d.z);
                    DatasetError::Source(format!(
                        "tile {:#x} node {k}: no source data at lat {lat:.4}, lon {lon:.4} (use --fill-missing to fill)",
                        id.raw()
                    ))
                })?
            };
            data.push(v);
        }
        Tile::new(t, data)
    }
}
