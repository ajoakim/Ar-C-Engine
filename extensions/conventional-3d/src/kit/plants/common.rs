//! Shared pieces of the plant builders: a seeded stream, the leaf card and the bloom cup.

use std::f32::consts::TAU;

use engine_sdk::Vec3;

use crate::kit::{MeshBuilder, Parts, RoundKind, Surface, hash01};
use crate::texgen::leaf_atlas::{cell_uv, leaf_cell, petal_cell};

/// A deterministic stream of numbers in `0..1`.
pub(super) struct Rng(u32, u32);

impl Rng {
    pub(super) fn new(seed: u32, salt: u32) -> Self {
        Self(
            seed.wrapping_mul(0x9E37_79B1) ^ salt.wrapping_mul(0x85EB_CA77),
            0,
        )
    }

    pub(super) fn f(&mut self) -> f32 {
        self.1 += 1;
        hash01(self.0, self.1)
    }

    /// A number in `lo..hi`.
    pub(super) fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f()
    }

    /// A leaf variant cell of the atlas.
    pub(super) fn leaf(&mut self) -> u32 {
        leaf_cell((self.f() * 192.0) as u32)
    }

    /// A unit vector, uniform on the sphere.
    pub(super) fn dir(&mut self) -> Vec3 {
        let (a, z) = (self.f() * TAU, self.f() * 2.0 - 1.0);
        let r = (1.0 - z * z).sqrt();
        Vec3::new(a.cos() * r, z, a.sin() * r)
    }
}

/// The leaves already laid on a wall. A new card takes a height for its centre such that no card
/// within 12 cm with nearly the same tilt (L1 difference under 0.05) has its plane within 3 mm of
/// the new plane, measured at both centres and halfway: two nearly parallel cards never share a
/// plane (z-fighting).
#[derive(Default)]
pub(super) struct Layers(Vec<[f32; 5]>);

impl Layers {
    /// The height of the centre of a card centred over `c` leaning by `tilt` (the normal is
    /// `(tx, ty, 1)`), inside `lo..hi`, or `None` when the stack there is full.
    pub(super) fn z(
        &mut self,
        rng: &mut Rng,
        c: [f32; 2],
        t: [f32; 2],
        (lo, hi): (f32, f32),
    ) -> Option<f32> {
        // Height of the plane `(cx, cy, z, tx, ty)` over `q`.
        let h = |p: &[f32; 5], q: [f32; 2]| p[2] - p[3] * (q[0] - p[0]) - p[4] * (q[1] - p[1]);
        for _ in 0..8 {
            let new = [c[0], c[1], rng.range(lo, hi), t[0], t[1]];
            let clash = self.0.iter().any(|p| {
                let near = (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) < 0.0144;
                let like = (p[3] - t[0]).abs() + (p[4] - t[1]).abs() < 0.05;
                near && like && {
                    let mid = [0.5 * (p[0] + c[0]), 0.5 * (p[1] + c[1])];
                    [c, [p[0], p[1]], mid]
                        .iter()
                        .any(|q| (h(p, *q) - h(&new, *q)).abs() < 0.003)
                }
            });
            if !clash {
                self.0.push(new);
                return Some(new[2]);
            }
        }
        None
    }
}

/// Cards of a volume (shrub, herb): a new card is refused when it would share a plane (within 4 mm
/// and 1.2 degrees) with a card centred within 8 cm.
#[derive(Default)]
pub(super) struct Planes(Vec<(Vec3, Vec3)>);

impl Planes {
    /// Whether a card centred on `c` facing `n` (unit) may be placed; remembers it if so.
    pub(super) fn clear(&mut self, c: Vec3, n: Vec3) -> bool {
        let clash = self.0.iter().any(|(pc, pn)| {
            pc.distance_squared(c) < 0.0064
                && pn.dot(n).abs() > 0.9998
                && pn.dot(c - *pc).abs() < 0.004
        });
        if !clash {
            self.0.push((c, n));
        }
        !clash
    }
}

/// A square card of side `size` standing on `base`, its tip along `along` (a unit vector at right
/// angles to `out`, the side that faces the viewer), showing atlas cell `cell` (leaf base at the
/// bottom middle of the cell). `shade` is the normal the lighting sees, `flip` mirrors the leaf.
pub(super) fn card(
    m: &mut MeshBuilder,
    (base, along, out): (Vec3, Vec3, Vec3),
    size: f32,
    cell: u32,
    flip: bool,
    shade: Vec3,
) {
    let across = along.cross(out).normalize_or_zero() * (0.5 * size);
    let [u0, v0, u1, v1] = cell_uv(cell);
    let (ul, ur) = if flip { (u1, u0) } else { (u0, u1) };
    let tip = along * size;
    m.quad_uv(
        [
            base - across,
            base + across,
            base + across + tip,
            base - across + tip,
        ],
        shade,
        [[ul, v1], [ur, v1], [ur, v0], [ul, v0]],
    );
}

/// A tube of `sides` 8 along `path`, declared for the audit as a stem.
pub(super) fn stem(p: &mut Parts, path: &[Vec3], r: f32) {
    p.on(Surface::Bark).tube(path, r, 8, 0.5);
    p.round(RoundKind::Stem, 8);
}

/// A cup-shaped bloom of petals of tint `tint` at `c` opening along `axis`: an inner ring of four
/// upright petals and an outer ring of `outer` spread ones (2 triangles each); `s` is the outer
/// petal card (at least 0.0275 m, the atlas texel-density floor for a petal).
pub(super) fn bloom(
    m: &mut MeshBuilder,
    (c, axis): (Vec3, Vec3),
    s: f32,
    tint: u32,
    outer: u32,
    rng: &mut Rng,
) {
    let s = s.max(0.0275 / 0.75);
    let side = axis
        .cross(if axis.y.abs() < 0.9 { Vec3::Y } else { Vec3::X })
        .normalize();
    let up = axis.cross(side);
    let spin = rng.f() * TAU;
    for (n, tilt, rad, size) in [(4u32, 0.25f32, 0.004f32, s * 0.75), (outer, 0.75, 0.008, s)] {
        for k in 0..n {
            let a =
                spin + TAU * (k as f32 + 0.3 * rng.f()) / n as f32 + if n == 4 { 0.4 } else { 0.0 };
            let radial = side * a.cos() + up * a.sin();
            let t = tilt + 0.15 * (rng.f() - 0.5);
            let along = axis * t.cos() + radial * t.sin();
            let out = radial * t.cos() - axis * t.sin();
            let cell = petal_cell(tint, (rng.f() * 8.0) as u32);
            card(
                m,
                (c + radial * rad, along, out),
                size,
                cell,
                rng.f() < 0.5,
                out,
            );
        }
    }
}

/// Clusters of potted plants along a frontage of `len` metres (R34): clusters of 1 to 3 pots 0.3 to
/// 0.5 m apart, 3 to 9 m between clusters. Returns the offsets along the frontage, never a row of
/// equal spacing.
#[must_use]
pub fn pot_positions(len: f32, seed: u32) -> Vec<f32> {
    let mut rng = Rng::new(seed, 0x907);
    let mut out = Vec::new();
    let mut x = rng.range(1.0, 3.0);
    while x < len - 0.3 {
        for _ in 0..1 + (rng.f() * 3.0) as u32 {
            out.push(x);
            x += rng.range(0.3, 0.5);
        }
        x += rng.range(3.0, 9.0);
    }
    out.retain(|x| *x < len - 0.2);
    out
}
