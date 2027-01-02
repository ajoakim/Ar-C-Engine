# Requirements: General-Purpose 3D Engine

**Defined:** 2026-12-14
**Milestone:** v1.17 German village demonstration
**Core Value:** The engine core must remain general-purpose and independent of any specialized capability (planetary rendering, physics, scripting, etc.); specialized implementations are validated through demanding reference applications but never become assumptions embedded in the core.

Scope rule: no workarounds, every cause is found (a skipped test or a loosened tolerance is not a fix); CPU is truth with parity tests for every GPU path; GPU tests skip without an adapter unless `ARC_REQUIRE_ADAPTER=1` and CI enforces them where an adapter exists (lavapipe Linux, WARP Windows); `engine-render` stays GPU-type-free and `cargo xtask check-deps` passes; hashes that depend on libm are not pinned across platforms; `Instant` only in `telemetry.rs` and `*_bench.rs`; every new flag, env var and key is named in `docs/sdk-usage.md`; the game found in `local-research/` is never named; pictures are rendered and looked at before a feature is called done; nothing is pushed in this run. Archive of v1.16: `milestones/v1.16-REQUIREMENTS.md`.

## v1.17 Requirements

### VIL: German village demonstration (Phases 90-96)
- [x] **VIL-01**: `conventional-3d::kit` builds houses (timber frame with braces, plaster, jetty, thatch or tile roof, shutters, lit windows, doors, chimney), a church, a mill with a waterwheel, a bridge and props (barrel, crate, bench, table, well, stall, fence, lantern post, sign, tankard, bottle, skittle) and a tavern interior from seeds and specifications, as meshes split by surface; same specification gives the same bits; unit tests for well-formedness, bounds and determinism
- [x] **VIL-02**: `apps/village-demo` lays out the village (market square, streets, houses, church, tavern, stream with bridge and mill, forest, burnt barn) on a height function with a plateau and a bowl of hills; tests: buildings stand on flat ground above the water and none overlap or block the streets
- [x] **VIL-03**: PBR materials per surface and weather (dry, wet, snow), a dusk sky with IBL, shadows, fog, water and scattered foliage; a headless `village` program renders named shots to PNG on the hardware or software adapter, each looked at
- [x] **VIL-04**: `docs/sdk-usage.md` names every flag; a test fails when it does not; a GPU test renders the square (lit windows, shot and weather change the picture, a render repeats bit for bit); ADR-0105
- [x] **VIL-05**: Clustered point lights with firelight flicker light the tavern interior against the cold dusk; haze in the interior shot; picture looked at (ADR-0106)
- [x] **VIL-06**: Interior and exterior shots of the tavern kept as showcase pictures
- [x] **VIL-07**: Wet, snow and char variants driven by the material state system, each seen in a picture (ADR-0107)
- [x] **VIL-08**: Tavern physics: tankards shatter and a skittles game plays through a Rhai script on the existing scripted-demos host; bodies drawn as lit meshes (ADR-0108)
- [x] **VIL-09**: The physics run replays bit for bit
- [x] **VIL-10**: Animated sign, smoke and waterwheel from explicit time (ADR-0109)
- [x] **VIL-11**: A scripted camera tour from RON keyframes and a live window with a fly camera (ADR-0110)
- [x] **VIL-12**: Tour flags documented and tested
- [x] **VIL-13**: Showcase images in `docs/images/village`, wiki page, README, limitations

### GAT: Milestone gate (Phase 96)
- [x] **GAT-14**: README, `docs/limitations.md`, `docs/sdk-usage.md`, wiki, ADR indexes and CI updated; the gates pass
- [x] **GAT-15**: Milestone audit, archive, MILESTONES and RETROSPECTIVE entries, annotated tag `v1.17` (nothing pushed)

## v1.46 Requirements (Solar system and seamless scale change)

Decisions: compressed orbit distances with fast-travel; gas giants orbit-only first. Types stay in the planetary
extension; existing planet paths stay byte-identical.

### SYS: Star system (Phase 208)
- [x] **SYS-01**: `StarSystem` data with Sol authored (Sun, eight planets, Moon); seeded systems can produce the same types later (ADR-0186)
- [x] **SYS-02**: A libm-free Kepler solver with bit goldens, checked against JPL Horizons
- [x] **SYS-03**: A system clock with a time scale up to years per second; pause and single-step from the engine timeline
- [x] **SYS-04**: Orbits around the star can be compressed by one factor; moons keep real distances

### MAP: Map view and flight
- [ ] **MAP-01**: System map view with orbit lines and a body list
- [ ] **MAP-02**: Impostor planets: lit discs with phase and sun colour
- [ ] **MAP-03**: Flight speed scales with distance to the nearest body; fast-travel to a body

### HND: Regime handoff
- [ ] **HND-01**: Impostor to orbital sphere to terrain with hysteresis and terrain prefetch, no blocking wait
- [ ] **HND-02**: Origin rebasing across scales and a stable depth range from metres to AU

### FLT: Flights
- [ ] **FLT-01**: Earth liftoff to the Moon and Mars end to end
- [ ] **FLT-02**: Jupiter and Saturn legs with banded gas giants and Saturn's rings
