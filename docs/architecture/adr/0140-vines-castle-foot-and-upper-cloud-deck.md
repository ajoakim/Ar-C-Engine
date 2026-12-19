# ADR-0140: Vines, the castle's foot and an upper cloud deck

Status: accepted (v1.27)

## Context

After v1.26 the vine rows were dark boxes on the terraces, the castle stood on a pale flat slab, and the cumulus layer had shear but no second deck, so a moving camera saw no parallax between layers.

## Decision

- Vines: `kit::vine_row` is posts, three iron wires and a hedge of about 46 leaf cards per metre (the graded `TreeLeaf` texture; each row picks a brightness band from its seed, inner cards are darker and tops lighter, both faces drawn) with small bunches of dark grapes (`Surface::Grape`, a flat dark colour). The rows are merged into the static meshes at build time, so the cost is geometry only (about 700 triangles a row).
- Castle foot: the pale ashlar plinth is replaced by `castle_foot`: a battered rough-stone footing (`CastleStone`) from 0.4 m above the ground to 14 m below it, flaring by 5 m, and two tiers of faceted boulders (`rock`) along its perimeter (none before the gate on the first tier). It is geometry: the terrain is not cut, so the footing is visible only where the hill falls away from the crown.
- Upper deck: `CloudSettings::upper_deck` (0 off, to 1; village 0.9) adds one thin slab of patchy altocumulus at 6.2 km (`alto_layer` in `clouds.wgsl`): the cover map seen at another longitude, drifting 2.2 times as fast as the low layer, shaped by `alto_density(cover, erosion, billow)` in `cloud_shape.wgsl` with CPU twin `engine_render::alto_density`, lit by `cloud_light`. It composes between the low layer and the cirrus (`cloud_total`, `over2`). One map sample and four noise octaves per ray. The pixel uniform `post.c2.z` carries it. Default 0: planet scenes are unchanged.
- Forest: the tree tints are warmer (more red, less blue). The haze was not touched.
- The parity kernel `cloud_shape.rs` now also runs `alto_density`; the row in `CORE_KERNEL_PARITY` names it. No new .wgsl file, no command-line flag.

## Consequences

- The deck does not cast cloud shadows on the ground (`cloud_shadow` reads the low layer only) and the march of the low layer has no twin (as before); only the shaping functions have.
- The parallax is a property of the slab's altitude; still pictures show a second, higher, whiter deck of puffs over the grey cumulus. Motion was not recorded.
- Vine leaves are opaque cards (no alpha cut) and grapes are small and few; at distance a row reads as a green hedge on posts.
- The castle's footing is not blended into the terrain mesh: where the hill is level with the crown the footing is buried and the boulders sit on the grass.
- The distant fir forest is still cooler and hazier than reference 8; warmer tints made it slightly warmer, nothing more.
