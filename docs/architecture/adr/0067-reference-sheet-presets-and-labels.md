# ADR-0067: Reference sheet, presets, labels and the live switcher

- Status: accepted (unstable)
- Date: 2026-12-12
- Requirement/Phase: SHT-01..04 / v1.10 Phase 53
- Related: ADR-0061, ADR-0062 (lab and GPU pass), ADR-0066

## Context

The goal sheet is nine real materials as spheres on black with a bright rim light, a dark side and small labels, on both renderers, switchable live.

## Decision

1. **Presets resolve into existing fields.** `Sheet::apply_preset(name)` overwrites `camera`, `lights`, `sky`, `ambient` and `exposure` (`studio`: the old default rig; `photo-rim`: key (0.85,-0.45,-0.25) intensity 4 warm, rim (-0.9,-0.1,0.42) intensity 14 white travelling towards the camera so it grazes the right limb, sky near black, distance 5, fill 0.76; `overcast`: one soft top light, bright sky). The sheet field `preset` is applied in `parse_sheet`, so both renderers, the params buffer and the WGSL are unchanged and parity is inherited. Precedence: flag (`--preset`, `lab.preset`) over sheet `preset` over explicit sheet fields.
2. **Labels are a composite on the finished image.** `lab_label::draw_labels` draws a built-in 5x7 font (about 45 glyphs, unknown characters are `?`) at integer scale `cell height / 120` into the lower part of each cell; `render_sheet` and `GpuSheet::run_blocking` both call it with the same lines (`label_lines`: name, and for `Source` credit and licence from the sidecar), so the text pixels are identical on both paths. `labels: Off | Name | Source`, default `Off`, so existing sheets and goldens are unchanged.
3. **`reference.sheet.ron`**: 3x3, 1200x1200, tiling 1, `photo-rim`, `Name`.
4. **Live.** `lab.preset` and `lab.labels` Vars (empty keeps the sheet's own), keys P and Enter (no new platform key code), start values from `--preset` and `--labels`; an unknown value is an error line and the last good image stays.
5. **Parity.** The reference sheet joins the GPU parity test and has a CPU golden (shared, platform independent); no per-OS GPU golden (none can be produced for Linux here). Measured: WARP bit-identical (max 1), Intel Arc max 29 levels on 92 of 1.44 million pixels (mean 0.006), always at one-pixel discontinuities (silhouette against black, sharp height steps; neighbours differ by 100+ levels) where a sub-sample resolves differently under hardware rounding. The scene therefore uses 32 levels and twice the pixel fraction, with the same mean bound; the other scenes keep 2 levels.

## Alternatives Considered

- Preset as new shader parameters: a WGSL and buffer change for nothing the existing fields cannot express.
- Labels in the shader: needs a font texture or buffer and a second place to keep identical.
- A `KeyCode::L`: a platform change for one key.

## Consequences

- A preset replaces explicit lights in the same sheet, which is surprising when both are given; the docs say so.
- Two-line (`Source`) labels overlap the lower edge of a sphere at `fill` 0.76 in some cells.
- The font has no lower case and no non-ASCII.

## Evidence

`tests/lab_reference.rs`, `tests/gpu_lab.rs` (`reference` parity and CPU golden), `tests/lab_live.rs` (`viewer_switches_preset_and_labels`), `docs/images/material-sheet-reference*.png`.

Update (ADR-0068): the 32-level bound was a tolerance over a real divergence; the cause was found and fixed and the reference scene is back to the common 2-level bound.
