# ADR-0120: Repeatability diagnostics, and a village test that a software adapter can afford

Status: accepted (Phase 112)

## Context

CI run 49705526375 failed twice.

1. `build (macos-latest)`: `the_village_is_a_dusk_picture...and_repeats` and `the_wheel_the_sign_and_the_smoke...` failed `assert_eq!` on the pixels of two renders with the same options (`square repeats`, `mill repeats`) on the runner's real Metal device. The assertion printed two 388,800-byte vectors, so nothing was known about how the pictures differ. ADR-0113 had made the transparency accumulators 32-bit and called the matter closed, but it never found why the blend result moves between runs.
2. `image-diff (windows-latest)` hit its 35 minute limit: `gpu_village` took 22 minutes on WARP.

## Findings (measured on WARP, an Intel Arc B580 on Vulkan, with the code of this phase)

- On WARP, and on the Arc with its full feature set, two renders of `square` and `mill` are the same bits, and so is a render with the CPU cull drawing every instance batch and every instance in reverse order: the picture does not depend on the order in which the GPU cull's atomic counter fills the visible lists. 
- On the Arc without optional device features (`new_offscreen_no_optional`, so 16-bit accumulators), six renders of `square` gave 5 different pictures with the GPU cull, 5 with the CPU cull, 3 with the CPU cull and every list reversed, and 1 with the transparency pass off. The differences are one level in a few channels in the smoke region. So the run-to-run variation of ADR-0113 is inside the transparency pass itself: it is the same with identical draws from the CPU, so the cull's atomic order is not its cause. With the 32-bit accumulators the same six renders were 1 picture in every configuration.
- wgpu's Metal backend reports `FLOAT32_BLENDABLE` unconditionally (wgpu-hal 30 `metal/adapter.rs`), so the Mac used the 32-bit accumulators. The 32-bit change therefore did not remove the Mac difference, and a half-precision order effect is not by itself the Mac cause. The size and place of the Mac difference are not known: no Mac was available.
- A village render on WARP costs about 27 s whatever its size: about 10 s for the pipelines of the first frame, about 9 s of device work the first time each pipeline runs, 6 s of setup. A second frame on the same device costs 1.5 s. The photographic sets cost 11 s of decoding once per process and about 12 s per render more than procedural maps (each of the 35 materials uploads its own mipped copy). In an unoptimised build `engine-render-wgpu` made the mip chains at 0.6 s per material (25 s per render).

## Decision

The Mac cause is not determined, so the next Mac run is made to determine it.

- `village_demo::headless` gains `compare` (differing channels and pixels, largest delta, bounding box, the first eight pixels with both values), `write_pair` (both pictures and the difference times 16 as PNG), `assert_same` (panics with that report, the device description and the pictures' directory) and `render_with` / `render_on` (a change of the scene after every update, or a caller's backend). `WgpuBackend::describe_device` prints the adapter, driver, enabled features and the accumulator formats.
- When a repeat check fails, `gpu_village.rs` runs a sweep before it panics: a third render (does the result flip between two values or wander), then two renders each with one stage switched off (GPU instance cull, transparency, shadows, local shadows, clustered lights, contact shadows, image based light, AO, the whole post chain, fog, water, atmosphere, bloom, grain), and two renders on a device without optional features. A matching pair prints `same`, a differing one names the stage and is saved as pictures. The sweep costs minutes, so only a mismatch pays for it.
- `the_picture_does_not_depend_on_the_order_of_the_instances` runs on every adapter: a render with the GPU cull against one with the CPU cull and every list reversed must be equal. If a device's cull order mattered, this fails there and says so.
- CI: a `village` job on Linux (lavapipe), Windows (WARP) and macOS (the runner's Metal device) with `--nocapture --test-threads=1`, its own 25 minute limit, the village pictures uploaded always; the `build` job uploads them when it fails. `image-diff` no longer runs `gpu_village`.
- Software-adapter cost: with a software adapter the tests draw 320x180 with one frame and photographic maps averaged down to 256 px (`Options::photo_max_px`); hardware keeps 480x270, three frames and the full maps. Pictures are shared inside the test binary (`pic`, one render per distinct shot, weather, time, bump and sun), and only the repeat checks render again. `[profile.dev.package.engine-render-wgpu] opt-level = 2` removes the 25 s of unoptimised mip chains per render, the same fix the village and physics crates already use.

## Consequences

- The Mac failure now arrives with its numbers and its pictures. If the sweep shows one stage (most likely the transparency pass or something it reads), the next phase fixes that stage; if every stage differs, the device or the harness (parallel devices on one GPU, in `build`; serial in `village`) is the cause. The two Mac jobs differ in exactly that: `build` runs the tests on seven threads, `village` on one.
- The village tests on a software adapter assert the same properties on smaller pictures; their ratios and means were re-checked at the small size. Detail is not tested there.
- The `no optional device features` row of the sweep documents, on every failing run, how much of a difference is half-precision accumulation.
