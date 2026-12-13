# ADR-0068: Exact silhouette coverage and the GPU/CPU noise floor

- Status: accepted (unstable)
- Date: 2026-12-12
- Requirement/Phase: v1.10 Phase 54 (parity debt from Phase 53)
- Related: ADR-0061, ADR-0062, ADR-0067

## Context

Phase 53 loosened the reference-sheet GPU/CPU bound to 32 levels because the Intel Arc differed from the CPU twin by up to 29 levels on 92 of 1.44 million pixels. That hid a divergence. Findings:

1. **The CPU twin was itself unstable.** Moving the camera distance by one ulp changed 23 pixels of the 480 x 480 sheet by more than 2 levels, one by 124. So the GPU's different last bits (fused multiply-add, `inverseSqrt`-style normalize, division within 2.5 ulp) are no different from a one-ulp input change.
2. **Almost every outlier was a silhouette sample on the edge.** In a square cell the sample positions are symmetric and the sphere edge passes through some of them to within 1e-8 relative (for example (11.25, 59.75) against a radius of 60.8 px: 3696.625 against 3696.640). The float test `bq*bq - (d*d - 1) >= 0` flips on such a sample, which moves the pixel by a quarter of a bright rim-lit sample (up to 30 levels). Turning parallax off removed every non-silhouette outlier.
3. **The hit point at the edge was ill-conditioned.** `disc = bq^2 - (d^2 - 1)` cancels two numbers near 25, so near the edge `sqrt(disc)` and `n . v` carried absolute errors of about 1e-3, enough for a 14x rim light.
4. **A few interior pixels were parallax branch flips** (a march that grazes a height step to within an ulp takes the other branch): 1 pixel at 1200 x 1200 on the Arc (8 levels), and the CPU against its own 1-ulp perturbation changes 2 to 3 pixels by 8 to 57 levels, one of them the same pixel.

## Decision

- Coverage is an integer test. The ray `(X, Y, -1)` hits the unit sphere iff `(d^2 - 1)(X^2 + Y^2) <= 1`; with `X = Ix / (2 ss) / scale * half` for an integer `Ix` this is `Ix^2 + Iy^2 <= T`, `T = (2 ss scale / half)^2 / (d^2 - 1)`, computed once per cell in f64 (`lab::cell_cover`) and compared as `floor(T)`; the fraction and `1/T` give the discriminant `(T - S) / (T (X^2 + Y^2 + 1))` without cancellation. CPU and WGSL use the same words (three per cell in the params buffer from word 50), so both resolve every silhouette sample identically.
- The reference scene's bound goes back to the common one (2 levels, 0.02 percent over 1, mean 0.01). Measured now: WARP max 1 (also at 1200 x 1200), Arc max 1 at 480 x 480 and a single pixel at 8 levels at 1200 x 1200.
- The full-size sheet has its own test against the measured noise floor of the CPU against itself (floor: 3 pixels over 2 levels, max 57): at most 8 pixels over 2 levels, none over 64, mean 0.01. That is the only loosened bound; it is explained by (4), which no algorithm can remove (a threshold meets ulp-level noise somewhere in 1.44 million pixels times 16 steps times 4 samples) and only bit-identical arithmetic would, which WGSL cannot demand (`fma` may be `mad`, division is allowed 2.5 ulp).

## Consequences

- CPU goldens and the Windows GPU goldens were regenerated (silhouette pixels moved by a level at most). Linux goldens (lavapipe) were not regenerated on this machine; their bound (2 levels, 4 pixels) is expected to hold and must be confirmed by CI.
- Mesh slots keep the same coverage gate; Moller-Trumbore triangle edge tests are still float tests and can flip on an ulp (measured on the sample model: max 1).
