# Visual and replay gate for scripted scenes and materials

Plain `cargo test -p scripted-demos` runs the gate, so every CI job does; the `image-diff` job also runs it by name and uploads its artifacts. Decision record: ADR-0093; the model is [physics-visual-gate.md](physics-visual-gate.md) (ADR-0079).

## Pictures (GAT-07)

`apps/scripted-demos/tests/gate.rs` renders five pictures and compares them with `tests/golden/<name>.png` (320 x 180, sheet 320 x 320):

| Picture | What it is | Rendered by |
|---|---|---|
| `pool` | the script plays three shots of the scripted pool game, 60 steps later | CPU ray tracer, exact |
| `scene` | the scene script after 300 ticks (balls on a table) | CPU ray tracer, exact |
| `slide` | four blocks on a wooden floor at tick 60: dry wood, wet wood, felt through a puddle, hot steel | CPU ray tracer, colours from each body's look, exact |
| `fracture` | glass balls and a ceramic plate at tick 45 | CPU ray tracer, exact |
| `sheet` | felt, wood, steel and glass spheres dry, wet, worn and hot | the engine's CPU PBR reference (uses libm) |

Bound for the exact pictures: at most 0.02 percent of the pixels over 2 levels in a channel and none over 24. The sheet uses `powf` and `exp`, which may differ by a level between platforms: at most 0.5 percent over 3 levels and none over 24. A failed comparison writes `target/image-diff/scripting-gate-<name>.png` (golden | actual | difference x 8).

Negative controls (21), each changing one thing and each required to fail the same bound: the pool seed, the break power, one shot fewer, a changed scratch rule; the spawn rate variable, ball radius and table height in the scene script, a later moment, the camera; no heat, no puddle, a dry wet block, wood that keeps its grip when wet, a different felt colour; a glass threshold too high to break, a plate that cannot break, a lower drop, harder shard kicks; wetness 0.6 instead of 1, 600 K instead of 900 K, no heat on the sheet. If one is accepted the gate checks nothing and the test fails.

## Traces

The scripted pool session is an ordinary replay (`scripted_pool --verify`; `apps/scripted-demos/tests/pool.rs` pins the final hash of six shots). Scene and material runs are `SceneTrace`s (`--verify` on `scripted_scene` and `material_demo`) replayed without the script; `tests/materials.rs` pins the final hashes of the slide and fracture runs, alters a recorded hash and removes the surface library to show the replay then differs. Existing goldens (physics-core, `pool_gate`, `replay`) are unchanged by v1.14: their tests pass as before.

## The window

`tests/live.rs` runs the pool window on the software adapter with a script that plays, edits the script file while it runs and checks that the next shot starts with the new rule's ball in hand, then writes a broken edit and checks the title shows the error with its line. It skips without an adapter unless `ARC_REQUIRE_ADAPTER=1` (CI sets it on Linux and Windows). The offscreen adapter has no present to wait on, so the test reads the frame back every eighth frame; without that the queued frames use all the memory. It takes about three minutes. `ARC_PHYSICS_PNG_DIR=<absolute dir>` writes its pictures (`docs/images/scripting/scripted_*.png` were looked at).

## Regenerating

```
scripts/update-scripting-goldens.sh
```

Rewrites the five pictures and writes `target/image-diff/scripting-contact-sheet.png` (old | new | difference x 8, one row per picture). Look at it before committing; regenerate only when a scene is meant to change.

Not covered: no test runs a real window or a real mouse; the PBR sheet is not compared between GPU and CPU here (that is `engine-render-wgpu/tests/pbr_gpu.rs`); the window's pictures have no golden.
