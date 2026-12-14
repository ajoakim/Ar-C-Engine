# Testing and CI

## Principles

1. **The CPU is the truth.** A GPU path is correct when it matches its CPU reference within a measured bound. A mismatch is a bug to root-cause. Loosening a bound, skipping a test or regenerating a golden to make it pass is not accepted.
2. **Gates need negative controls.** The material-lab and pool gates each list changes that must fail; if one passes, the gate checks nothing and the test fails.
3. **Determinism is tested bit for bit**: golden hashes for generators, state hashes and replay traces for physics.

## Local commands

```sh
cargo test --workspace --locked
cargo test -p xtask --locked --test docs_policy     # docs policy
cargo xtask check-deps
cargo xtask check-canary
cargo test -p engine-render-wgpu --locked --test image_diff -- --nocapture
cargo test -p conventional-3d --locked --test gpu_lab -- --nocapture --test-threads=1
cargo test -p physics-demo --locked --test pool_gate -- --nocapture
```

## CI jobs (`.github/workflows/ci.yml`)

| Job | What |
|-----|------|
| build (Linux, macOS, Windows) | fmt, clippy `-D warnings`, build, tests, `check-deps` plus fixtures that must fail, canary check, headless planetary run |
| canary | planetary crates deleted; conventional app builds, tests and runs |
| cargo-deny | bans, licences, sources, advisories |
| image-diff (Linux lavapipe, Windows WARP) | image goldens, atmosphere ring, terrain relief, material lab gate, pool gate; uploads diffs as artifacts; manual dispatch can regenerate goldens |
| feature paths | `debug-overlay` and `egui-overlay` builds and tests |
| bench (non-blocking) | criterion benches, physics step and pool benches |

macOS runs no GPU goldens: it has no software adapter (ADR-0032).

## Environment variables for tests

`ARC_REQUIRE_ADAPTER=1` (missing software adapter fails instead of skipping), `ARC_REQUIRE_GOLDENS=1` (missing golden fails), `ARC_UPDATE_GOLDENS=1` (rewrite goldens: deliberate, then review the images). `ARC_SOFTWARE=1` selects the software adapter in some render tests.

Software adapters (v1.15, ADR-0098): the tests that once skipped on WARP and lavapipe (`gpu_cull`, `post_gpu`, the `gpu_colour_*` set) run there with `ARC_SOFTWARE=1` and the adapter required, in CI. Only one software device exists in a process at a time (WARP corrupted memory when two rendered at once; a gate in the backend serialises them; 0 crashes in 300 cold launches against 3 in 100 before). `desert_golden` (`ARC_GEN_SOFTWARE=1`) and `frame_baseline_planet` (`ARC_SOFTWARE=1`) pass on WARP and stay local audit commands (80 s and 330 s).

## Goldens

- Material lab: `scripts/update-lab-goldens.sh`, shared CPU goldens plus per-OS GPU goldens, contact sheet `target/image-diff/lab-contact-sheet.png`.
- Pool: `scripts/update-physics-goldens.sh`, contact sheet `target/image-diff/physics-contact-sheet.png`.
- Look at the contact sheet (old, new, difference x 8) before committing.

## Software adapters and compiler root causes

GPU tests run on WARP (Windows) and lavapipe (Linux). Two real findings came out of this and were fixed at the source:

- **FXC unsigned carry.** FXC, the DX12 compiler used when no `dxcompiler.dll` is on the PATH (hosted Windows runners), folds `(x + 1 + K) < (x + 1)` on `u32` to false. That broke the 64-bit carry in the planetary detail kernel; the kernel now tests `a > ~b`. Repro with disassembly: `extensions/planetary/planetary-core/tests/fxc_carry_repro/`.
- **DXC loop crash.** DXC 1.8.2505 (found on a developer PATH) crashes wgpu 30 when creating any render pipeline whose shader contains a loop; six lines reproduce it in `tests/dxc_loop_repro/`. Not tried with an official DXC and not reported upstream. The software-adapter constructor therefore defaults to FXC; `WGPU_DX12_COMPILER=dxc` opts in. Hardware devices keep wgpu's default because FXC limits DX12 to shader model 5.1 and drops subgroup and ray query features.

See [limitations.md](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/limitations.md) and ADR-0062 for the detail and for known gaps.
