# ADR-0098: Software-adapter audit and the WARP concurrency crash

Status: accepted (Phase 81, GPD-01, GPD-02)

## Context

Several GPU tests and comments said that WARP (the Windows software adapter) "crashes on the planetary pipeline" or "on the HDR post pipeline", and skipped or were `#[ignore]`d on software adapters. Nobody had rerun them. One real crash was on record: the Windows event log shows `terrain_relief` faulting in `d3d10warp.dll` 10.0.26100.9711 (0xc0000005, 12/6/2026).

## Audit (WARP, Windows 11, `ARC_SOFTWARE=1 ARC_REQUIRE_ADAPTER=1`)

| Test | Result on WARP | Change |
|------|----------------|--------|
| `desert_golden` (release, ~80 s) | passes against the hardware golden within its tolerance | stale "WARP crashes" text removed; `ARC_GEN_SOFTWARE=1` documented |
| `frame_baseline_planet` (release, ~330 s) | renders all 12 planet views; GPU cull equals CPU cull within tolerance | no longer skips on software; bit-exact hashes stay hardware-only (a hash is per adapter); `ARC_SOFTWARE=1` added |
| `gpu_cull` (2 tests) | passes | no software skip; enforced |
| `post_gpu` (5 tests) | passes | stale `#[ignore]` removed; skip without adapter or fail with `ARC_REQUIRE_ADAPTER=1` |
| `gpu_colour_parity`, `_bench`, `_fallback`, `_draw`, `_review`, dataset `gpu_colour_parity` | pass | software variants fail instead of skipping when the adapter is required |
| `gpu_colour_draw_render` | not run with a local dataset | `ARC_SOFTWARE=1` added, software skip removed |
| `terrain_relief` | passes, but crashed in about 3 % of cold launches with parallel test threads | fixed, below |

CI gets a step that runs gpu_cull, post_gpu and the gpu_colour tests with `ARC_SOFTWARE=1` and the adapter required (Linux lavapipe and Windows WARP; macOS has no software adapter and skips). `desert_golden` and `frame_baseline_planet` are local audit commands: they take 80 s and 330 s.

## The crash

Reproduced by launching the `terrain_relief` test executable (release) cold, many times, with the default parallel test threads:

| Build | Cold launches | Segfaults |
|-------|---------------|-----------|
| unmodified | 35 | 2 |
| unmodified | 100 | 3 |
| lock around software device creation only | 200 | 4 |
| single-threaded (`--test-threads=1`) | 30 | 0 |
| warm in-process loops, 4 threads, about 420 sessions | - | 0 |
| `SoftwareGate` (below) | 300 | 0 |

A vectored exception handler in a temporary probe printed the fault of one crash: a write access violation at `d3d10warp.dll + 0xa842f` on an unnamed WARP worker thread, in WARP's own render path (frames `+0xa6cde`, `+0xa6905`, `+0xa6741`, `+0x161c83`, `+0x95388`, `+0x950b8`, then thread start), while all four test threads held their own devices and were inside `submit`. The creation-only lock did not help, so the crash is not in device creation: it is WARP's multithreaded rasteriser corrupting memory when several devices of one process render at once. CI runs `terrain_relief` with `--test-threads=1`, which is why it never showed there.

## Decision

`WgpuBackend` software offscreen backends hold a process-wide gate (`SoftwareGate`, a mutex and condition variable, reentrant for the thread that holds it) from creation to drop: only one software device exists in a process at a time; other threads wait; a thread that already holds the gate may create more. Hardware and windowed backends are unaffected.

## Consequences

- Tests that use the software adapter now run one at a time inside a test process, whatever `--test-threads` says. A software-adapter test suite is slower under parallel threads; total work is the same.
- The exact WARP internal fault (a race in the JIT or in shared state of its worker pool) is not identified; the evidence is the stack above and the before and after counts. An upstream report would carry the probe stack, WARP version 10.0.26100.9711 and the observation that two devices rendering at the same time in one process are enough.
- A crash rate near 3 % means 300 launches without a failure is strong (a 0.01 % chance if the rate were unchanged), not a proof.
- A backend moved to another thread keeps the gate but the original thread's re-entry rights end with its own backends; nothing in the repository does this.
