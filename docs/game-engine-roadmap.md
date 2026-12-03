# Roadmap: from planet renderer to a general game engine

Direction set by the user on 2026-12-02: the engine should also run FPS, fighting, racing and
open-world games, so it needs a robust renderer, physics, animation, scripting and material
simulation. Order chosen: renderer, then physics, then animation (driven by physics first), then
scripting and material simulation. First test game: pool (billiards). The core stays general
(CLAUDE.md core-value rule): physics, animation and scripting are extensions, never core crates.

## Where we start (facts from the tree, 2026-12-03)

| Area | Today | Gap for games |
|---|---|---|
| Scene | `engine_world::World`: slotmap entities, f64 transforms, frames, hierarchy (ADR-0017, no ECS) | fine up to about 4e4 dynamic entities; revisit triggers are in ADR-0017 |
| Render backend | `engine-render-wgpu`: unlit and `LitTextured` pipelines (one directional light, fog), post chain (sky, clouds, HDR), compute and cull, a ray-tracing module, image-diff goldens | no PBR, no shadows, no point or spot lights, no skinning, no instancing path for many small objects, no material system |
| Assets | `conventional-3d`: glTF import (`gltf` is a workspace dependency), `SceneBuilder`, procedural meshes, fly camera | no texture set loading (normal, roughness), no animation clips |
| Time | `Timeline` with fixed step, pause, single step (ADR-0030) | ready for a physics step |
| Physics, animation, scripting | none | all new |

## Existing backlog items these stages build on (ROADMAP.md, no new phase needed yet)

| Stage | Backlog phases |
|---|---|
| A renderer | 999.18 material variants and shader composition (decide first), 999.8 glTF, PBR and IBL, instance scatter, 999.9 shadows and clustered lights, 999.4 instancing and indirect draws, 999.16 render graph |
| B physics | 999.13 runtime platform: ECS decision, input, pluggable physics and scripting |
| C pool game | acceptance app for A and B, comparable to 999.7 (the planet demo) |
| D animation, scripting | 999.12 skeletal animation and IK, 999.13 scripting, 999.6 GPU skinning, cloth and fluids |

The first committed step is to promote 999.18, then 999.8 and 999.9, into a new milestone
(v1.2 "Game-content renderer") after v1.1 closes; physics (999.13) and the pool game follow as v1.3.

## Stage A: renderer for game content (`engine-render-wgpu`, `conventional-3d`)

Goal: a lit scene with believable materials, checked by rendered PNGs (render and look before
asking anyone to run it).

1. Material model: albedo, normal, metallic-roughness, emissive, with a PBR (GGX) lit pipeline
   next to the existing one; glTF materials map onto it.
2. Lights: a small light buffer (directional, point, spot) and an environment term (a single
   prefiltered probe is enough for the first cut).
3. Shadows: one cascaded or single shadow map for the main light, plus a soft contact term;
   a spot-light shadow for the pool lamp.
4. Instancing and batching for repeated objects; keep the existing per-patch path for terrain.
5. Image-diff goldens for each material (sphere on plane under a fixed light), Windows and Linux.

Exit: a pool-table-like scene (felt, wood, polished balls, brass) renders correctly offscreen on
the software adapter, and the goldens pass in CI.

## Stage B: physics extension (`extensions/physics`, new crate)

Goal: deterministic rigid-body simulation on the fixed `Timeline` step.

1. Pick the engine: `rapier3d` (f32, widely used, has a deterministic mode) versus an in-house
   sphere-and-plane solver for the first game. Recommendation: wrap rapier behind a small trait so
   the pool game and later games share it; decide with a short spike (determinism across
   Windows and Linux is the deciding test).
2. World sync: physics bodies write transforms into `World` each fixed step, with interpolation
   between steps for rendering.
3. Colliders and materials: restitution, friction and rolling resistance per surface pair.
4. Determinism test: the same seed and inputs give bit-identical body states after N steps, on both
   platforms.
5. Later: character controller (FPS), vehicle model (racing), hit and hurt boxes (fighting).

Exit: balls dropped on a table bounce and settle the same way every run.

## Stage C: pool game (`extensions/pool-game`, third reference app)

1. Table, six pockets, 15 balls plus cue ball, cushions with the right restitution.
2. Cue: aim, power, strike point (spin), one camera that orbits the table.
3. Rules for the first cut: pot a ball, scratch, rack reset. No networking.
4. Used for testing and optimisation: frame-time and physics-step budgets in the diagnostics
   overlay, a recorded shot replay as a determinism test, profiling of the renderer.

## Stage D: animation, scripting, material simulation

- Physics-driven animation first: ragdoll and active ragdoll (clips drive a character until a hit),
  then authored clips, skeletons and blending for fighting games.
- Scripting: one embedded language behind a small API, after a stable scene and physics API exist.
- Material simulation: start with GPU wetness and snow accumulation (the terrain palette already
  has hooks), then cloth and fluids as research items.

## Constraints that stay

- `cargo xtask check-deps` and the canary keep the core free of planet, physics and scripting code.
- Every new crate needs an ADR for its dependency choice (rapier, scripting language).
- Free CC0 texture sets (Poly Haven, ambientCG) are allowed; each file is recorded with source,
  URL, licence and date in `docs/asset-licenses.md` before it is committed.
