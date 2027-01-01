//! Procedural foliage meshes for instancing (Phase 83, ADR-0099): a conifer, a broadleaf tree, a
//! grass tuft and a rice clump.
//!
//! Every mesh takes its colour from a small palette texture (`palette_texture`): `uv.x` picks the
//! colour (bark, leaf, tip) and a blade's colour runs along `uv.x` with the height, so one batch
//! and one material draw a whole species. The lit path culls back faces, so blades and cards are
//! written with both windings. Origin at the foot, +Y up, units metres.

use std::f32::consts::{PI, TAU};

use engine_sdk::VertexPosNormalUv;

use crate::import::{ImportedMesh, ImportedTexture};

/// Texels of a palette; a colour `i` is sampled at `u = (i + 0.5) / PALETTE_LEN`.
pub const PALETTE_LEN: u32 = 4;

/// A mesh and the palette it samples.
#[derive(Debug, Clone, PartialEq)]
pub struct FoliageMesh {
    /// Indexed lit-layout geometry.
    pub mesh: ImportedMesh,
    /// `PALETTE_LEN` sRGB colours.
    pub palette: [[u8; 4]; PALETTE_LEN as usize],
}

/// The palette as a `PALETTE_LEN` x 1 texture.
#[must_use]
pub fn palette_texture(palette: &[[u8; 4]; PALETTE_LEN as usize]) -> ImportedTexture {
    ImportedTexture {
        width: PALETTE_LEN,
        height: 1,
        rgba8: palette.iter().flatten().copied().collect(),
    }
}

fn u_of(colour: f32) -> f32 {
    (colour + 0.5) / PALETTE_LEN as f32
}

#[derive(Default)]
struct Builder {
    v: Vec<VertexPosNormalUv>,
    i: Vec<u32>,
}

impl Builder {
    fn vert(&mut self, p: [f32; 3], n: [f32; 3], u: f32) -> u32 {
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
        self.v.push(VertexPosNormalUv {
            position: p,
            normal: [n[0] / len, n[1] / len, n[2] / len],
            uv: [u_of(u), 0.5],
        });
        (self.v.len() - 1) as u32
    }

    fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.i.extend_from_slice(&[a, b, c]);
    }

    /// A ring of `n` vertices at height `y` and radius `r`; the normal tilts up by `lift`.
    fn ring(&mut self, n: u32, y: f32, r: f32, lift: f32, u: f32) -> u32 {
        let first = self.v.len() as u32;
        for k in 0..n {
            let a = TAU * k as f32 / n as f32;
            self.vert([r * a.cos(), y, r * a.sin()], [a.cos(), lift, a.sin()], u);
        }
        first
    }

    /// Join two rings of `n` vertices (counter-clockwise outward when `hi` is above `lo`).
    fn band(&mut self, lo: u32, hi: u32, n: u32) {
        for k in 0..n {
            let k1 = (k + 1) % n;
            self.tri(lo + k, hi + k, hi + k1);
            self.tri(lo + k, hi + k1, lo + k1);
        }
    }

    /// A cone from a ring at `y0` to a point at `y1`.
    fn cone(&mut self, n: u32, y0: f32, y1: f32, r: f32, u: f32) {
        let slope = r / (y1 - y0);
        let base = self.ring(n, y0, r, slope, u);
        let tip = self.v.len() as u32;
        for k in 0..n {
            let a = TAU * (k as f32 + 0.5) / n as f32;
            self.vert([0.0, y1, 0.0], [a.cos(), slope, a.sin()], u);
        }
        for k in 0..n {
            self.tri(base + k, tip + k, base + (k + 1) % n);
        }
    }

    /// A vertical, tapering blade facing +Z in its own plane, bent forward by `bend` at the tip (a
    /// parabola, so it arches and does not kink), then turned by `yaw` and moved to (x, z); both
    /// faces. `u0..u1` is the palette run. Four rows, so three segments, the last a single
    /// triangle to a point.
    #[allow(clippy::too_many_arguments)]
    fn blade(&mut self, x: f32, z: f32, yaw: f32, h: f32, w: f32, bend: f32, u: (f32, f32)) {
        let (s, c) = yaw.sin_cos();
        let at = |lx: f32, y: f32, lz: f32| [x + lx * c + lz * s, y, z - lx * s + lz * c];
        let dir = |n: [f32; 3]| [n[0] * c + n[2] * s, n[1], -n[0] * s + n[2] * c];
        // (height fraction, half width factor); forward offset is bend * t^2.
        let rows = [(0.0f32, 1.0f32), (0.38, 0.95), (0.72, 0.62), (1.0, 0.0)];
        let mut idx = Vec::new();
        for (t, half) in rows {
            let up = (1.0 - t) * u.0 + t * u.1;
            // The normal follows the arch: it leans further forward and down towards the tip.
            let slope = 2.0 * bend * t / h.max(1e-4);
            let n = dir([0.0, 0.8 - 0.2 * t, 0.6 + slope.min(1.0) * 0.4]);
            let a = self.vert(at(-w * half, h * t, bend * t * t), n, up);
            let b = self.vert(at(w * half, h * t, bend * t * t), n, up);
            idx.push((a, b));
        }
        for k in 0..2 {
            let ((a0, b0), (a1, b1)) = (idx[k], idx[k + 1]);
            self.tri(a0, b0, b1);
            self.tri(a0, b1, a1);
        }
        let ((a2, b2), (a3, _)) = (idx[2], idx[3]);
        self.tri(a2, b2, a3);
        // The back face: own vertices with the normal reversed.
        let back = self.v.len() as u32;
        let first = idx[0].0 as usize;
        let copy: Vec<VertexPosNormalUv> = self.v[first..first + 8].to_vec();
        for mut p in copy {
            p.normal = [-p.normal[0], p.normal[1], -p.normal[2]];
            // Mirror the lean about the blade plane: the normal still tilts up.
            self.v.push(p);
        }
        for k in 0..2u32 {
            let (a0, b0, a1, b1) = (
                back + 2 * k,
                back + 2 * k + 1,
                back + 2 * k + 2,
                back + 2 * k + 3,
            );
            self.tri(a0, b1, b0);
            self.tri(a0, a1, b1);
        }
        self.tri(back + 4, back + 6, back + 5);
    }

    /// A cup-shaped head of radius `r` at `at` opening along the unit `axis`: a six-petal star
    /// (twelve points, the petal tips at `r` and the notches at 0.55 `r`, the rim a little behind
    /// the centre so it is a shallow cup) round a centre of a third of the radius; both faces.
    fn head(&mut self, at: [f32; 3], r: f32, yaw: f32, axis: [f32; 3], petal: f32, centre: f32) {
        let up = if axis[1].abs() < 0.9 {
            [0.0, 1.0, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let cross = |a: [f32; 3], b: [f32; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let norm = |a: [f32; 3]| {
            let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-6);
            [a[0] / l, a[1] / l, a[2] / l]
        };
        let ax = norm(axis);
        let side = norm(cross(ax, up));
        let tang = cross(ax, side);
        for (ring, u, lift) in [(true, petal, 0.0f32), (false, centre, 0.004)] {
            let pts: Vec<(f32, f32)> = if ring {
                (0..12)
                    .map(|k| {
                        let a = yaw + TAU * k as f32 / 12.0;
                        let rad = if k % 2 == 0 { r } else { 0.55 * r };
                        (rad * a.cos(), rad * a.sin())
                    })
                    .collect()
            } else {
                (0..5)
                    .map(|k| {
                        let a = yaw + TAU * k as f32 / 5.0;
                        (0.33 * r * a.cos(), 0.33 * r * a.sin())
                    })
                    .collect()
            };
            let pos = |(x, y): (f32, f32), back: f32| {
                // Tips hang back by 0.26 r, the notches by 0.11 r: a real cup, not a star laid flat.
                let rho = x.hypot(y) / r;
                let dip = if ring {
                    -0.32 * r * (rho - 0.2).max(0.0)
                } else {
                    0.0
                };
                let d = dip + lift * back;
                [
                    at[0] + side[0] * x + tang[0] * y + ax[0] * d,
                    at[1] + side[1] * x + tang[1] * y + ax[1] * d,
                    at[2] + side[2] * x + tang[2] * y + ax[2] * d,
                ]
            };
            for (front, nz) in [(true, 1.0f32), (false, -1.0)] {
                let base = self.v.len() as u32;
                let tilt = |p: (f32, f32)| {
                    // The shading normal leans outward a little: a cup, not a plate.
                    let k = 0.25 * (p.0.hypot(p.1) / r);
                    norm([
                        ax[0] * nz + (side[0] * p.0 + tang[0] * p.1) / r * k,
                        ax[1] * nz + (side[1] * p.0 + tang[1] * p.1) / r * k,
                        ax[2] * nz + (side[2] * p.0 + tang[2] * p.1) / r * k,
                    ])
                };
                self.vert(
                    pos((0.0, 0.0), nz),
                    norm([ax[0] * nz, ax[1] * nz, ax[2] * nz]),
                    u,
                );
                for &p in &pts {
                    self.vert(pos(p, nz), tilt(p), u);
                }
                let n = pts.len() as u32;
                for k in 0..n {
                    if front {
                        self.tri(base, base + 1 + k, base + 1 + (k + 1) % n);
                    } else {
                        self.tri(base, base + 1 + (k + 1) % n, base + 1 + k);
                    }
                }
            }
        }
    }

    /// A diamond card (a leaf) of half sizes `w` and `h` rolled by `roll` about +Z, centred at
    /// `at` and facing +Z with its normal leaned up; both faces.
    fn leaf(&mut self, at: [f32; 3], w: f32, h: f32, roll: f32, u: f32) {
        let (s, c) = roll.sin_cos();
        let corner = |x: f32, y: f32| [at[0] + x * c - y * s, at[1] + x * s + y * c, at[2]];
        let pts = [
            corner(0.0, -h),
            corner(w, 0.0),
            corner(0.0, h),
            corner(-w, 0.0),
        ];
        for (front, n) in [(true, [0.0, 0.35, 1.0]), (false, [0.0, 0.35, -1.0])] {
            let base = self.v.len() as u32;
            for p in pts {
                self.vert(p, n, u);
            }
            if front {
                self.tri(base, base + 1, base + 2);
                self.tri(base, base + 2, base + 3);
            } else {
                self.tri(base, base + 2, base + 1);
                self.tri(base, base + 3, base + 2);
            }
        }
    }

    /// A flat six-sided bloom of radius `r` at `at` facing +Z, petals round a centre; both faces.
    fn bloom(&mut self, at: [f32; 3], r: f32, yaw: f32, petal: f32, centre: f32) {
        for (rad, u, lift) in [(r, petal, 0.0), (r * 0.35, centre, 0.004)] {
            for (front, nz) in [(true, 1.0), (false, -1.0)] {
                let base = self.v.len() as u32;
                self.vert([at[0], at[1], at[2] + lift * nz], [0.0, 0.0, nz], u);
                for k in 0..6 {
                    let a = yaw + TAU * k as f32 / 6.0;
                    self.vert(
                        [
                            at[0] + rad * a.cos(),
                            at[1] + rad * a.sin(),
                            at[2] + lift * nz,
                        ],
                        [0.0, 0.0, nz],
                        u,
                    );
                }
                for k in 0..6u32 {
                    if front {
                        self.tri(base, base + 1 + k, base + 1 + (k + 1) % 6);
                    } else {
                        self.tri(base, base + 1 + (k + 1) % 6, base + 1 + k);
                    }
                }
            }
        }
    }

    fn finish(self) -> ImportedMesh {
        ImportedMesh {
            vertices: self.v,
            indices: self.i,
            material: None,
            tangents: None,
        }
    }
}

fn unit(i: u32, k: u32) -> f32 {
    let mut h =
        (i.wrapping_mul(0x9E37_79B1) ^ k.wrapping_mul(0x85EB_CA6B)).wrapping_add(0x27D4_EB2F);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// A conifer (cedar): a six-sided trunk and `tiers` stacked cones. Palette: bark, dark leaf.
#[must_use]
pub fn conifer(height: f32, tiers: u32) -> FoliageMesh {
    let tiers = tiers.clamp(2, 8);
    let mut b = Builder::default();
    let trunk_h = height * 0.22;
    let (lo, hi) = (
        b.ring(6, 0.0, height * 0.035, 0.0, 0.0),
        b.ring(6, trunk_h, height * 0.025, 0.0, 0.0),
    );
    b.band(lo, hi, 6);
    for t in 0..tiers {
        let f = t as f32 / tiers as f32;
        let y0 = trunk_h * 0.6 + (height - trunk_h * 0.6) * f * 0.8;
        let r = height * 0.28 * (1.0 - f * 0.8);
        b.cone(10, y0, y0 + (height - y0) * 0.45 + height * 0.06, r, 1.0);
    }
    FoliageMesh {
        mesh: b.finish(),
        palette: [
            [84, 62, 42, 255],
            [34, 78, 44, 255],
            [52, 104, 56, 255],
            [52, 104, 56, 255],
        ],
    }
}

/// A broadleaf tree: a trunk and a lumpy canopy ball of `rings` x 12 vertices. Palette: bark,
/// leaf, light leaf.
#[must_use]
pub fn broadleaf(height: f32, rings: u32) -> FoliageMesh {
    let rings = rings.clamp(3, 10);
    let mut b = Builder::default();
    let trunk_h = height * 0.45;
    let (lo, hi) = (
        b.ring(7, 0.0, height * 0.04, 0.0, 0.0),
        b.ring(7, trunk_h, height * 0.03, 0.0, 0.0),
    );
    b.band(lo, hi, 7);
    let (cy, cr) = (trunk_h + height * 0.27, height * 0.3);
    let mut prev = None;
    for r in 0..=rings {
        let phi = PI * r as f32 / rings as f32;
        let (ring_r, y) = (cr * phi.sin(), cy - cr * 0.85 * phi.cos());
        let first = b.v.len() as u32;
        for k in 0..12u32 {
            let a = TAU * k as f32 / 12.0;
            let lump = 1.0 + 0.12 * (unit(r, k) - 0.5);
            let p = [ring_r * lump * a.cos(), y, ring_r * lump * a.sin()];
            // Light leaf on top, dark below: the palette run follows the height.
            let u = 1.0 + (1.0 - (r as f32 / rings as f32)).clamp(0.0, 1.0);
            b.vert(
                p,
                [phi.sin() * a.cos(), -phi.cos(), phi.sin() * a.sin()],
                u.min(2.0),
            );
        }
        if let Some(p) = prev {
            // Ring `r` lies below ring `r - 1` (phi grows downwards): the band's `hi` is the previous ring.
            b.band(first, p, 12);
        }
        prev = Some(first);
    }
    FoliageMesh {
        mesh: b.finish(),
        palette: [
            [84, 62, 42, 255],
            [58, 110, 46, 255],
            [96, 150, 62, 255],
            [96, 150, 62, 255],
        ],
    }
}

fn blades(count: u32, radius: f32, height: f32, width: f32, bend: f32, tip_u: f32) -> ImportedMesh {
    let mut b = Builder::default();
    // Blades grow in clumps: five centres, each pulling its blades in and setting their height.
    let clumps = 5;
    for k in 0..count {
        let c = k % clumps;
        let (ca, cr) = (TAU * unit(c, 21), radius * 0.75 * unit(c, 22).sqrt());
        let spread = radius * 0.4 * unit(k, 2).sqrt();
        let a = TAU * unit(k, 1);
        let (x, z) = (
            ca.cos() * cr + spread * a.cos(),
            ca.sin() * cr + spread * a.sin(),
        );
        let clump_h = 0.75 + 0.25 * unit(c, 23);
        let h = height * clump_h * (0.5 + 0.5 * unit(k, 3));
        // Blades differ: thin and upright, broad and arching right over, some lodged low.
        let lean = unit(k, 5) * unit(k, 5);
        // The colour runs from a root shade (some darker) to a tip shade (some only mid green).
        let (u0, u1) = (0.45 * unit(k, 7), tip_u * (0.62 + 0.38 * unit(k, 8)));
        b.blade(
            x,
            z,
            TAU * unit(k, 4),
            h,
            width * (0.5 + 0.7 * unit(k, 6)),
            bend * 1.45 * (0.2 + 1.5 * lean),
            (u0, u1),
        );
    }
    b.finish()
}

/// A grass tuft of `count` blades in a disc. Palette: dark root, mid green, light tip.
#[must_use]
pub fn grass_tuft(count: u32, radius: f32, height: f32) -> FoliageMesh {
    FoliageMesh {
        mesh: blades(
            count.clamp(1, 64),
            radius,
            height,
            height * 0.045,
            height * 0.35,
            2.0,
        ),
        palette: [
            [44, 58, 26, 255],
            [84, 108, 44, 255],
            [140, 150, 72, 255],
            [140, 150, 72, 255],
        ],
    }
}

/// A climber on a wall (v1.31, ADR-0144): `leaves` leaf cards spread over a patch `width` wide and
/// `height` tall along a few wandering stems, thickest low down and ragged at the top, standing
/// 0 to 0.1 m off the wall plane (z = 0, facing +Z, x centred, y up from the foot). With `bloom`
/// (petal colour) it carries about one bloom for six leaves, as a climbing rose does. Palette: dark
/// leaf, leaf, light leaf, bloom (the petals).
#[must_use]
pub fn climber(
    width: f32,
    height: f32,
    leaves: u32,
    seed: u32,
    bloom: Option<[u8; 3]>,
) -> FoliageMesh {
    let mut b = Builder::default();
    let stems = 3 + seed % 3;
    for k in 0..leaves {
        let u = |j: u32| unit(seed.wrapping_mul(977).wrapping_add(k), j);
        // Thickest low: the height of a leaf is a power of a uniform, so the foot is dense.
        let y = 0.1 + (height - 0.2) * u(1).powf(1.6);
        let stem = (u(2) * stems as f32).floor();
        let sx = (stem + 0.5) / stems as f32 - 0.5;
        // The stem wanders; the leaves spread wider as the vine climbs and thins out at the edge.
        let wander = 0.12 * width * (y * 2.3 + stem * 1.9 + seed as f32).sin();
        let spread = width * (0.12 + 0.18 * y / height) * (u(3) - 0.5) * 2.0;
        let x = (sx * width * 0.9 + wander + spread).clamp(-0.5 * width, 0.5 * width);
        let size = 0.04 + 0.045 * u(4);
        let colour = (u(5) * 3.0).floor().min(2.0);
        b.leaf(
            [x, y, 0.1 * u(6)],
            size * 0.8,
            size * 1.15,
            TAU * u(7),
            colour,
        );
        if bloom.is_some() && k % 6 == 0 {
            b.bloom(
                [x, y, 0.1 * u(6) + 0.015],
                0.045 + 0.025 * u(8),
                TAU * u(9),
                3.0,
                2.0,
            );
        }
    }
    let petal = bloom.unwrap_or([0, 0, 0]);
    FoliageMesh {
        mesh: b.finish(),
        palette: [
            [26, 50, 24, 255],
            [48, 92, 36, 255],
            [92, 138, 52, 255],
            [petal[0], petal[1], petal[2], 255],
        ],
    }
}

/// A meadow tuft of up to 64 blades whose blades are `width_scale` times as wide as a grass
/// tuft's (v1.31): the near level of a grass patch has many thin blades, the far levels few wide
/// ones, so the patch keeps its cover as the blades thin out with distance.
#[must_use]
pub fn meadow_tuft(count: u32, radius: f32, height: f32, width_scale: f32) -> FoliageMesh {
    FoliageMesh {
        mesh: blades(
            count.clamp(1, 64),
            radius,
            height,
            height * 0.045 * width_scale,
            height * 0.35,
            2.0,
        ),
        ..grass_tuft(1, radius, height)
    }
}

/// A tuft of `count` wildflowers in a disc: thin stems with a flat six-petal head on each.
/// Palette: stem root, stem, petals, centre.
#[must_use]
pub fn wildflowers(
    count: u32,
    radius: f32,
    height: f32,
    petals: [u8; 3],
    centre: [u8; 3],
) -> FoliageMesh {
    let mut b = Builder::default();
    for k in 0..count.clamp(1, 12) {
        let a = TAU * unit(k, 1);
        let r = radius * unit(k, 2).sqrt();
        let h = height * (0.72 + 0.28 * unit(k, 3));
        let (x, z, yaw) = (r * a.cos(), r * a.sin(), TAU * unit(k, 4));
        let bend = height * 0.45 * (0.15 + unit(k, 5));
        b.blade(
            x,
            z,
            yaw,
            h,
            height * 0.014,
            bend,
            (0.0, 0.6 + 0.4 * unit(k, 9)),
        );
        // The tip of the stem after its arch (the blade leans along its own +z), and where it
        // points there: the head nods out along the stem's end, tilted about 50 degrees from
        // level on average, never a disc lying flat.
        let (s, c) = yaw.sin_cos();
        let tip = [x + bend * s, h, z + bend * c];
        let nod = 0.5 + 0.9 * unit(k, 8);
        let axis = [
            s * (2.0 * bend / h).min(1.0) * nod,
            1.0,
            c * (2.0 * bend / h).min(1.0) * nod,
        ];
        b.head(
            tip,
            height * (0.09 + 0.09 * unit(k, 6)),
            TAU * unit(k, 7),
            axis,
            2.0,
            3.0,
        );
    }
    FoliageMesh {
        mesh: b.finish(),
        palette: [
            [38, 62, 28, 255],
            [74, 116, 44, 255],
            [petals[0], petals[1], petals[2], 255],
            [centre[0], centre[1], centre[2], 255],
        ],
    }
}

/// A rice clump: long thin blades that arch over. Palette: stem green, green, ripe tip.
#[must_use]
pub fn rice_clump(count: u32, radius: f32, height: f32) -> FoliageMesh {
    FoliageMesh {
        mesh: blades(
            count.clamp(1, 64),
            radius,
            height,
            height * 0.03,
            height * 0.6,
            2.0,
        ),
        palette: [
            [70, 112, 52, 255],
            [112, 150, 62, 255],
            [196, 176, 84, 255],
            [196, 176, 84, 255],
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(f: &FoliageMesh, max_height: f32) {
        let m = &f.mesh;
        assert!(!m.vertices.is_empty() && m.indices.len().is_multiple_of(3));
        assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
        for v in &m.vertices {
            let n = v.normal;
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            assert!((len - 1.0).abs() < 1e-4);
            assert!(v.position.iter().all(|c| c.is_finite()));
            // A flower head nods over the stem's end, so it may rise a head's radius above it.
            assert!(v.position[1] >= -1e-5 && v.position[1] <= 1.15 * max_height + 1e-4);
            assert!((0.0..=1.0).contains(&v.uv[0]));
        }
    }

    #[test]
    fn a_climber_stays_in_its_patch_and_a_rose_carries_blooms() {
        let ivy = climber(1.6, 2.5, 140, 3, None);
        let rose = climber(1.6, 2.5, 140, 3, Some([200, 30, 50]));
        for f in [&ivy, &rose] {
            for v in &f.mesh.vertices {
                let p = v.position;
                assert!(p[0].abs() <= 0.5 * 1.6 + 0.1 && (-0.001..=2.5 + 0.001).contains(&p[1]));
                assert!((-0.001..=0.13).contains(&p[2]), "{}", p[2]);
            }
            assert!(f.mesh.indices.len().is_multiple_of(3));
        }
        // 140 leaves of two faces each are 560 triangles; a bloom adds 24 per six leaves.
        assert_eq!(ivy.mesh.indices.len() / 3, 140 * 4);
        assert_eq!(rose.mesh.indices.len() / 3, 140 * 4 + 24 * 24);
        assert_eq!(ivy, climber(1.6, 2.5, 140, 3, None), "deterministic");
        // The foot is thicker than the top.
        let low = ivy
            .mesh
            .vertices
            .iter()
            .filter(|v| v.position[1] < 0.8)
            .count();
        let high = ivy
            .mesh
            .vertices
            .iter()
            .filter(|v| v.position[1] > 1.7)
            .count();
        assert!(low > 2 * high, "{low} {high}");
    }

    #[test]
    fn a_meadow_tuft_thins_out_into_fewer_wider_blades() {
        let (near, far) = (
            meadow_tuft(40, 0.3, 0.8, 1.0),
            meadow_tuft(5, 0.3, 0.8, 3.0),
        );
        check(&near, 0.8);
        check(&far, 0.8);
        assert_eq!(near.mesh.indices.len() / 3, 40 * 10);
        assert!(far.mesh.indices.len() * 6 < near.mesh.indices.len());
        let width = |f: &FoliageMesh| {
            let xs = f.mesh.vertices.iter().take(2).map(|v| v.position);
            let p: Vec<_> = xs.collect();
            (p[0][0] - p[1][0]).hypot(p[0][2] - p[1][2])
        };
        assert!(width(&far) > 2.5 * width(&near));
    }

    #[test]
    fn every_species_is_well_formed_and_cheap() {
        let tree = conifer(8.0, 4);
        let broad = broadleaf(6.0, 6);
        let grass = grass_tuft(12, 0.15, 0.4);
        let rice = rice_clump(10, 0.12, 0.8);
        check(&tree, 8.0);
        check(&broad, 6.0);
        check(&grass, 0.4);
        check(&rice, 0.8);
        // Instancing budget: a tree under 400 triangles, a tuft under 100.
        assert!(
            tree.mesh.indices.len() / 3 < 400,
            "{}",
            tree.mesh.indices.len() / 3
        );
        assert!(broad.mesh.indices.len() / 3 < 400);
        // Ten triangles a blade (three arched segments, both faces).
        assert!(grass.mesh.indices.len() / 3 <= 12 * 10);
        assert_eq!(palette_texture(&tree.palette).rgba8.len(), 16);
    }

    #[test]
    fn solid_meshes_wind_outwards_and_blades_show_both_faces() {
        // Outward winding: the triangle normal of every canopy triangle points away from the axis.
        let tree = conifer(8.0, 3);
        let m = &tree.mesh;
        let mut outward = 0;
        for t in m.indices.chunks(3) {
            let p: Vec<engine_sdk::Vec3> = t
                .iter()
                .map(|&i| engine_sdk::Vec3::from(m.vertices[i as usize].position))
                .collect();
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            let centre = (p[0] + p[1] + p[2]) / 3.0;
            if n.dot(engine_sdk::Vec3::new(centre.x, 0.0, centre.z)) > 0.0 {
                outward += 1;
            }
        }
        assert!(outward * 10 >= m.indices.len() / 3 * 9, "{outward} outward");
        // A blade: as many triangles face +z as face -z.
        let g = grass_tuft(1, 0.0, 0.5).mesh;
        let facing: Vec<f32> = g
            .indices
            .chunks(3)
            .map(|t| {
                let p: Vec<engine_sdk::Vec3> = t
                    .iter()
                    .map(|&i| engine_sdk::Vec3::from(g.vertices[i as usize].position))
                    .collect();
                (p[1] - p[0]).cross(p[2] - p[0]).z
            })
            .collect();
        assert!(facing.iter().any(|z| *z > 0.0) && facing.iter().any(|z| *z < 0.0));
    }

    #[test]
    fn wildflowers_are_cheap_well_formed_and_coloured_by_their_own_palette() {
        let f = wildflowers(6, 0.25, 0.35, [240, 240, 235], [230, 190, 40]);
        check(&f, 0.35);
        assert!(
            f.mesh.indices.len() / 3 <= 6 * 48,
            "{}",
            f.mesh.indices.len() / 3
        );
        assert_eq!(f.palette[2], [240, 240, 235, 255]);
        // Heads are cups that nod: both sides are drawn, and no head lies flat or stands on edge.
        let petal_u = u_of(2.0);
        let heads: Vec<_> = f
            .mesh
            .vertices
            .iter()
            .filter(|v| (v.uv[0] - petal_u).abs() < 1e-6)
            .collect();
        assert!(heads.len() >= 6 * 2 * 13, "{}", heads.len());
        let up = heads.iter().filter(|v| v.normal[1] > 0.0).count();
        assert!(up > 0 && up < heads.len(), "both faces");
        // The 13 vertices of a face: its centre normal is the head's axis.
        let tilts: Vec<f32> = heads
            .chunks(13)
            .step_by(2)
            .map(|c| c[0].normal[1].abs())
            .collect();
        assert!(
            tilts.iter().all(|t| (0.35..=0.995).contains(t)),
            "{tilts:?}"
        );
        assert!(
            tilts.iter().any(|t| *t < 0.9),
            "some heads are clearly tilted: {tilts:?}"
        );
        assert_eq!(
            f,
            wildflowers(6, 0.25, 0.35, [240, 240, 235], [230, 190, 40])
        );
        assert_ne!(
            f.mesh,
            wildflowers(7, 0.25, 0.35, [240, 240, 235], [230, 190, 40]).mesh
        );
    }

    #[test]
    fn grass_is_olive_and_its_blades_vary_in_colour_height_and_width() {
        // Saturation (max - min over max) of every palette colour of the grass stays muted.
        let g = meadow_tuft(64, 0.45, 0.8, 1.0);
        for c in &g.palette[..3] {
            let (hi, lo) = (c[..3].iter().max().unwrap(), c[..3].iter().min().unwrap());
            assert!(f32::from(hi - lo) / f32::from(*hi) < 0.6, "{c:?}");
            assert!(c[0] >= 28 && c[0] > c[2], "olive: red not below blue {c:?}");
        }
        // Blades: tips (the vertices at the peak of each blade) differ in height and colour.
        let tips: Vec<(f32, f32)> = g
            .mesh
            .vertices
            .chunks(8)
            .map(|b| (b[6].position[1], b[6].uv[0]))
            .collect();
        let var = |f: &dyn Fn(&(f32, f32)) -> f32| {
            let m = tips.iter().map(f).sum::<f32>() / tips.len() as f32;
            tips.iter().map(|t| (f(t) - m).powi(2)).sum::<f32>() / tips.len() as f32
        };
        assert!(var(&|t| t.0).sqrt() > 0.06, "heights vary");
        assert!(var(&|t| t.1).sqrt() > 0.03, "tip colours vary");
        let widths: Vec<f32> = g
            .mesh
            .vertices
            .chunks(8)
            .map(|b| {
                (b[1].position[0] - b[0].position[0]).abs()
                    + (b[1].position[2] - b[0].position[2]).abs()
            })
            .collect();
        let (lo, hi) = widths
            .iter()
            .fold((f32::MAX, 0.0f32), |a, w| (a.0.min(*w), a.1.max(*w)));
        assert!(hi > 1.6 * lo, "widths {lo}..{hi}");
        // Same triangle count as before the variation (budget): ten a blade.
        assert_eq!(g.mesh.indices.len() / 3, 64 * 10);
    }
}
