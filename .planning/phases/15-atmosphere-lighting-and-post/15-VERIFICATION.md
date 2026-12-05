---
phase: 15-atmosphere-lighting-and-post
verified: 2026-12-04T00:00:00Z
status: human_needed
score: 5/5 roadmap criteria have code and test evidence; visual quality unverified
human_verification:
  - test: "Render the orbit_review poses (ground sunrise/sunset, 100, 400, 1500, 12000 km, night side, glint, Sahara, Himalaya) and compare with reference photographs"
    expected: "Black space with stars, thin limb band, soft terminator, dark night side, shaded ocean with glint, structured clouds"
    why_human: "Photographic look cannot be judged from code. The 15-05 SUMMARY admits remaining fakeness: flat over-white equatorial cloud mass, no cloud shadows on the sea from orbit, a pink-violet terminator pose, a limb band that is too thick at 400 km, no night lights."
  - test: "Check that the review contact sheets exist in a durable location"
    expected: "Sheets saved inside the repo or docs"
    why_human: "SUMMARY points only to a temp scratchpad path, which is not durable. Success criterion 5 (saved contact sheets) is not checkable from the repository."
---

# Phase 15 Verification

Goal: orbit, limb and ground views read as photographs. Generic effects live in engine-render and engine-render-wgpu, and planet parameters live in the planetary extension.

## Roadmap criteria

| # | Criterion | Status | Evidence |
|---|-----------|--------|----------|
| 1 | Rgba16Float HDR target, tone mapping, bloom, black space with stars. With post off, goldens are unchanged. | VERIFIED in code and tests | `crates/engine-render-wgpu/src/post.rs` and `shaders/post.wgsl` (705 lines) exist. `crates/engine-render/src/post.rs` holds the settings and the CPU reference. `atmosphere_ring` and `dataset_goldens` pass. |
| 2 | Physical atmosphere (Rayleigh, Mie, ozone, multiple-scattering LUT). Ring kept behind `--no-atmosphere`. Fits the frame budget. | VERIFIED in code. Budget is the author's claim only. | `shaders/atmo_lut.wgsl`, `shaders/atmosphere.wgsl` and `crates/engine-render/src/atmosphere.rs` exist. The engine-render tests (65) pass, including the CPU references. The `--no-atmosphere` flag is parsed in `planetary_flight.rs`. SUMMARY cites 0.35 ms for the sky and +1.6 ms at 400 km on one Intel Arc B580. I did not re-measure. |
| 3 | Sun extinction, sky ambient, terminator, night side, ocean Fresnel and glint are visible in inspected renders. | UNCERTAIN, visual | `lit_textured.wgsl` is 435 lines. The commit "surfaces lit from the atmosphere, ocean Fresnel and Cox-Munk glint" is present. Whether the renders look right is human-only. |
| 4 | Clouds with weather structure and soft surface shadows. | VERIFIED as present, quality UNCERTAIN | `shaders/clouds.wgsl` has 513 lines. 15-05 added a weather map, a half-resolution pass and cirrus. SUMMARY admits no cloud shadows are visible on the sea from orbit. |
| 5 | Reviewed renders and contact sheets, with the fakeness stated plainly. | PARTIAL | `tests/orbit_review.rs` (ignored pose harness) exists. SUMMARY states the fakeness plainly. The sheets are in a temp scratchpad, not in the repo. |

## Checks run (CARGO_TARGET_DIR=C:/development/gate-target)

- `xtask check-deps`: OK (22 packages).
- `cargo test -p engine-render` and `-p engine-render-wgpu`: all pass. The GPU tests ran on this machine's adapter.
- `planetary-app` tests `atmosphere_ring`, `dataset_goldens` and `sdk_only`: pass.
- Phase commits 15-01 to 15-05 are present in git.

## Findings

- Warning: no Phase 15 requirement IDs exist. The PLANs have no `requirements:` field, and REQUIREMENTS.md has no Phase 15 entries. Only the "true atmospheric scattering pass" deferred item (line 67) relates. Cross-referencing is not possible, and the ROADMAP criteria were used instead.
- Warning: generic `engine-render/src/atmosphere.rs` uses the names `planet_radius_m` and `planet_center`. The atmosphere is parameterised by radius only, and check-deps is green. This is a naming leak against "no planetary concepts in generic crates", not a functional one. Consider renaming to `body_*`.
- Warning: night lights and the real cloud image were not shipped. They were optional in the plans, so this is not a gap.
- Not checked: the ignored GPU tests, `cargo deny`, clippy, the descent gates, and the performance numbers.

## Gaps

None blocking by code evidence. Final acceptance depends on the human visual review above.

## Human validation
Deferred by the user on 2026-12-04 (autonomous run): visual sign-off of lighting, ocean glint and clouds is outstanding; review together with the 14-14 flight.
