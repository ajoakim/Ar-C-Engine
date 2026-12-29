//! Real trees (v1.18, ADR-0112): recursive, tapered, curving branches with bark UVs, and foliage
//! as hundreds of leaf cards, for deciduous kinds; whorls of drooping boughs for conifers. Two
//! meshes per tree, `bark` and `leaves`, so each takes its own material (bark relief, leaf
//! relief). Origin at the foot, +Y up, metres. Deterministic for a seed.
//!
//! The lit path has no alpha cut-out, so a leaf is a diamond of real geometry (the silhouette is
//! the leaf) and the foliage normals bend outwards so the crown shades as one soft mass.

use std::f32::consts::TAU;

use engine_sdk::{Vec3, VertexPosNormalUv};

use super::hash01;

/// The brightness band of a card is chosen in `0..GRADE_SPAN` of the graded leaf texture, so the
/// 0.24 window of a card stays inside the texture (`texgen::graded_v` over the whole height).
const GRADE_SPAN: f32 = 0.76;
use crate::import::ImportedMesh;

/// The species.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeKind {
    /// A broad oak: thick limbs, a wide irregular crown.
    Oak,
    /// A round-crowned lime or beech.
    Round,
    /// A narrow poplar.
    Poplar,
    /// A fir: whorled boughs of needles.
    Fir,
    /// A tall narrow spruce.
    Spruce,
    /// A cypress: a dense dark column of needles, narrower than a poplar (v1.30).
    Cypress,
    /// An elm: a vase of a crown, narrow at the trunk and wide at the top (v1.30).
    Elm,
}

/// A tree as two meshes.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeMeshes {
    /// Trunk and branches.
    pub bark: ImportedMesh,
    /// Leaves or needles.
    pub leaves: ImportedMesh,
    /// Height of the tree.
    pub height: f32,
}

#[derive(Default)]
struct Raw {
    v: Vec<VertexPosNormalUv>,
    i: Vec<u32>,
}

impl Raw {
    fn finish(self) -> ImportedMesh {
        ImportedMesh {
            vertices: self.v,
            indices: self.i,
            material: None,
            tangents: None,
        }
    }
}

struct Gen {
    kind: TreeKind,
    seed: u32,
    n: u32,
    bark: Raw,
    leaves: Raw,
    centre: Vec3,
    crown_r: f32,
    sides: u32,
    leaf_size: f32,
    leaf_count: u32,
    max_y: f32,
}

fn basis(d: Vec3) -> (Vec3, Vec3) {
    let helper = if d.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let a = d.cross(helper).normalize();
    let b = d.cross(a).normalize();
    // a x b = -d in this construction: swap so that a x b = d.
    (b, a)
}

impl Gen {
    fn rnd(&mut self) -> f32 {
        self.n += 1;
        hash01(self.seed, self.n)
    }

    fn rvec(&mut self) -> Vec3 {
        Vec3::new(self.rnd() - 0.5, self.rnd() - 0.5, self.rnd() - 0.5) * 2.0
    }

    /// A ring of the bark at `p`, axis `d`, radius `r`, with texture row `vrow`.
    fn ring(&mut self, p: Vec3, d: Vec3, r: f32, vrow: f32) -> u32 {
        let (a, b) = basis(d);
        let base = self.bark.v.len() as u32;
        let sides = self.sides;
        for k in 0..=sides {
            let ang = TAU * k as f32 / sides as f32;
            let out = a * ang.cos() + b * ang.sin();
            self.bark.v.push(VertexPosNormalUv {
                position: (p + out * r).to_array(),
                normal: out.to_array(),
                uv: [k as f32 / sides as f32 * (r * TAU / 1.2).max(0.25), vrow],
            });
        }
        base
    }

