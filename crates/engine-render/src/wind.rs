//! Wind sway of foliage (v1.30, ADR-0143): a vertex displacement of leaf, needle and vine
//! materials whose `PbrMaterialDesc::sway` is above 0, driven by `PostSettings::wind`. The maths is
//! `wind.wgsl` (embedded verbatim in the lit shader); these are its CPU twins. Wind is off when
//! `PostSettings::wind` is `None` (the default) or a material's sway is 0, and then no vertex moves.

/// Seconds after which the gust pattern repeats: every wave has a whole number of periods in it,
/// so the phase can be wrapped on the CPU and the shader never takes the sine of a large number.
pub const WIND_PERIOD_S: f32 = 60.0;

/// Horizontal direction the wind blows towards (unit length, `[x, y, z]` with y 0).
pub const WIND_DIR: [f32; 3] = [0.8, 0.0, 0.6];

/// Wind of one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindSettings {
    /// Scene time in seconds (any value; the pattern repeats every [`WIND_PERIOD_S`]).
    pub time_s: f32,
}

impl WindSettings {
    /// Whether the time is finite.
    #[must_use]
    pub fn validate(&self) -> bool {
        self.time_s.is_finite()
    }

    /// The value the frame uniform carries: 0 for no wind, else `1 + phase` where the phase is the
    /// time as an angle in `[0, 2 pi)` over one period.
    #[must_use]
    pub fn uniform_value(wind: Option<&Self>) -> f32 {
        wind.map_or(0.0, |w| {
            1.0 + w.time_s.rem_euclid(WIND_PERIOD_S) / WIND_PERIOD_S * std::f32::consts::TAU
        })
    }
}

/// CPU twin of `wind_weight` in `wind.wgsl`: how much of a tree's sway a vertex `y` metres above
/// the tree's foot takes (0 at the foot, 1 from 12.5 m, quadratic so the trunk stays put).
#[must_use]
pub fn wind_weight(y: f32) -> f32 {
    let w = (y * 0.08).clamp(0.0, 1.0);
    w * w
}

/// CPU twin of `wind_weight_low` in `wind.wgsl` (v1.31, ADR-0144): the weight of ground cover, a
/// material whose sway is negative: 0 at the foot, 1 from a third of a metre, quadratic.
#[must_use]
pub fn wind_weight_low(y: f32) -> f32 {
    let w = (y * 3.0).clamp(0.0, 1.0);
    w * w
}

/// CPU twin of `wind_offset` in `wind.wgsl`: the displacement in metres of a vertex at `pos`
/// (the mesh's own coordinates) with a per-object `phase`, at the time angle `ph` (see
/// [`WindSettings::uniform_value`]), for sway amplitude `amp` metres and weight `weight`.
#[must_use]
pub fn wind_offset(pos: [f32; 3], phase: f32, ph: f32, amp: f32, weight: f32) -> [f32; 3] {
    let a = 10.0 * ph + phase + pos[1] * 0.35;
    let b = 17.0 * ph + phase * 1.7 + pos[0] * 0.5;
    // A lean downwind plus two waves, so a gust bends the crown and the leaves flutter on it.
    let s = (a.sin() * 0.65 + b.sin() * 0.35 + 0.35) * amp * weight;
    [WIND_DIR[0] * s, 0.0, WIND_DIR[2] * s]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_is_zero_and_the_pattern_repeats_every_period() {
        assert_eq!(WindSettings::uniform_value(None), 0.0);
        let at = |t: f32| WindSettings::uniform_value(Some(&WindSettings { time_s: t }));
        assert!((at(0.0) - 1.0).abs() < 1e-6);
        assert!((at(15.0) - (1.0 + std::f32::consts::FRAC_PI_2)).abs() < 1e-5);
        assert!((at(75.0) - at(15.0)).abs() < 1e-5, "wraps at the period");
        // Whole waves per period: the offsets of t and t + period agree.
        let p = [3.0, 7.0, -2.0];
        let (u, v) = (at(12.3) - 1.0, at(12.3 + WIND_PERIOD_S) - 1.0);
        let (a, b) = (
            wind_offset(p, 1.1, u, 0.3, 1.0),
            wind_offset(p, 1.1, v, 0.3, 1.0),
        );
        assert!((a[0] - b[0]).abs() < 1e-5 && (a[2] - b[2]).abs() < 1e-5);
    }

    #[test]
    fn sway_is_horizontal_bounded_and_weighted_by_height() {
        let amp = 0.4;
        let mut worst = 0.0_f32;
        for k in 0..400 {
            let ph = k as f32 * 0.0157;
            let o = wind_offset([1.0, 9.0, 2.0], 0.7, ph, amp, 1.0);
            assert_eq!(o[1], 0.0);
            worst = worst.max((o[0] * o[0] + o[2] * o[2]).sqrt());
        }
        assert!(
            worst <= 1.35 * amp + 1e-5 && worst > 0.5 * amp,
            "worst {worst}"
        );
        assert_eq!(wind_weight_low(0.0), 0.0);
        assert!(wind_weight_low(0.1) < 0.12 && (wind_weight_low(0.5) - 1.0).abs() < 1e-6);
        assert_eq!(wind_weight(0.0), 0.0);
        assert!(wind_weight(3.0) < 0.1 && (wind_weight(20.0) - 1.0).abs() < 1e-6);
        assert_eq!(wind_offset([0.0; 3], 0.0, 1.0, 0.4, 0.0), [0.0; 3]);
        assert!((WIND_DIR[0] * WIND_DIR[0] + WIND_DIR[2] * WIND_DIR[2] - 1.0).abs() < 1e-6);
    }
}
