# Requirements: General-Purpose 3D Engine

**Defined:** 2026-12-13
**Milestone:** v1.14 Scripting and material simulation
**Core Value:** The engine core must remain general-purpose and independent of any specialized capability (planetary rendering, physics, scripting, etc.); specialized implementations are validated through demanding reference applications but never become assumptions embedded in the core.

Scope rule: the script layer is a new extension family (`extensions/scripting/script-core`, pure Rust: Rhai) that knows no engine or physics type; the binding to the engine, the physics world and the pool game lives in a host application crate under `apps/` (ADR-0088), the one place where two extension families meet (`cargo xtask check-deps` rule R7 keeps everything else apart); material simulation lives in the physics family (`physics-materials`, with small additions to `physics-core` that leave every existing hash and golden bit-identical); no wall clock (`Instant` only in `telemetry.rs` and `*_bench.rs`; the script budget counts interpreter operations); CPU is truth (there is no GPU path in this milestone); `engine-render` stays GPU-type-free; every new flag, env var and key is named in `docs/sdk-usage.md`; the game found in `local-research/` is never named; pictures are rendered to PNG and looked at before a feature is called done. Archive of v1.13: `milestones/v1.13-REQUIREMENTS.md`.

Reference applications: `scripted_pool` (a pool game whose rules are a script), `scripted_scene` (a script that spawns bodies), `material_demo` (materials that behave).

## v1.14 Requirements

### SCR: Script core (Phase 71)
- [x] **SCR-01**: `script-core` compiles a script file with Rhai in a raw engine (no `eval`, no `import`, no clock, no file or network access, no random); trigonometry, `exp`, `ln`, `log` and `**` (C library results that differ by platform) are not offered, while `+ - * /`, `sqrt`, `floor`, `ceiling`, `round`, `int`, `to_int` and `to_float` are; a test proves each refusal
- [x] **SCR-02**: Every call has an operation budget (interpreter operations, not time) and limits on string, array, map, expression depth and call depth; an infinite loop, a huge array and runaway recursion each stop with a typed error naming file, function and line; an aborted call leaves the host and the script state as they were (buffered host changes are rolled back)
- [x] **SCR-03**: Errors are typed (`Parse`, `Runtime`, `Budget`, `Limit`, `Host`, `MissingFunction`) with file and line; the same script gives the same hash on repeat and a golden hash for a script that uses only `+ - * /` and `sqrt` is pinned for every platform
- [x] **SCR-04**: A script file is hot reloaded: polled every N frames by modified time and size, recompiled, the script's `this` state carried over; a broken edit is reported once with its line and the old script keeps running
- [x] **SCR-05**: `rhai` is the only new dependency tree, `cargo deny` passes (two scoped licence exceptions recorded), `Cargo.lock` committed, and `tests/deps_only.rs` pins the crate's dependencies and the sandbox features

### HST: Host layer and bindings (Phase 72)
- [x] **HST-01**: `cargo xtask check-deps` has rule R7 (`app-depended-on`): `apps/` packages may depend on several extension families, nothing else may depend on an app; a unit test and the docs name it (ADR-0088)
- [x] **HST-02**: The host crate binds engine `Vars` (get and set typed variables), the scene `World` (spawn, despawn, set and get transforms of entities), input events (key and mouse events delivered to `on_input`) and the physics world (apply impulse, ray cast, overlap, spawn and despawn bodies, read contacts and body state) to a script; host calls that change state are buffered and applied after the call returns `Ok`
- [x] **HST-03**: `physics-core` gets `World::remove` (a tombstone: the body stops colliding and being drawn), a per-body `grip` and the per-step `impact` impulse, each with no effect on the state hash or any golden while unused (the 200-body golden, the pool traces and the picture gate are unchanged)
- [x] **HST-04**: A scene script (`scripted_scene`) spawns bodies in the physics world, steps it on the engine `Timeline` fixed step and its run is reproducible (same state hash on repeat, a golden hash that does not depend on libm)

### PLS: Scripted pool (Phase 73)
- [ ] **PLS-01**: A pool script racks the table, plays a shot sequence by emitting ordinary `Shot` data, and the session is an ordinary `Replay` that `pool_demo --verify` reproduces bit for bit
- [ ] **PLS-02**: The rules are a script: scratch detection (cue ball pocketed means ball in hand), turn logic and the shot report (balls pocketed, who plays next) replace the hard-coded scratch handling of `PlaySession`, which keeps its Rust behaviour unless the script rules are switched on
- [ ] **PLS-03**: `scripted_pool --live` runs the aiming window with the script rules and hot reloads the script while the window runs; a window test on the software adapter (skipped without an adapter unless `ARC_REQUIRE_ADAPTER=1`) edits the script file and sees the new rule take effect
- [ ] **PLS-04**: Script errors and budget stops in the window are shown in the title and logged; the game keeps running with the last good script

### MAT: Materials that behave (Phase 74)
- [ ] **MAT-01**: One RON surface-material definition (felt, rubber, wood, steel, ice, mud, glass and the pool materials) yields both the physics pair table (friction, restitution, rolling resistance, density) and the render `Material` (base colour, roughness, metallic); a test shows one edit changes both
- [ ] **MAT-02**: Wetness, wear and heat are per-body material state advanced by a deterministic CPU rule; they change the body's grip (friction) and the appearance (roughness, albedo, emission) through the same function, and rolling resistance and wear dissipate energy so a ball on a wet or worn surface slows differently; tests pin the rules and a world with state is reproducible bit for bit
- [ ] **MAT-03**: A picture sheet renders the same ball in the PBR path at several wetness, wear and heat values, and a physics test slides it on the same surface to show the friction changed with the appearance

### FRG: Fracture and script access (Phase 75)
- [ ] **FRG-01**: A breakable body (glass, ceramic) splits into shards when its impact impulse passes the material's threshold; the shards are bodies that conserve the momentum and mass of the original (within the rounding of the split), the split is deterministic and replay stable
- [ ] **FRG-02**: A script can read and set material state (wetness, heat, wear) and spawn breakable bodies; a scripted scene drops, wets and breaks things
- [ ] **FRG-03**: Offscreen pictures of the fracture and the material behaviours are rendered and inspected

### GAT: Gates (Phase 76)
- [ ] **GAT-07**: Visual gates with negative controls (like `docs/physics-visual-gate.md`) for the scripted pool, the scene script, the wet/worn/hot sheet and the fracture, contact sheets in `docs/images/`, golden traces unchanged
- [ ] **GAT-08**: `docs/sdk-usage.md` names every new flag, env var and key; wiki page `Scripting-and-Materials`, `_Sidebar.md`, `Home.md` and `README.md` updated; ADR-0087 to ADR-0093 accepted; a CI step enforces the new window test where an adapter exists
- [ ] **GAT-09**: Milestone audit, archive, MILESTONES and RETROSPECTIVE entries, annotated tag `v1.14` (nothing pushed)

## Out of Scope (this milestone)

| Feature | Reason |
|---------|--------|
| Lua through `mlua` | A C dependency against "Rust only"; Rhai does the job |
| Script access to the planetary extension | Scripting binds the general engine and physics only |
| Sandbox against hostile code | Budgets and a closed host surface stop mistakes and runaway loops; Rhai is not hardened for adversarial input |
| GPU simulation of materials | CPU is truth; no GPU path is added |
| A general destruction system (Voronoi, stress propagation) | One fixed-pattern fracture, tested |
