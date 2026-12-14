# Physics and the pool demo

`extensions/physics` holds a small deterministic rigid-body world (`physics-core`) and a pool table that exercises it (`physics-demo`). `physics-core` depends only on `engine-math`, `engine-core`, `serde` and `thiserror`, is render-free, and nothing in the core depends on it (ADR-0073). An in-house solver was chosen over wrapping rapier so the state is deterministic and hashable.

![The pool window, cue aimed at the rack](images/pool-live-aim.png)

| | |
|---|---|
| ![Wide view](images/pool-live-wide.png) | ![Close view](images/pool-live-close.png) |

## physics-core

- Fixed-step f64 world advanced by the engine `Timeline`; spheres, planes and boxes; broadphase and narrow phase; ray cast and overlap queries; speculative sphere time of impact (ADR-0075).
- Sequential-impulse solver with friction, spin, rolling and a material-pair table loaded from RON (ADR-0076, ADR-0077).
- A state hash over every body: a 200-body golden pins determinism across platforms.

![Falling ball](images/falling-ball-sheet.png)
![Collision queries: contacts, ray cast, sphere sweep](images/collision-queries.png)
![Bouncing balls of five materials](images/bouncing-sheet.png)

## The pool table (physics-demo)

A regulation 9 foot table as RON data: cushions as turned boxes with the nose at 36.3 mm, six pockets, a rack of 15 numbered balls drawn from the scene seed, cue strikes as data, and phenolic, cloth, rubber, wood and slate materials (`extensions/physics/physics-demo/assets/pool/`). Scenes: `break`, `spin`, `pocket`, or your own file. Pictures are CPU ray traced and identical on every OS; the window uses the engine's lit PBR path with three shadowed lamps (ADR-0078, ADR-0080, ADR-0081).

| Break | Spin | Pocket |
|---|---|---|
| ![break](images/pool-break-sheet.png) | ![spin](images/pool-spin-sheet.png) | ![pocket](images/pool-pocket-sheet.png) |

```sh
cargo run --release -p physics-demo --example pool_demo -- --scene break --out target/pool
cargo run --release -p physics-demo --example pool_demo -- --scene break --live
cargo run --release -p physics-demo --example pool_demo -- --scene break --aim --save-session session.replay.ron
cargo run --release -p physics-demo --example pool_demo -- --verify session.replay.ron
```

## Aiming demo

`--aim` opens the window as a game (ADR-0082): the mouse points the cue, Up/Down and the wheel set power, W/A/S/D move the strike point (follow, draw, side spin), Q/E raise and lower the butt, Space or the left button shoots, P takes the cue ball in hand (also after a scratch; the mouse places it, a red ring means not allowed), Enter racks again, Esc quits. An optional scene field `squirt` turns a side strike's launch away from the side struck. The complete control list is in [docs/sdk-usage.md](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/sdk-usage.md).

## Replay and gates

v1.15: the rebound of a ball set down near a surface now uses the impact speed at the touch (ADR-0094), so a ball can no longer hop higher than it fell at 60 Hz; two balls can share spin about their line of centres (off in the shipped pool materials). The engine records the first ball the cue ball touches (ADR-0095) and the scripted rules call a foul for a wrong first ball or no contact. The window shows the power as percent and m/s on the meter and names the contacts of the prediction (in-scene text, ADR-0096).


A replay trace holds the inputs, the rack order and the world hash after every step. `--record` writes one, `--verify` reproduces it bit for bit, and `--save-session` turns a played session into a trace. Tests replay the shipped traces and require 13 mutated traces to fail; a CPU picture gate compares the three scenes with goldens and requires 12 changed scenes to fail; benches and an allocation check record step cost (ADR-0079, ADR-0083). `scripts/update-physics-goldens.sh` regenerates them with a contact sheet. Full description: [physics-visual-gate.md](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/physics-visual-gate.md).

Limits: the window's pictures are checked by looking, not by golden; squirt is linear; no camera control in the aiming window; the step still allocates temporaries.
