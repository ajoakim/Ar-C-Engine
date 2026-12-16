# ADR-0116: A blue-hour sky over physical light

Status: accepted (Phase 108)

## Context

The reference photographs are a saturated deep-blue twilight sky with blue shade and warm window and lantern light, or a bright day with a pale blue sky. The village at a sun 4 degrees above the horizon was an orange-brown dusk: the shade was orange. With the sun below the horizon the physical atmosphere model (Bruneton tables, ozone) gives a dull mauve-grey or green-grey twilight sky, dark and not at all like a photograph exposed for the lamps.

## Decision

- The village default is the blue hour, `--sun -1.2` (the shade comes from the sky environment, already blue there).
- The light on the surfaces (`AtmosphereTables::sun_light`) stays physical. Only the sky the camera sees is art-directed, through `sky::sky_style(elevation)`: below the horizon the Rayleigh coefficients are scaled by (0.06, 0.05, 4.0) and the sky's irradiance by 40, both faded in over three degrees (full at -1 degree); from 6 to 20 degrees the sky brightness rises up to twice, so the day sky is the pale blue of a photograph rather than navy.
- Lowering the sun further (-2.5 and below) gives concentric Earth-shadow bands in the boosted sky, so the blue hour is pinned at -1.2.
- Bloom strength 0.22 (from 0.12) so lanterns and lit windows glow.
- A unit test checks the style is plain at noon, blue at the blue hour and continuous in between.

## Consequences

The sky and the aerial perspective are no longer one consistent physical computation at twilight; this is a stylisation, recorded here and in the limitations page. The colours (a deep blue with a teal horizon glow) are close to the photographs, not a match.
