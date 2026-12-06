//! Weighted blended order-independent transparency (Phase 27, OIT-01, OIT-02): settings and the
//! CPU references of the accumulation and the resolve (no GPU types).
//!
//! Every transparent fragment adds `(rgb * a, a) * w` to an accumulation target and multiplies a
//! revealage target by `1 - a`; a fullscreen resolve then blends the average colour over the
//! opaque image by the coverage `1 - revealage`. The weight `w` falls with the view depth so
//! nearer fragments dominate (McGuire and Bavoil, "Weighted Blended Order-Independent
//! Transparency", JCGT 2013, equation 10). The result does not depend on the draw order, and
//! equals sorted `over` blending when every fragment has the same colour or depth.

use crate::error::RenderError;

/// Settings of the transparent pass.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OitSettings {
    /// Draw the transparent set with weighted blended OIT (default off: transparent draws are
    /// then drawn like opaque ones).
    pub enabled: bool,
}

impl OitSettings {
    /// Check every value is finite and in range (nothing to range-check yet).
    ///
    /// # Errors
    /// Never fails today; the method exists so callers validate like the other settings.
    pub fn validate(&self) -> Result<(), RenderError> {
        Ok(())
    }
}

/// One transparent fragment: non-premultiplied lit colour, coverage and view depth in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OitFragment {
    /// Lit colour (linear, scene-referred).
    pub color: [f32; 3],
    /// Coverage in `[0, 1]`.
    pub alpha: f32,
    /// Distance along the view axis.
    pub view_z: f32,
}

/// Depth scale of the weight: the distance where it starts to fall steeply.
pub const OIT_DEPTH_SCALE: f32 = 200.0;

/// The fragment weight (equation 10 of the paper) times the coverage.
pub fn oit_weight(view_z: f32, alpha: f32) -> f32 {
    let z = view_z / OIT_DEPTH_SCALE;
    let z2 = z * z;
    alpha * (0.03 / (1.0e-5 + z2 * z2)).clamp(1.0e-2, 3.0e3)
}

/// The accumulation (`rgb` premultiplied sum, `a` weight sum) and revealage targets of a set of
/// fragments.
pub fn oit_accumulate(frags: &[OitFragment]) -> ([f32; 4], f32) {
    let mut acc = [0.0_f32; 4];
    let mut reveal = 1.0_f32;
    for f in frags {
        let w = oit_weight(f.view_z, f.alpha);
        for (a, c) in acc.iter_mut().zip(f.color) {
            *a += c * w;
        }
        acc[3] += w;
        reveal *= 1.0 - f.alpha;
    }
    (acc, reveal)
}

/// The resolve: the average colour over `background` by the coverage.
pub fn oit_resolve(acc: [f32; 4], reveal: f32, background: [f32; 3]) -> [f32; 3] {
    let inv = 1.0 / acc[3].max(1.0e-5);
    let mut out = [0.0; 3];
    for k in 0..3 {
        out[k] = acc[k] * inv * (1.0 - reveal) + background[k] * reveal;
    }
    out
}

/// Blend `frags` over `background` with weighted blended OIT.
pub fn oit_composite(frags: &[OitFragment], background: [f32; 3]) -> [f32; 3] {
    let (acc, reveal) = oit_accumulate(frags);
    oit_resolve(acc, reveal, background)
}

/// Ground truth: `over` blending sorted back to front.
pub fn over_sorted(frags: &[OitFragment], background: [f32; 3]) -> [f32; 3] {
    let mut order: Vec<&OitFragment> = frags.iter().collect();
    order.sort_by(|a, b| b.view_z.total_cmp(&a.view_z));
    let mut c = background;
    for f in order {
        for (v, s) in c.iter_mut().zip(f.color) {
            *v = s * f.alpha + *v * (1.0 - f.alpha);
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frag(c: [f32; 3], a: f32, z: f32) -> OitFragment {
        OitFragment {
            color: c,
            alpha: a,
            view_z: z,
        }
    }

    fn close(a: [f32; 3], b: [f32; 3], tol: f32) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() <= tol)
    }

    #[test]
    fn one_fragment_is_exactly_over_blending() {
        let f = [frag([1.0, 0.2, 0.1], 0.4, 7.0)];
        assert!(close(
            oit_composite(&f, [0.1, 0.2, 0.3]),
            over_sorted(&f, [0.1, 0.2, 0.3]),
            1e-6
        ));
    }

    #[test]
    fn equal_colour_fragments_match_sorted_blending_whatever_their_depth() {
        let f = [
            frag([0.9, 0.3, 0.1], 0.5, 3.0),
            frag([0.9, 0.3, 0.1], 0.3, 9.0),
            frag([0.9, 0.3, 0.1], 0.6, 5.0),
        ];
        assert!(close(
            oit_composite(&f, [0.0, 0.2, 0.8]),
            over_sorted(&f, [0.0, 0.2, 0.8]),
            1e-5
        ));
    }

    #[test]
    fn the_result_does_not_depend_on_the_draw_order() {
        let f = [
            frag([1.0, 0.0, 0.0], 0.5, 4.0),
            frag([0.0, 1.0, 0.0], 0.5, 4.5),
            frag([0.0, 0.0, 1.0], 0.5, 5.0),
        ];
        let want = oit_composite(&f, [0.2; 3]);
        for p in [[0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
            let g = [f[p[0]], f[p[1]], f[p[2]]];
            assert!(close(oit_composite(&g, [0.2; 3]), want, 1e-6));
        }
    }

    #[test]
    fn near_fragments_dominate_far_ones_and_stay_close_to_the_sorted_result() {
        // Opaque-ish red in front of green, a long way apart in depth (relative to the scale).
        let f = [
            frag([1.0, 0.0, 0.0], 0.8, 60.0),
            frag([0.0, 1.0, 0.0], 0.8, 240.0),
        ];
        let blend = oit_composite(&f, [0.0; 3]);
        let sorted = over_sorted(&f, [0.0; 3]);
        assert!(blend[0] > blend[1], "{blend:?}");
        assert!(close(blend, sorted, 0.2), "{blend:?} {sorted:?}");
        // The weight is monotone: nearer is heavier, and coverage scales it.
        assert!(oit_weight(10.0, 0.5) > oit_weight(100.0, 0.5));
        assert!(oit_weight(10.0, 1.0) > oit_weight(10.0, 0.5));
    }

    #[test]
    fn nothing_drawn_leaves_the_background() {
        assert_eq!(oit_composite(&[], [0.3, 0.4, 0.5]), [0.3, 0.4, 0.5]);
    }
}
