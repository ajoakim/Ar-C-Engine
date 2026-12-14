# ADR-0093: Gate for scripted scenes and materials

Status: accepted (Phase 76, GAT-07..09)

## Context

Phases 71 to 75 added behaviour that is only convincing if one can see it and if it cannot drift unnoticed: a scripted pool game, a scene script, surfaces that wet, wear, heat and break. The pool gate (ADR-0079) shows how: golden pictures with negative controls.

## Decision

- `apps/scripted-demos/tests/gate.rs`: five golden PNGs (`pool`, `scene`, `slide`, `fracture`, `sheet`) with 21 negative controls that must each fail the same bound. Four are rendered by the CPU ray tracer (no libm, same bits everywhere; bound 0.02 percent of pixels over 2 levels, none over 24). The sphere sheet uses the engine's CPU PBR reference, which uses `powf` and `exp`: bound 0.5 percent over 3 levels, none over 24, each control (wetness 0.6, heat 600 K, no heat) changes more than that.
- Controls change one thing at a time in the script text, the library or the state, so a gate that stops looking fails the test: the pool seed, power and scratch rule; the scene's spawn rate, radius, table height, moment and camera; the puddle, the heat, the wet block, wood's wet grip, felt's colour; the glass threshold, the plate, a drop height, the shard kick.
- Each test run writes its scripts to its own directory (an earlier version shared one path between parallel threads and made the golden depend on which control ran at the same time).
- Traces: golden hashes of the six-shot scripted pool, the scene run, the slide run and the fracture run are pinned (`+ - * /` and `sqrt` only); replays without the script verify, and a recorded hash altered or the surface library removed makes the replay fail.
- Window: `tests/live.rs` on the software adapter, enforced with `ARC_REQUIRE_ADAPTER=1` in the CI `image-diff` job. It reads the frame back every eighth frame, because the offscreen adapter has no present to wait on and queued frames otherwise use all the memory.
- Documentation: `docs/sdk-usage.md` section on scripting and materials, and a test (`tests/usage_doc.rs`) that every flag of the three examples, every script function, every environment variable the tests read and the update script are named there. `docs/scripting-visual-gate.md`, the wiki page `Scripting-and-Materials`, README and wiki status.
- `scripts/update-scripting-goldens.sh` regenerates the goldens and writes `target/image-diff/scripting-contact-sheet.png`.

## Consequences

- The sphere sheet golden was made on Windows only; if hosted CI differs by more than the bound the golden is regenerated there from the artifact, not the bound loosened without a reason.
- Not covered: a real window and mouse; the window's pictures have no golden.

## Evidence

`gate.rs` (3 tests), `usage_doc.rs` (3 tests); contact sheet `target/image-diff/scripting-contact-sheet.png` looked at; pictures in `docs/images/scripting` and `docs/images/materials`.
