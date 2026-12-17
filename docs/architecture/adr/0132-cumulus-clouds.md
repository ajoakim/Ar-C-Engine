# ADR-0132: Cumulus cloud shaping

Status: accepted (v1.23)

## Context

The village's noon clouds were the planet cover map (about 10 km per texel) roughened by erosion octaves: soft sheets that read as haze next to the reference photographs' crisp white cumulus with shaded bases. The density had no notion of height growing with cover, and a layer 5.5 km deep marched at 14 steps could not resolve a 300 m billow.

## Decision

- `CloudSettings::cumulus` (default off, so the planet renders are unchanged) switches the density to `cumulus_density(cover, hf, ef, bn)` in the new `cloud_shape.wgsl`, included before `clouds.wgsl`: the cover times a billow noise is a strength; the cloud stands where the strength beats a threshold that rises with height (0.12 + 0.62 hf), so weak cover is a flat puff with a flat base and strong cover a tower; an erosion that grows with height bites the tops; a 0.14 wide smoothstep gives a crisp edge. Only `+ - * /` and `clamp`.
- The billows are two octaves of the existing 3D value noise at 0.6 to 2 km, faded with the pixel footprint like the other octaves; the erosion is two finer octaves (detail march only).
- CPU twin `engine_render::cumulus_density`; parity test `cloud_shape.rs` runs the function as a compute kernel over 3575 inputs on the hardware and the software adapter (worst 1.1e-6 and 0); row `cumulus_density` in `CORE_KERNEL_PARITY`.
- The village sets `cumulus`, a layer from 1.3 to 3.7 km, extinction 12 per km, quality High (24 steps), coverage 1.8.

## Consequences

- The cloud pass stays half resolution, so edges are crisp at the cloud's own scale but not pixel sharp; clouds read as layered fair-weather cumulus, not as the tall anvils of the references.
- There is no CPU twin of the whole march or of the cover map; the twin covers the shaping function, the part this decision changed.
