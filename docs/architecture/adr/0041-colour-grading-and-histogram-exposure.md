# ADR-0041: Colour grading, tone-map operators and histogram auto-exposure

- Status: accepted
- Date: 2026-12-06
- Requirement/Phase: GRADE-01, GRADE-02 / Phase 27
- Related: ADR-0034, ADR-0035 (compute framework: CPU twin plus parity test and fallback)

## Context

The post chain has three tone maps and an average-luminance exposure that a bright sun or a dark corner dominates.

## Decision

**Operators.** `Tonemap::Filmic` (Hable) and `Tonemap::Neutral` (Khronos PBR Neutral) join the three existing ones; the old modes are unchanged, so the default frame is bit-identical.

**Grade (`PostSettings::grade`, inactive by default).** An optional `grade` pass after `composite` (which then writes an LDR intermediate) applies a 3D look-up table, sampled on the sRGB-encoded colour with trilinear filtering (`ColorLut::from_cube` reads Adobe `.cube` files, sizes 2 to 64; `lut_strength` mixes it with the input), and a vignette in linear light. With the grade inactive the pass does not exist and the frame is bit-identical.

**Histogram exposure (`AutoExposure::histogram`, off by default).** A compute pass builds a 64-bin histogram of log2 luminance over [-10, 6] from a sampling grid of up to 320 x 180 pixels (black below 1e-3 is skipped), a second kernel reduces it to the mean of the 10 to 90 percent window (needing at least 2 percent lit pixels), and a small fragment pass feeds that mean into the same adaptation as the grid meter. `engine_render::histogram_*` are the CPU twin; the GPU and CPU histograms agree bin for bin up to samples on a bin edge. Without compute (or with `ARC_GPU_CAPS=none`) the grid meter runs instead and the frame equals the grid-meter frame.

## Alternatives Considered

- A 1D or analytic grade only: no artist-authored looks.
- A full-resolution atomic histogram: the sampling grid is cheaper and stable.

## Consequences

- LUT files need the 3D `.cube` form; 1D LUTs are rejected.
- The histogram metres the HDR image before the bloom and glare, like the grid meter.

## Evidence

`finish_gpu.rs` (operators against the CPU functions, an inactive grade is bit-identical, identity and swapped LUT, vignette), `exposure_hist_gpu.rs` (GPU histogram against the CPU one, black image, fallback equals grid frame).
