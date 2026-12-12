# Phase 43: Scene description format and save/load - Context

**Gathered:** 2026-12-11
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 43, REQUIREMENTS SCN-01..04, backlog 999.30, project-conventions.

<domain>
## Phase Boundary
`engine-world` (new `scene` module), `engine-math` (frame index accessors), docs and ADR-0058. No ECS, no asset loading, no planetary types, no file I/O helpers (callers use `std::fs`).
</domain>

<decisions>
## Implementation Decisions
- **Format (SCN-01).** RON text, `(version: 1, entities: [...])`, `deny_unknown_fields`, 16 MiB cap. Entity record: sequential `id`, `parent` (earlier id), `frame` (roots only, registration index), translation (f64), rotation (f32 quat xyzw), scale, `meta`.
- **Properties.** `World` stays hierarchy plus transforms. Name, plain properties (`Prop`: bool, i64, finite f64, string) and asset references live in `EntityMeta`, held in a `SecondaryMap<EntityId, EntityMeta>` the caller owns. Asset refs are `uuid::Uuid` (`AssetId::as_uuid()`), because engine-assets is the same tier as engine-world and cannot be a dependency.
- **Save/load (SCN-02).** `save_scene(&World, &SecondaryMap) -> String`, pre-order so parents precede children; `load_scene(&str, &FrameRegistry) -> (World, SecondaryMap)` with fresh entity ids. Frames are referenced by index, so the caller must rebuild the registry in the same order.
- **Errors (SCN-03).** Typed `SceneError`: TooLarge, Parse (syntax and unknown fields), UnknownVersion (checked on a header-only parse first), DuplicateId, DanglingParent (parent not defined earlier, which also rules out cycles), UnknownFrame, BadFrame, NonFiniteProp, World (non-finite transform). Format marked unstable in docs.
- **ADR (SCN-04).** ADR-0058 records plain values now, derive-based schema later.
</decisions>
