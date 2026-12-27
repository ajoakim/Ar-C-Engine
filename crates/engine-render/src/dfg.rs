//! The directional albedo of the specular lobe of the lab and the lit shader (ADR-0155, ADR-0156): how much of the light a GGX
//! microfacet surface with the height-correlated Smith visibility reflects, split for Schlick's
//! Fresnel into `A` (the part scaled by `F0`) and `B` (the part added regardless of `F0`), so
//! `albedo = F0 * A + B`. The ambient specular term uses it directly and the multiple-scattering
//! compensation of the direct and ambient terms divides by `A + B`.
//!
//! The two functions are degree 5 x 5 least-squares fits, in `u = 2 sqrt(n.v) - 1` and
//! `w = 2 roughness - 1`, to 40 x 40 importance-sampled integrals (20000 Hammersley samples each)
//! over `n.v` in `[0.02, 1]` and roughness in `[0.045, 1]`. Worst error 0.017, mean 0.002
//! (`fit_matches_a_numerical_integral` re-integrates a grid and bounds it). For a dielectric (`0.04 A + B`) the worst relative error is 13 percent, only at `n.v` below 0.1 at roughness 1 where the value is 0.005; the mean is 1.6 percent. Only `+ - * /` and
//! `sqrt`; `lab_pbr.wgsl` and `lit_textured.wgsl` carry the same expressions in the same order.

/// `(A, B)` at `n.v` and roughness.
#[must_use]
pub fn dfg(nv: f32, rough: f32) -> (f32, f32) {
    let x = 2.0 * nv.clamp(0.02, 1.0).sqrt() - 1.0;
    let y = 2.0 * rough.clamp(0.045, 1.0) - 1.0;
    (poly_a(x, y).clamp(0.0, 1.0), poly_b(x, y).clamp(0.0, 1.0))
}

#[allow(clippy::excessive_precision)] // generated: the same digits as `lab_pbr.wgsl`
fn poly_a(x: f32, y: f32) -> f32 {
    let p0 = (((((0.11165209) * y + (-0.00101844)) * y + (-0.20001242)) * y + (-0.08528244)) * y
        + (0.00636094))
        * y
        + (0.75801593);
    let p1 = (((((-0.01814501) * y + (-0.50447130)) * y + (0.46708769)) * y + (0.50049162)) * y
        + (-0.97424513))
        * y
        + (0.13536073);
    let p2 = (((((-1.63364840) * y + (1.31790459)) * y + (1.85525668)) * y + (-1.68460393)) * y
        + (-0.03087825))
        * y
        + (0.24563244);
    let p3 = (((((1.30670798) * y + (0.36063334)) * y + (-2.32978606)) * y + (-0.14977640)) * y
        + (1.13180101))
        * y
        + (-0.21815225);
    let p4 = (((((1.91155875) * y + (-1.77841377)) * y + (-1.76715267)) * y + (1.85708177)) * y
        + (-0.06295714))
        * y
        + (-0.18371326);
    let p5 = (((((-1.66156805) * y + (0.80099130)) * y + (1.97853839)) * y + (-0.88476676)) * y
        + (-0.44315028))
        * y
        + (0.17754681);
    (((((p5) * x + p4) * x + p3) * x + p2) * x + p1) * x + p0
}

#[allow(clippy::excessive_precision)] // generated: the same digits as `lab_pbr.wgsl`
fn poly_b(x: f32, y: f32) -> f32 {
    let p0 = (((((0.05096435) * y + (-0.13586925)) * y + (0.03755658)) * y + (0.16028963)) * y
        + (-0.18551183))
        * y
        + (0.08216460);
    let p1 = (((((-0.50992000) * y + (0.49575156)) * y + (0.44571954)) * y + (-0.70466447)) * y
        + (0.39367729))
        * y
        + (-0.15846355);
    let p2 = (((((0.74913186) * y + (-0.02938212)) * y + (-1.28890121)) * y + (0.48453370)) * y
        + (0.15524940))
        * y
        + (-0.01011257);
    let p3 = (((((0.57710081) * y + (-1.00029922)) * y + (-0.00532527)) * y + (0.80473393)) * y
        + (-0.48586565))
        * y
        + (0.10514484);
    let p4 = (((((-1.56158292) * y + (0.50630820)) * y + (2.03436542)) * y + (-0.83407652)) * y
        + (-0.28011811))
        * y
        + (0.05748445);
    let p5 = (((((0.68926466) * y + (0.17664160)) * y + (-1.22584522)) * y + (0.07886302)) * y
        + (0.40783432))
        * y
        + (-0.07649176);
    (((((p5) * x + p4) * x + p3) * x + p2) * x + p1) * x + p0
}

#[cfg(test)]
mod tests {
    use super::dfg;

    /// `(A, B)` by importance sampling GGX half vectors (Hammersley points).
    fn integral(nv: f32, rough: f32) -> (f64, f64) {
        let (nv, a) = (f64::from(nv), f64::from(rough * rough));
        let n = 4096u32;
        let v = [(1.0 - nv * nv).sqrt(), 0.0, nv];
        let (mut sa, mut sb) = (0.0, 0.0);
        for i in 0..n {
            let u1 = (f64::from(i) + 0.5) / f64::from(n);
            let u2 = f64::from(i.reverse_bits()) / 4_294_967_296.0;
            let phi = std::f64::consts::TAU * u1;
            let ct = ((1.0 - u2) / (1.0 + (a * a - 1.0) * u2)).sqrt();
            let st = (1.0 - ct * ct).sqrt();
            let h = [st * phi.cos(), st * phi.sin(), ct];
            let vh = h[0] * v[0] + h[2] * v[2];
            let nl = 2.0 * vh * h[2] - v[2];
            if nl <= 0.0 || vh <= 0.0 {
                continue;
            }
            let a2 = a * a;
            let la = nv * (nl * nl * (1.0 - a2) + a2).sqrt();
            let lb = nl * (nv * nv * (1.0 - a2) + a2).sqrt();
            let w = 4.0 * 0.5 / (la + lb) * nl * vh / ct;
            let fc = (1.0 - vh).powi(5);
            sa += w * (1.0 - fc);
            sb += w * fc;
        }
        (sa / f64::from(n), sb / f64::from(n))
    }

    #[test]
    fn fit_matches_a_numerical_integral() {
        for nv in [0.05, 0.2, 0.5, 0.8, 1.0] {
            for rough in [0.05, 0.2, 0.4, 0.6, 0.8, 1.0] {
                let (a, b) = dfg(nv, rough);
                let (ta, tb) = integral(nv, rough);
                assert!(
                    (f64::from(a) - ta).abs() < 0.04 && (f64::from(b) - tb).abs() < 0.04,
                    "nv {nv} rough {rough}: fit ({a}, {b}) integral ({ta}, {tb})"
                );
                // A dielectric's albedo `0.04 A + B` is small: its absolute error must be too.
                let (d, td) = (0.04 * a + b, 0.04 * ta + tb);
                assert!(
                    (f64::from(d) - td).abs() < 0.02,
                    "nv {nv} rough {rough}: fit ({a}, {b}) integral ({ta}, {tb})"
                );
            }
        }
    }
}
