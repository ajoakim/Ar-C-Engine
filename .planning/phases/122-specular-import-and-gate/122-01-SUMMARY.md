# Phase 122: specular import and gate

Scalar `KHR_materials_specular` `specularFactor` imports as `ImportedMaterial::reflectance` (F0 = 0.04 x factor; the `gltf` crate feature is enabled; headless test). Pictures regenerated with `scripts/village_pictures.py` (new `ssr-off-on.png`, `aerial-shafts.png`) and looked at: street, times-of-day, wet cobbles with and without SSR, dusk aerial with shafts all read naturally; SSR on wet paving is subtle, shafts are soft rays from behind the castle (0.8). Milestone audit, archive, tag v1.22.
