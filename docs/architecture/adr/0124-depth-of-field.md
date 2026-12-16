# ADR-0124: Depth of field as a gather pass after the temporal resolve

Status: accepted (Phase 116)

## Context

ADR-0115 and ADR-0119 left depth of field out because the finishing chain had no depth. The depth buffer is available to the frame graph (the fog, contact shadows and the sky read it), and the finishing passes run on the LDR frame.

## Decision

`PostSettings::dof: Option<DepthOfField>` (`focus_m`, `radius_px` up to 12) adds the pass `dof` between `taa` and `grade` (new LDR target `ldr-c` when a grade follows). Each pixel's circle of confusion is `|1 - F / z|` times the radius, at most the radius (reversed-Z infinite far: `z = z_near / depth`, so the sky is fully blurred). A pixel gathers 24 taps of a Vogel disc scaled by its own circle; a tap counts by `clamp(coc_tap - distance + 1, 0, 1)`, so a sharp nearer object does not smear into a blurred pixel behind it. The CPU twin is `DepthOfField::apply_image`; the disc is a constant table in both; the tap positions are rounded the same way. Parity: `finish_gpu::depth_of_field_matches_its_reference_and_keeps_the_focus_sharp` (worst difference 0.62 of 255 on the Intel Arc B580 and 0.74 on WARP, tolerance 3), row `depth_of_field` in `CORE_KERNEL_PARITY`. The village shots focus on their target distance with 2 px at 720 lines (`--dof`).

## Consequences

The blur is a gather in display colour after tone mapping, so a bright point does not grow into a bokeh disc and the blur is not energy conserving at HDR highlights. Foreground blur does not spread over what is behind it (a gather limitation). The disc has 24 taps, so at 12 px there is visible sampling noise. The depth of an upscaled frame is read nearest.