    fn band(&mut self, lo: u32, hi: u32) {
        for k in 0..self.sides {
            let (a, b, c, d) = (lo + k, lo + k + 1, hi + k + 1, hi + k);
            self.bark.i.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    fn leaf_cluster(&mut self, c: Vec3, radius: f32) {
        for _ in 0..self.leaf_count {
            let off = loop {
                let o = self.rvec();
                if o.length_squared() <= 1.0 {
                    break o;
                }
            };
            let p = c + off * radius;
            let out = (p - self.centre).normalize_or_zero();
            // Cards lie roughly tangent to the crown (shingles), not edge-on spikes.
            let along = self.rvec();
            let along = (along - out * along.dot(out) * 0.7).normalize_or_zero();
            let across = along
                .cross(self.rvec().normalize_or_zero())
                .normalize_or_zero();
            let s = self.leaf_size * (0.7 + 0.8 * self.rnd());
            let n_plane = along.cross(across).normalize_or_zero();
            let n_plane = if n_plane.dot(out) < 0.0 {
                -n_plane
            } else {
                n_plane
            };
            let nrm = (n_plane * 0.45 + out * 0.9 + Vec3::Y * 0.15).normalize();
            // Depth in the crown picks the brightness band of the graded leaf texture: dark in
            // the middle and underneath, light at the rim and on top (self-shadowing in the card).
            let depth = (p - self.centre).length() / self.crown_r.max(0.5);
            let top = (p.y - self.centre.y) / self.crown_r.max(0.5);
            let (u0, jitter) = (self.rnd(), self.rnd());
            let v0 = GRADE_SPAN
                * (0.1 + 0.7 * depth + 0.2 * top + 0.25 * (jitter - 0.5)).clamp(0.0, 1.0);
            let corners = [
                (p - along * s, [0.0, 0.5]),
                (p + across * s * 0.64, [0.5, 0.0]),
                (p + along * s, [1.0, 0.5]),
                (p - across * s * 0.64, [0.5, 1.0]),
            ];
            let base = self.leaves.v.len() as u32;
            for (q, uv) in corners {
                self.leaves.v.push(VertexPosNormalUv {
                    position: q.to_array(),
                    normal: nrm.to_array(),
                    uv: [u0 + uv[0] * 0.24, v0 + uv[1] * 0.24],
                });
            }
            // Both faces: the lit path culls back faces.
            self.leaves
                .i
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            let back = self.leaves.v.len() as u32;
            for (q, uv) in corners {
                self.leaves.v.push(VertexPosNormalUv {
                    position: q.to_array(),
                    normal: nrm.to_array(),
                    uv: [u0 + uv[0] * 0.24, v0 + uv[1] * 0.24],
                });
            }
            self.leaves
                .i
                .extend_from_slice(&[back, back + 2, back + 1, back, back + 3, back + 2]);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn grow(&mut self, p: Vec3, dir: Vec3, len: f32, r: f32, depth: u32, vrow: f32) {
        let segs = 3;
        let (mut pos, mut d, mut row) = (p, dir, vrow);
        let mut prev = self.ring(pos, d, r, row);
        let up_bias = match self.kind {
            TreeKind::Poplar => 0.5,
            TreeKind::Elm => 0.45,
            TreeKind::Oak => 0.12,
            _ => 0.2,
        };
        for s in 0..segs {
            let jitter = self.rvec() * if depth >= 3 { 0.12 } else { 0.3 };
            d = (d + jitter + Vec3::Y * up_bias * 0.3).normalize();
            let step = len / segs as f32;
            pos += d * step;
            row += step / 1.2;
            let rr = r * (1.0 - 0.4 * (s + 1) as f32 / segs as f32);
            let next = self.ring(pos, d, rr, row);
            self.band(prev, next);
            prev = next;
            self.max_y = self.max_y.max(pos.y);
            // Side limbs from the joints.
            if depth > 0 && s >= 1 && self.rnd() < 0.7 {
                let axis = self.rvec().normalize_or_zero();
                let spread = 0.7 + 0.5 * self.rnd();
                let nd = (d * spread.cos()
                    + axis.cross(d).normalize_or_zero() * spread.sin()
                    + Vec3::Y * 0.2)
                    .normalize();
                self.grow(pos, nd, len * 0.6, rr * 0.55, depth - 1, row);
            }
        }
        let rend = r * 0.6;
        if depth == 0 {
            // A twig and a cluster of leaves at its tip.
            self.leaf_cluster(pos + d * 0.2, self.crown_r * 0.13);
            return;
        }
        let n = if depth >= 3 {
            2
        } else {
            2 + (self.rnd() * 1.6) as u32
        };
        for k in 0..n {
            let axis = self.rvec().normalize_or_zero();
            let spread = 0.45 + 0.5 * self.rnd() + 0.1 * k as f32;
            let nd = (d * spread.cos()
                + axis.cross(d).normalize_or_zero() * spread.sin()
                + Vec3::Y * (up_bias * 0.5))
                .normalize();
            self.grow(pos, nd, len * 0.72, rend * 0.8, depth - 1, row);
        }
    }

    /// A conifer: a straight trunk and whorls of boughs that droop and shorten upwards.
    fn conifer(&mut self, height: f32, base_r: f32, whorl: f32, boughs: u32, width: f32) {
        let sides = self.sides;
        let mut prev = self.ring(Vec3::ZERO, Vec3::Y, base_r * 1.25, 0.0);
        let top = height * 0.97;
        self.max_y = height;
        let steps = 8;
        for s in 1..=steps {
            let y = top * s as f32 / steps as f32;
            let r = base_r * (1.15 - 1.1 * y / top).max(0.04);
            let next = self.ring(Vec3::new(0.0, y, 0.0), Vec3::Y, r, y / 1.2);
            self.band(prev, next);
            prev = next;
        }
        let _ = sides;
        let mut y = height * 0.16;
        let mut w = 0;
        while y < height * 0.96 {
            let t = (y - height * 0.16) / (height * 0.8);
            let reach = width * (1.0 - t).powf(0.85) + 0.15;
            for b in 0..boughs {
                let ang = TAU
                    * (b as f32 + 0.5 * (w % 2) as f32 + 0.25 * w as f32 + 0.7 * self.rnd())
                    / boughs as f32;
                let droop = 0.2 + 0.2 * (1.0 - t) + 0.2 * self.rnd();
                let rr = 0.8 + 0.4 * self.rnd();
                let yy = y + 0.25 * whorl * (self.rnd() - 0.5);
                self.bough(yy, ang, reach * rr, droop, width * 0.34 * (1.0 - t * 0.5));
            }
            y += whorl * (0.85 + 0.3 * t);
            w += 1;
        }
        // The leader.
        self.bough(top, 0.0, 0.0, 0.0, 0.0);
    }

    /// One bough: a bark twig and a fan of needles (a strip of quads, both faces).
    fn bough(&mut self, y: f32, ang: f32, reach: f32, droop: f32, wid: f32) {
        let (s, c) = ang.sin_cos();
        let dir = Vec3::new(c, 0.0, s);
        let side = Vec3::new(-s, 0.0, c);
        if reach < 0.05 {
            // The leader: a small cone of needles.
            let tip = Vec3::new(0.0, y + 1.1, 0.0);
            for k in 0..5u32 {
                let a = TAU * k as f32 / 5.0;
                let (sa, ca) = a.sin_cos();
                self.fan_quad(
                    Vec3::new(0.0, y - 0.2, 0.0),
                    tip,
                    Vec3::new(ca * 0.35, y - 0.2, sa * 0.35),
                    Vec3::new(ca * 0.35, y - 0.2, sa * 0.35) * 0.0
                        + Vec3::new(-sa * 0.35, y - 0.2, ca * 0.35),
                );
            }
            return;
        }
        let p0 = Vec3::new(0.0, y, 0.0);
        let segs = 3;
        let mut prev_c = p0;
        let mut prev_w = 0.04;
        for k in 1..=segs {
            let t = k as f32 / segs as f32;
            let cpt = p0 + dir * (reach * t) - Vec3::Y * (reach * droop * t * t);
            let w = wid * (1.0 - t * t) + 0.03;
            // A strip: left and right edge points, offset a little up and down for body.
            let (l0, r0) = (prev_c - side * prev_w, prev_c + side * prev_w);
            let (l1, r1) = (cpt - side * w, cpt + side * w);
            let sag = Vec3::Y * 0.06;
            self.fan_quad(l0, r0, r1, l1);
            self.fan_quad(
                l0 - sag * 3.0 - Vec3::Y * 0.12,
                r0 - sag * 3.0 - Vec3::Y * 0.12,
                r1 - sag * 5.0 - Vec3::Y * 0.14,
                l1 - sag * 5.0 - Vec3::Y * 0.14,
            );
            prev_c = cpt;
            prev_w = w;
        }
        // The twig.
        let tip = p0 + dir * reach - Vec3::Y * (reach * droop);
        self.bark_twig(p0, tip, 0.035);
    }

    fn bark_twig(&mut self, a: Vec3, b: Vec3, r: f32) {
        let d = (b - a).normalize_or_zero();
        let base = self.ring(a, d, r, 0.0);
        let hi = self.ring(b, d, r * 0.4, (b - a).length() / 1.2);
        self.band(base, hi);
    }

    /// A needle quad `a b c d` with both faces and normals bent outwards and upwards.
    fn fan_quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3) {
        let n_plane = (b - a).cross(d - a).normalize_or_zero();
        let n_plane = if n_plane.y < 0.0 { -n_plane } else { n_plane };
        let out = Vec3::new((a.x + c.x) * 0.5, 0.0, (a.z + c.z) * 0.5).normalize_or_zero();
        let nrm = (n_plane * 0.6 + out * 0.6 + Vec3::Y * 0.3).normalize();
        // Brightness band of the graded needle texture: the tips of the boughs and the upper
        // tiers are light, the inside and the lower tiers dark.
        let mid = (a + b + c + d) * 0.25;
        let reach = (mid.x.hypot(mid.z) / 3.0).min(1.0);
        let up = (mid.y / self.max_y.max(1.0)).clamp(0.0, 1.0);
        let (u0, jitter) = (self.rnd(), self.rnd());
        let v0 =
            GRADE_SPAN * (0.1 + 0.55 * reach + 0.3 * up + 0.25 * (jitter - 0.5)).clamp(0.0, 1.0);
        let uv = [[0.0, 0.0], [0.24, 0.0], [0.24, 0.24], [0.0, 0.24]];
        for flip in [false, true] {
            let base = self.leaves.v.len() as u32;
            for (q, uv) in [a, b, c, d].into_iter().zip(uv) {
                self.leaves.v.push(VertexPosNormalUv {
                    position: q.to_array(),
                    normal: nrm.to_array(),
                    uv: [u0 + uv[0], v0 + uv[1]],
                });
            }
            // Winding either way up so the outer face is seen from above and below.
            let up_facing = (b - a).cross(d - a).y >= 0.0;
            let order: [u32; 6] = if up_facing != flip {
                [0, 1, 2, 0, 2, 3]
            } else {
                [0, 2, 1, 0, 3, 2]
            };
            self.leaves.i.extend(order.iter().map(|k| base + k));
        }
    }
}

/// A tree of `kind` for `seed`.
#[must_use]
pub fn tree(kind: TreeKind, seed: u32) -> TreeMeshes {
    let mut g = Gen {
        kind,
        seed: seed
            .wrapping_mul(2_654_435_761)
            .wrapping_add(kind as u32 * 97),
        n: 0,
        bark: Raw::default(),
        leaves: Raw::default(),
        centre: Vec3::ZERO,
        crown_r: 4.0,
        sides: 7,
        // Smaller, more numerous, rounder leaves: a crown of 22 cards per twig tip at 0.42 m reads
        // as foliage, not as cut paper (the same leaf area as 16 at 0.5).
        leaf_size: 0.42,
        leaf_count: 22,
        max_y: 0.0,
    };
    let h = |g: &mut Gen, a: f32, b: f32| a + (b - a) * g.rnd();
    match kind {
        TreeKind::Oak => {
            g.crown_r = h(&mut g, 4.4, 5.4);
            g.centre = Vec3::new(0.0, 7.0, 0.0);
            let l = h(&mut g, 2.6, 3.4);
            g.grow(Vec3::ZERO, Vec3::Y, l, 0.34, 4, 0.0);
        }
        TreeKind::Round => {
            g.crown_r = h(&mut g, 3.8, 4.6);
            g.centre = Vec3::new(0.0, 6.0, 0.0);
            g.leaf_size = 0.38;
            let l = h(&mut g, 2.4, 3.0);
            g.grow(Vec3::ZERO, Vec3::Y, l, 0.26, 4, 0.0);
        }
        TreeKind::Poplar => {
            g.crown_r = 2.2;
            g.centre = Vec3::new(0.0, 8.0, 0.0);
            g.leaf_size = 0.34;
            g.grow(Vec3::ZERO, Vec3::Y, 4.2, 0.2, 3, 0.0);
        }
        TreeKind::Elm => {
            g.crown_r = h(&mut g, 4.2, 5.0);
            g.centre = Vec3::new(0.0, 8.0, 0.0);
            g.leaf_size = 0.36;
            let l = h(&mut g, 3.0, 3.6);
            g.grow(Vec3::ZERO, Vec3::Y, l, 0.28, 4, 0.0);
        }
        TreeKind::Cypress => {
            let height = h(&mut g, 9.0, 12.0);
            g.conifer(height, 0.2, 0.5, 6, 0.95);
        }
        TreeKind::Fir => {
            let height = h(&mut g, 10.0, 13.0);
            g.conifer(height, 0.26, 0.95, 7, 3.0);
        }
        TreeKind::Spruce => {
            let height = h(&mut g, 14.0, 18.0);
            g.conifer(height, 0.28, 0.85, 7, 2.3);
        }
    }
    let height = g.max_y.max(1.0)
        + if matches!(kind, TreeKind::Fir | TreeKind::Spruce | TreeKind::Cypress) {
            1.0
        } else {
            g.crown_r * 0.2
        };
    TreeMeshes {
        bark: g.bark.finish(),
        leaves: g.leaves.finish(),
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_species_makes_a_real_tree_with_branches_and_many_leaves() {
        for kind in [
            TreeKind::Oak,
            TreeKind::Round,
            TreeKind::Poplar,
            TreeKind::Fir,
            TreeKind::Spruce,
            TreeKind::Cypress,
            TreeKind::Elm,
        ] {
            let t = tree(kind, 3);
            let (b, l) = (t.bark.indices.len() / 3, t.leaves.indices.len() / 3);
            println!("{kind:?}: {b} bark + {l} leaf triangles, {:.1} m", t.height);
            assert!(b > 150 && l > 300 && b + l < 60_000, "{kind:?}: {b} {l}");
            assert!(t.height > 5.0 && t.height < 22.0, "{kind:?}: {}", t.height);
            for m in [&t.bark, &t.leaves] {
                assert!(m.indices.iter().all(|i| (*i as usize) < m.vertices.len()));
                assert!(m.vertices.iter().all(|v| Vec3::from(v.position).is_finite()
                    && (Vec3::from(v.normal).length() - 1.0).abs() < 1e-3));
            }
        }
    }

    #[test]
    fn seeds_make_different_trees_and_the_same_seed_the_same_tree() {
        assert_eq!(tree(TreeKind::Oak, 1), tree(TreeKind::Oak, 1));
        assert_ne!(tree(TreeKind::Oak, 1), tree(TreeKind::Oak, 2));
    }

    #[test]
    fn a_crown_is_not_a_ball_on_a_stick_its_foliage_reaches_the_trunk_and_spreads_wide() {
        let t = tree(TreeKind::Oak, 5);
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for v in &t.leaves.vertices {
            lo = lo.min(Vec3::from(v.position));
            hi = hi.max(Vec3::from(v.position));
        }
        assert!(hi.x - lo.x > 5.0 && hi.z - lo.z > 5.0, "{lo:?} {hi:?}");
        assert!(lo.y < t.height * 0.55, "foliage starts low: {}", lo.y);
    }
}
