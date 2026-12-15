# Roadmap and milestones

Source of truth: [.planning/MILESTONES.md](https://github.com/ajoakim/Ar-C-Engine/blob/master/.planning/MILESTONES.md) (per-milestone audits in `.planning/milestones/`).

| Milestone | Shipped | Delivered |
|-----------|---------|-----------|
| v1.0 Engine prototype | 2026-11-27 | Enforced core/extension boundary, conventional and planetary reference apps, hex-grid planet from orbit to surface |
| v1.1 Visual fidelity and flight | 2026-12-05 | Real Earth from GEBCO and Blue Marble, 6DOF flight, relief, physical atmosphere with HDR post, opt-in ray tracing |
| v1.2 Planet generator | 2026-12-06 | `--planet-seed` and archetypes rocky airless, desert, ice |
| v1.3 Renderer foundations | 2026-12-06 | Render graph, capability negotiation, 100k-instance GPU-culled indirect draw |
| v1.4 Lighting and atmosphere | 2026-12-06 | Lights, shadows, AO, probes, TAA, OIT, grading, generic atmosphere, froxel fog |
| v1.5 GPU generation and streaming | 2026-12-08 | Parity-tested GPU decode, detail and colour paths; all off by default |
| v1.6 GPU cell completion | 2026-12-10 | GPU colour and cells in the draw path; measured verdict, defaults stay CPU |
| v1.7 Engine foundations | 2026-12-11 | Job counters, typed events, input actions, crash report, profiler |
| v1.8 Content and tooling | 2026-12-11 | Runtime variables and console, shader hot reload, scene file, asset graph |
| v1.9 Quality and material lab | 2026-12-12 | PBR material files, CPU and GPU lab, GLB models, asset wiring, review of phases 36-44 |
| v1.10 Material lab II | 2026-12-12 | Nine CC0 scans, threaded CPU renderer with BVH, mips, AO, IBL, relief, regression gate |
| v1.11 Physics foundations | 2026-12-12 | Deterministic rigid-body extension, pool table, replay traces, picture gate |
| v1.12 Pool game: look and play | 2026-12-13 | PBR in the lit path, pool window look, cue aiming, replayable played sessions |
| v1.13 Force control and prediction | 2026-12-13 | Pull-back force control, a shot predicted on a clone of the game and drawn in the window |
| v1.14 Scripting and material simulation | 2026-12-13 | Sandboxed Rhai scripts with hot reload, a scripted pool game, surfaces that wet, wear, heat and break |
| v1.15 Debt paydown and in-scene text | 2026-12-13 | Corrected contact rebound, first-contact fouls, in-scene text, a typed console, software-adapter tests enforced and a WARP crash fixed |
| v1.16 Demonstration foundations | 2026-12-14 | Instance scatter and foliage, mesh LOD, image-based lighting, glTF PBR materials, water, asset sidecars with licences |
| v1.17 German village demonstration | 2026-12-14 | Procedural building kit, dusk village with a firelit tavern, wet/snow/char states, scripted tavern physics, animated props, camera tour |

## Open items

Each milestone closed with documented tech debt, for example: window pictures of the pool demo are not golden-tested; the lab's scans are 512 px; Linux lavapipe lab goldens were not regenerated locally; a console text-entry widget (HOT-02) is deferred because the platform delivers no text input. Read the audits for the full lists.

## Direction

Planets are the reference app, not the goal: the engine is meant to grow toward games, in the order renderer, physics, then animation, scripting and material simulation, each as an extension and never as core assumptions. See [game-engine-roadmap.md](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/game-engine-roadmap.md). A pool game is the first test application.
