# ADR-0139: Vegetation colour and cumulus depth

Status: accepted (v1.26)

## Context

After v1.25 the meadow was a lighter yellow-green than references 4, 6 and 8 and the fir forest a dark blue-grey mass. The needle albedo of the procedural conifer texture was 0.04 to 0.13 per channel (about 3 to 12 per cent linear after the sRGB decode: far darker than a sunlit fir), so no haze or tint could make it green. The noon cloud layer was a soft deck without depth.

## Decision

- Needles: `texgen::needles` base colours 0.07/0.17/0.07 to 0.2/0.38/0.13 (about twice as bright, same hue); tree tints are slightly more saturated; the meadow photograph's tint is [0.44, 0.97, 0.36] (less red and blue) and its tones run from lush [0.8, 1.0, 0.9] to dry [1.2, 0.94, 0.6].
- Aerial perspective strength was tried (6 to 4 times) and made no visible difference, so the setting is unchanged: the haze was not the cause.
- Cloud depth: `cumulus_shear(hf)` in `cloud_shape.wgsl` (twin `engine_render::cumulus_shear`, 1 at the base to 1.4 from 0.7 of the layer's height) multiplies the drift of the billow noise, so the high billows slide over the low ones; in cumulus mode the ambient sky light on a cloud's underside is 0.55 (was 0.7) of its top's, darker bases under lit tops; the village layer is 1.3 to 4.6 km (was 3.7).
- No new flag or setting (`CloudSettings::cumulus` already switches the shaping); the parity kernel `cloud_shape.rs` runs both functions on 3575 points, row `cumulus_density and cumulus_shear` in `CORE_KERNEL_PARITY`.

## Consequences

- The cloud march and the ambient change have no CPU twin (as in ADR-0132); the shear function does.
- The shear is visible only when the layer's time is not zero (a drift of 2e-6 rad/s is about 12 m/s at the base) and as parallax in motion; a still picture shows only the darker bases. Separate decks at different altitudes (true parallax from a moving camera) were not built: that needs a second shell march.
- The sky is not a set of towering anvils: the layer is a deeper fair-weather cumulus. The distant forest is greener and lighter but still cooler and hazier than reference 8.
