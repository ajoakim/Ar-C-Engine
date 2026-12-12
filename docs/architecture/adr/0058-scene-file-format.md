# ADR-0058: Scene description format and save/load

- Status: accepted
- Date: 2026-12-11
- Requirement/Phase: SCN-01 to SCN-04 / v1.8 Phase 43 (backlog 999.30)
- Related: ADR-0017 (no ECS yet), `.planning/research/engine-architecture-review.md`

## Context

`World` held entities, hierarchy and transforms only, with no way to persist or restore it and no place for names, properties or asset references.

## Decision

1. **Format.** RON text `(version: 1, entities: [...])`; each entity has a sequential `id`, optional `parent` (an earlier id), `frame` (roots only, the registration index in the `FrameRegistry`), translation (f64), rotation (f32 quaternion) and scale, and `meta`. Unknown fields are rejected; size cap 16 MiB. The format is unstable until a second version exists.
2. **Plain property values (SCN-04).** Properties are a closed enum (`bool`, `i64`, finite `f64`, `String`) in a key-ordered map. A derive-based, typed component schema is deferred until the engine has components (ADR-0017 keeps ECS out); the version number is the migration hook.
3. **Metadata beside the world.** `World` is unchanged; `EntityMeta` (name, props, assets) lives in a caller-owned `SecondaryMap<EntityId, EntityMeta>`. Asset references are `uuid::Uuid` (`AssetId::as_uuid`) because engine-assets is in the same tier as engine-world.
4. **Load is all or nothing.** Parents must precede children, so a dangling parent and any cycle are the same error. A header-only parse reports an unsupported version before unknown-field errors. Entity ids are fresh on load; hierarchy order and values are preserved.
5. **API.** `save_scene` and `load_scene` work on text; the caller does file I/O.

## Alternatives Considered

- Serde on `World` itself: exposes slotmap generations and cached transforms, and cannot carry names or properties.
- A reflection or derive schema now: no components to describe yet.
- Frame names instead of indices: names are not required to be unique.

## Consequences

- The registry must be rebuilt in the same order before loading; an unknown index is `UnknownFrame`.
- Asset references are not resolved or checked on load.
- Dynamic cached world transforms are not saved; call `update_transforms` after loading.

## Evidence

`engine-world` `scene::tests`: exact round trip including 1e12 translations, frames and metadata with identical re-save text, and one case per error variant.

## Amendment (Phase 49, ADR-0064)

`load_scene_checked(text, frames, exists)` is `load_scene` plus a check of every `EntityMeta::assets` uuid against a caller-supplied `Fn(Uuid) -> bool`. All unknown ids are reported once, sorted, in one `SceneError::MissingAssets`; nothing is returned on error. `load_scene` is unchanged (the check is optional). The lab's `LoadedSheet::resolver` is one resolver; `AssetGraph::contains` is another.

## Amendment (Phase 51 review)

Asset references are checked by `load_scene_checked` (ADR-0064); plain `load_scene` still does not check them. A zero-length rotation is rejected on load (`WorldError::DegenerateRotation`); `World::spawn`, `spawn_child` and `set_local` reject it too.
