# Project Retrospective

*A living document updated after each milestone. Lessons feed forward into future planning.*

## Milestone: v1.2 - Planet Generator

**Shipped:** 2026-12-06
**Phases:** 4 | **Plans:** 18

### What Was Built
- Seeded `PlanetProfile::from_seed` with golden tests and ADR-0033
- `--planet-seed` / `--archetype` selection and an offscreen review routine
- Rocky airless, desert and ice archetypes with crater and ridge layers

### What Worked
- Profile and goldens first with no rendering, then one archetype at a time reviewed from offscreen images
- Later archetypes did not regress earlier goldens

### What Was Inefficient
- Phases 18-21 shipped without Nyquist VALIDATION files and 19-21 without code review
- Image goldens are per-machine, so only the CPU hash golden is portable

### Patterns Established
- Archetype = profile row + palette column + terrain layers, reviewed offscreen before the next one

### Key Lessons
1. Run the hosted Linux/macOS golden check before closing a determinism requirement.
2. Keep specialised additions out of `crates/`; the one ice specular exception needed extra gate tests.

### Cost Observations
- Not recorded for this milestone.

---

## Milestone: v1.3 - Renderer foundations

**Shipped:** 2026-12-06
**Phases:** 3 | **Plans:** 15

### What Was Built
- Render graph with 13 declared passes, lifetimes, flags and per-pass GPU timing (ADR-0034)
- Capability negotiation, compute framework, parity harness and timestamp profiler with CPU fallback (ADR-0035)
- Instancing, GPU cull to indirect draws, benchmarked multi-draw (left off), HZB occlusion, 100k instances in one draw (ADR-0036)

### What Worked
- Bit-exact baselines captured before touching `src`, re-run after every migration; no golden moved through three phases
- Benchmark before default: multi-draw was measured and left unused
- Executor rendered and viewed PNGs before closing each phase

### What Was Inefficient
- GRAPH-02 pooling and PROF-01 internals were left partial to protect goldens, so two requirements close partial
- Goldens are exact hashes from one machine; the windowed example was never run
- No VALIDATION.md or code review for phases 22-24, and SUMMARY files without requirements-completed frontmatter weaken the 3-source audit
- Phase 24 planned without researcher and plan-checker agents

### Patterns Established
- Parity harness: seeded CPU function vs GPU twin on the software adapter with a tolerance table
- Every GPU path off by default, with a CPU fallback and an all-optional-features-off device test

### Key Lessons
1. Do not tick a requirement whose realisation is partial; mark it partial and name the follow-up.
2. Write requirements-completed frontmatter in SUMMARY files so the audit's third source is real.
3. Run the windowed example once before closing a phase that adds flags to it.

### Cost Observations
- Not recorded for this milestone.

---

## Milestone: v1.4 - Lighting and atmosphere

**Shipped:** 2026-12-06
**Phases:** 4 | **Plans:** 23

### What Was Built
- Light model, cascaded and contact shadows, planetary sun and shadow feed (ADR-0037)
- Clustered lights in compute, shadowed local lights, GTAO and baked probe ambient (ADR-0038, ADR-0039)
- TAA with upscaling, weighted blended OIT, tone-map, LUT grade and auto-exposure (ADR-0040, ADR-0041)
- Generic atmosphere with compute tables, aerial perspective and froxel fog (ADR-0042, ADR-0043)

### What Worked
- Every pass flagged, timed and off by default, with a CPU twin or reference; existing goldens stayed unchanged through four phases
- Executors rendered and viewed PNGs before closing requirements
- Two requirements were marked partial in the verification instead of being ticked

### What Was Inefficient
- The new HDR and compute GPU tests skip on CI software and paravirtual adapters, so only the local GPU runs them
- Review was on synthetic scenes (edges, pillars, one AO scene); the sky-view table was built but never consumed; fog and atmosphere never rendered together
- Still no VALIDATION.md, code review or SUMMARY frontmatter for phases 25-28 (same gap as v1.3); the CI-skip fixes for the instancing test were bolted on mid-milestone
- `gsd-sdk query milestone.complete` produced wrong counts and accomplishments again and had to be rewritten by hand

### Patterns Established
- Pass chain per feature: CPU reference, compute or shader twin, parity test on the software adapter, flag, per-pass timing, ADR
- Verification table names limits next to each requirement so the audit can mark partial honestly

### Key Lessons
1. Add a CI hardware lane or a software-adapter variant before adding GPU tests that skip there; otherwise the gate is local only.
2. Do not build a table nobody reads; wire a consumer or leave it out until one exists.
3. Render the combined case (fog over sky, AO with lit pass) once before ticking the composition requirement.
4. Write SUMMARY frontmatter at execution time; two milestones in a row lack it.

### Cost Observations
- Not recorded for this milestone.

---

## Milestone: v1.5 - GPU generation and streaming

**Shipped:** 2026-12-08
**Phases:** 4 | **Plans:** 20

### What Was Built
- Versioned GPU-decodable tile payload, decode kernel and slot residency in the compute framework (ADR-0044)
- GPU terrain detail and normals kernel with a parity table and a recorded benchmark verdict (ADR-0045)
- GPU colour synthesis from one shared rule table, per-adapter output format, generic tile-array API (ADR-0046)
- Non-blocking promotion-on-ready streaming stage, hitch and latency harness, flags and parity gate (ADR-0047)

### What Worked
- CPU stays the truth: goldens, caches and collision were unchanged across all four phases
- Measuring before defaulting: the benchmark and hitch harness gave an honest "no win" and all paths stayed off
- A pinned wait-count guard and fake-host tests proved the no-blocking rule without needing a GPU
- Parity table with SKIP-path checking kept skipped tests from reading as passes

### What Was Inefficient
- The milestone goal (fewer hitches, lower worker cost) was not met: the CPU still builds every cell, so the GPU only rewrites vertices after a fence
- Three consumers were left unbuilt: decode in the cell path, colour in the draw path, morph targets and uv on the GPU; kernels exist with nothing reading them (same lesson as the v1.4 sky-view table)
- Phase 30 closed with one-line SUMMARY files and no VERIFICATION.md; still no VALIDATION.md, code review or SUMMARY frontmatter
- WARP skips detail parity and CI cannot run the hardware tests, so the parity evidence is a local run
- `gsd-sdk query milestone.complete` gives wrong stats, so this entry was written by hand again

### Patterns Established
- Kernel family template: CPU twin, per-field tolerance table, parity test with a SKIP path, named dispatch timing, row in the parity table
- Non-blocking GPU work: submit a budgeted batch, poll the fence each frame, promote only when ready, fall back to CPU on loss
- Flag defaults decided by a recorded verdict, not by feasibility

### Key Lessons
1. Plan the consumer with the producer; a kernel with no reader cannot win an end-to-end benchmark.
2. Check that the CPU work a GPU path replaces is actually removed, or the best case is parity.
3. Write a VERIFICATION.md for every phase, including ones whose evidence lives in an ADR.
4. Put a hardware lane in CI before relying on hardware-only parity tests.

### Cost Observations
- Not recorded for this milestone.

---

## Milestone: v1.6 - GPU cell completion and debt cleanup

**Shipped:** 2026-12-10
**Phases:** 3 | **Plans:** 11

### What Was Built
- Pack-scatter kernel and colour promotion into the drawn vertex buffer, mesh-level pair comparison, reviewed renders (ADR-0048)
- Cell kernel for uv and geomorph targets with exact CPU twins and a whole-vertex-buffer ledger (ADR-0049)
- Phase 30 VERIFICATION.md and SUMMARYs; row-selectable end-to-end bench; slow suites run in release; verdict ADR-0050

### What Worked
- Consumers planned with producers: colour now has a draw consumer and a pair test, which v1.5 lacked
- Word-by-word vertex buffer comparison made "GPU-built" a checkable claim
- Measuring one process per row gave CPU time and working set without new timers; two passes agreed within noise
- Running the slow suites in release (one crate at a time, `target/release` deleted afterwards) was cheap and found no failure

### What Was Inefficient
- The core promise (remove CPU work) was not met again: the worker still builds the CPU mesh, so GPU rows are equal or slower; this was known after Phase 34 and Phase 35 only confirmed it
- CELL-03 and CELL-04 stayed partial; decode still has no consumer because the pack does not store the payload
- No per-thread worker timer, so worker CPU time is a difference of process times
- Handover suites use the null backend, so they say nothing about the GPU data
- `gsd-sdk query milestone.complete` was again not used; entry written by hand

### Patterns Established
- Row-per-process measurement with a driver script for CPU time and peak working set
- A verdict ADR that records numbers, the default decision and what a win would need

### Key Lessons
1. A GPU path that only rewrites data after the CPU already built it cannot beat the CPU path; the next milestone must delete CPU work, not add kernels.
2. Put a per-thread timer in the harness before measuring worker cost.
3. Make the handover and golden suites runnable against the GPU path on hardware, or state that they are CPU-only.

### Cost Observations
- Not recorded for this milestone.

---

## Milestone: v1.7 - Engine foundations

**Shipped:** 2026-12-11
**Phases:** 5 | **Plans:** 10

### What Was Built
- Job counter, helping wait, ordered map and stats (ADR-0051); typed events and stage order (ADR-0052); input actions (ADR-0053)
- Panic hook, crash report, CPU memory counters, error policy and an allocation baseline (ADR-0054)
- Span ring, call-tree aggregation and a debug-ui profiler section with a measured cost (ADR-0055)

### What Worked
- Small value types with tests first and a documented limit each: no phase needed more than two plans and none added a dependency
- Pinning the flight trace bit for bit before moving it onto action maps made the port safe
- Measuring the cost in the same phase (queue 1 percent of a world update, span 68 ns off and 248 ns on) turned "cheap" into a number
- Subprocess tests for the panic hook found real re-entrancy and lock hazards early

### What Was Inefficient
- Two requirements ended partial because the wording promised more than the first slice (jobs memory, render passes as spans); the requirement text should have named the slice
- Events and actions are separate: nothing posts input to the event queues, so the two foundations do not yet meet
- Static span names rule out per-pass spans; this was only found while wiring the emitters
- No VALIDATION.md or code review again; slow planetary suites were not run because the milestone touched almost no planetary code
- `gsd-sdk query milestone.complete` was again not used; entry written by hand

### Patterns Established
- Opt-in switch by environment variable plus a snapshot builder (`.cpu_memory()`, `.profiler()`) so apps choose what the overlay shows
- Each foundation gets an ADR with a Consequences section listing what it does not do, mirrored in `docs/limitations.md`

### Key Lessons
1. Write requirements for the slice that will ship; a partial tick is cheap but avoidable.
2. Check API constraints of the emitter side (static names) before promising a view of it.
3. Build the consumer link (input to events, jobs to memory) in the next milestone, or the foundations stay islands.

### Cost Observations
- Not recorded for this milestone.

---

## Milestone: v1.8 - Content and tooling

**Shipped:** 2026-12-11
**Phases:** 4 | **Plans:** 6

### What Was Built
- Runtime variable registry, layers and command interpreter (ADR-0056); shader hot reload with validation, error-scope swap and overlay notes (ADR-0057)
- Versioned scene file with exact round trip and typed errors (ADR-0058); asset dependency graph with lifetime classes and post-load hook (ADR-0059)

### What Worked
- Requirements were written for the slice that would ship, so none ended partial (the v1.7 lesson applied)
- Decisions that would have grown the scope (console widget, derive schema, residency wiring, cook tool) were written down as limits instead
- One or two plans per phase, no new dependency, each phase with an ADR whose Consequences list what it does not do

### What Was Inefficient
- Disk pressure meant phases 43 and 44 ran only targeted crate tests; no full-workspace run at close
- Still no VALIDATION.md or code review for any phase (third milestone in a row)
- The four features have no consumer yet: scene refs, asset graph and residency are three islands; shader reload covers only single-file compute kernels
- The shader watcher path to the overlay was never run in a live window; the GPU swap test skips on software adapters
- `gsd-sdk query milestone.complete` not used again; archive written by hand

### Patterns Established
- A verification table row says "passed" only with a named test; limits sit beside it in the same file
- Plain-value formats first, derive-based schema decided after a consumer exists

### Key Lessons
1. Wire the next milestone's first phase to connect existing islands (scene refs to graph to residency, input to events) before adding new ones.
2. Schedule a full-workspace run and a code review explicitly; they are skipped whenever the disk or the clock is tight.
3. A hot-reload feature needs one live end-to-end run to count as verified.

### Cost Observations
- Not recorded for this milestone.

---

## Milestone: v1.9 - Quality and material lab

**Shipped:** 2026-12-12
**Phases:** 7 | **Plans:** 7

### What Was Built
- Material files, sheet renderer (CPU and GPU) with goldens and a live viewer, GLB models, asset and scene wiring, render-pipeline hot reload (ADR-0060 to ADR-0065)
- A code review and VALIDATION files for the v1.7 and v1.8 phases, with three real bugs and several hardening gaps fixed

### What Worked
- Finally scheduling the review paid for itself: the shader-reload bug (a failed first edit disabled reload for the session) and the zero-rotation NaN were invisible to every earlier test because each earlier test started with a good edit or a sane transform
- Two reviewers in parallel with a fixed finding format (trigger, fix, regression test) made triage fast; re-checking each finding against the code before fixing kept false positives out
- Root-causing the WARP divergence (FXC folds a wrap compare) instead of skipping the test

### What Was Inefficient
- The review came last, so ADRs and limitations had drifted behind phases 49 and 50; several statements were stale again
- `gsd-sdk query commit` takes `--help` as a commit message and committed staged review files under that message; undone locally with a soft reset
- No full-workspace run again (disk)

### Patterns Established
- Hot-reload and watcher tests must start with a bad edit, not only end with one
- Untrusted-text parsers get a size cap and one validation path shared by every entry point (from_ron and Deserialize)

### Key Lessons
1. Review code before the next milestone builds on it; cost was one day and found bugs that would have surfaced as "reload stopped working".
2. A validation hook that exists only on one constructor (from_ron) is not validation.
3. Update ADRs when a later phase closes their gap, not at the next review.

### Cost Observations
- Not recorded for this milestone.

---

## Milestone: v1.13 - Pool game: force and prediction

**Shipped:** 2026-12-13
**Phases:** 3 | **Plans:** 3

### What Was Built
- A power meter, readout, fine and coarse control and mouse pull-back; a shot predictor on a clone of the game with the real solver, drawn two interactions deep (ADR-0084 to ADR-0086)

### What Worked
- Predicting by running the same `strike` and `step` on a clone made "the prediction is the shot" a bit-for-bit test instead of a tolerance
- Looking at the pictures found a "cut" that was a full hit, a "bank" into a pocket jaw, and lines too thin to read

### What Was Inefficient
- The first predictor looked at contacts after the step and reported the first contact 130 steps late; a collision can start and end inside one step, so the world needed a contact log
- Software-adapter window tests take minutes in a run

### Lessons
- When the observer cannot see the event in the state after a step, add an observation hook to the stepper rather than infer the event
- A test scene meant to show a cut must be checked to be a cut (compute the aim from the cut offset)

---

## Milestone: v1.12 - Pool game: look and play

**Shipped:** 2026-12-13
**Phases:** 4 | **Plans:** 4

### What Was Built
- PBR in the lit path with a CPU reference and parity test, a pool look built on it, a cue with aiming, ball in hand and recorded sessions (ADR-0080 to ADR-0083)

### What Worked
- Rendering PNGs and looking found a mirrored normal-map tangent (the parity test caught the number, the picture showed why), an overexposed flat felt, and wrong memory numbers in an ADR
- Making a strike and a placement plain data meant a played game needed no new replay machinery

### What Was Inefficient
- A full disk (a 116 GB target dir) stopped a build mid-phase; incremental builds are now off for long runs

### Lessons
- A window's look has no golden here; say so in the gate doc rather than imply coverage

---

## Milestone: v1.11 - Physics foundations

**Shipped:** 2026-12-12
**Phases:** 6 | **Plans:** 6

### What Was Built
- A deterministic physics extension, a pool table demonstration with pictures and a live window, and replay, picture and cost gates (ADR-0073 to ADR-0079)

### What Worked
- Reading the rendered PNGs after each change found a corner-pocket mouth that rejected most shots, an inverted sphere winding and a camera that cut off a scene; numbers alone showed none of it
- Hash-per-step replay traces turned determinism into a file diff, and the controls proved each parameter is covered

### What Was Inefficient
- The first design of the allocation check ran into the workspace-wide `unsafe` ban; moving the counter into the spike's library fixed it late
- A 26 s golden in debug nearly pushed it out of `cargo test`; an optimised dev profile solved it without skipping

### Key Lessons
1. A gate is only worth what its negative controls reject; write the controls first.
2. Keep ball identity out of the hash and record it separately in the trace.

## Milestone: v1.10 - Material lab II: photographic materials

**Shipped:** 2026-12-12
**Phases:** 6 | **Plans:** 6

### What Was Built
- An importer and nine real CC0 scans, a 3x3 reference sheet with presets, labels and a live switcher, a threaded CPU renderer with a BVH, mips, AO and procedural image-based lighting, deep parallax with self-shadow and true displacement, sinusoidal poles, metered exposure, and a visual regression gate with negative controls (ADR-0066 to ADR-0072)

### What Worked
- Refusing the 32-level GPU tolerance of Phase 53: measuring the CPU against itself under a one-ulp camera change showed the twin itself was unstable on edge samples, and the integer coverage test fixed both renderers at once instead of hiding the gap
- Every new feature was opt-in with the old behaviour as the default, so the older goldens never moved and the parity tests kept their strict bound; the shipped sheet turns the new things on and has its own golden
- Rendering the sheet and reading the PNG after each feature (two exposure tunings, the studio environment, plaster detail) found problems no number showed
- Negative controls inside the gate: the first control (exposure +3 percent) passed, which exposed that the sheet meters its exposure, rather than a bound being loosened

### What Was Inefficient
- The scans are 512 px because the GPU pass has one 128 MiB texel binding; the 1K-2K goal of the milestone needs a packing or multi-binding change that was not scheduled
- No review or VALIDATION for 52-57; no full-workspace test run (disk) and nothing pushed, so Linux and CI results are still unknown
- Hardware parity was measured on one adapter only

### Patterns Established
- A new shading feature is a sheet field plus a per-material override, a flag, a `lab.*` variable, a `set_option` name, a WGSL constant mirrored by a test, and a parity variant in `gpu_lab`
- Where a tolerance cannot be zero, find the pixel and show the CPU flips on it alone (camera one ulp) before writing the bound down

### Key Lessons
1. A parity tolerance is a claim; measure the reference against itself first and fix the reference if it is unstable.
2. A gate is only worth what its negative controls prove; write the controls first and let a passing control fail the build.
3. Metering and other self-normalising features cancel simple controls; pick controls that change content, not scale.

### Cost Observations
- Not recorded for this milestone.

---

## Milestone: v1.14 - Scripting and material simulation

**Shipped:** 2026-12-13
**Phases:** 6 | **Plans:** 6

### What Was Built
- A Rhai script layer with a budget counted in operations, typed errors with file and line, and hot reload that keeps state; a host layer under `apps/`; a scripted pool game and a scene script
- A surface library that drives physics and look, per-body wet, worn and hot state, and breakable glass and ceramic
- Picture gates with negative controls, a window test on the software adapter, documentation tests

### What Worked
- Buffering a script's changes as commands applied after an `Ok` call made rollback, tracing and replay one mechanism
- Putting state in one place (`this`) let hot reload keep a running game
- Looking at the pictures found real problems: samples taken after everything stopped moving, a glowing body that kept its white colour, shards that broke again

### What Was Inefficient
- The first window test used all the memory of the machine (an offscreen adapter with no present queues frames without bound) and was killed before it showed why; a probe with and without readback found it in minutes
- A test that waited for the phase to leave Rolling never returned because the autoplaying script struck the next shot in the same frame

### Patterns Established
- Decide shot or step boundaries from counts (shots played), not from phase edges
- A gate's scripts and temp files get one directory per call when tests run on parallel threads
- Test dependencies and documentation against the source (flags, function names, env vars)

### Key Lessons
1. A golden that depends on which test ran concurrently is not a golden: isolate every input of a rendering helper.
2. When a physical result looks wrong (a ball hopping higher than it fell), reproduce it in the bare engine before deciding where the bug is, and record it as a limit if it is the engine's.
3. Pick controls that change content, then run them on the first golden; all 21 were rejected the first time, and that was checked on the contact sheet too.

### Cost Observations
- Not recorded for this milestone.

---

## Milestone: v1.15 - Debt paydown and in-scene text

**Shipped:** 2026-12-13
**Phases:** 6 | **Plans:** 6

### What Was Built
- A solver fix for the 60 Hz hop, ball-ball torsion, a first-contact record and wrong-ball fouls in the scripted pool
- A built-in text path (CPU twin, GPU pass, labels in the SDK) used by the pool window, and text input with a runtime console
- A software-adapter audit, CI enforcement, and a root-caused and fixed WARP crash

### What Worked
- Reproducing the hop in the bare engine first (`tests/hop.rs`) showed the cause in one afternoon: the rebound used the closing speed after the substep's gravity
- Keeping the original expression bit-exact where nothing changes meant only the contacts with gravity along the normal moved the goldens
- Counting crashes over cold launches (3 in 100, then 0 in 300) turned a vague "WARP sometimes crashes" into a decision

### What Was Inefficient
- An algebraically equivalent rewrite of the restitution impulse changed rounding and made every golden chaotic; it had to be reverted
- A creation-only lock for the WARP crash was a plausible fix that failed (4 in 200); the faulting stack (a WARP worker thread while four devices rendered) was what pointed at concurrent rendering
- Long runs (320 s for the planet baseline, 8 minutes for loops) needed to run in the background with the next edits prepared meanwhile

### Patterns Established
- A guess at a root cause is tested with failure counts before and after, at least three times the baseline count
- A bit-exact hash holds for one adapter only; on other adapters the test checks a relation (cull equals cull) instead of skipping
- A GPU path equals its CPU twin byte for byte when it uses integer scales, textureLoad and no blending

### Key Lessons
1. "X crashes here" in a comment is a claim with an expiry date: rerun it, enforce what passes, root-cause what does not.
2. A crash that needs a cold process and concurrency does not show in warm in-process loops; reproduce the way the failure happens.
3. Do not widen a tolerance to hide a changed result: change one thing, find which goldens moved and why.

### Cost Observations
- Not recorded for this milestone.

---

## Milestone: v1.16 - Demonstration foundations

**Shipped:** 2026-12-14
**Phases:** 7 | **Plans:** 7

### What Was Built
- Instance scatter, foliage meshes and mesh level of detail for a meadow of about 9000 instances
- Image-based lighting and glTF PBR import (maps, factors, emissive) in the lit path
- A water plane in the post chain and asset sidecars with licences and a content note

### What Worked
- Building the CPU function first and comparing the GPU against it per pixel found small mistakes at once (a missing emissive term, a rounding rule for the refracted tap)
- Looking at each picture before calling it done caught inverted foliage bands, moire in the pond and a foam band wider than the shore
- Comparing an imported glTF with the same maps handed to the engine by hand turned "the import keeps the maps" into one number

### What Was Inefficient
- The `sdk_only` guard failed from Phase 84 to the gate because only the new tests were run in between; a full run per phase would have found it the same day
- Whole-workspace suites with software-adapter tests take more than 20 minutes; they had to run in the background while documents were written

### Patterns Established
- Per-frame inputs that depend on the app (camera height, time) are explicit settings, never a clock or hidden state
- A pass that reads what it writes copies the target first and reads integer texels, so its CPU twin is exact
- Licence records live next to the asset and a test fails when one is missing

### Key Lessons
1. Run the guard tests of the crate (dependency and root checks) after every phase, not only the tests you wrote.
2. A claim in an ADR about another component ("the null backend errors") is a claim to check by reading it.
3. Tuning a look is allowed; tuning a tolerance is not: the parity limits stayed and the pictures were changed.

### Cost Observations
- Not recorded for this milestone.

---

## Milestone: v1.17 - German village demonstration

**Shipped:** 2026-12-14
**Phases:** 7 | **Plans:** 7

### What Was Built
- A procedural building kit and a village layout rendered by a headless and a live program
- A firelit tavern interior, wet, snow and char states, a script-driven game room, animated props and a camera tour

### What Worked
- Rendering every shot and reading it caught problems no test would: a chimney filling the hearth, every house lit as if it had a hearth, an interior as bright as the street
- Pure functions of explicit time (animation, tour, flicker) made pictures reproducible and tests small
- Reusing the scripted-demos host meant the physics game needed a script and a drawing adapter, not a new simulation

### What Was Inefficient
- Debug renders take 20 to 30 s each and the software adapter takes minutes per picture, so a full software run of the GPU tests had to be abandoned locally
- A search-and-replace hit the wrong match twice because two arms of a `match` looked alike; reading the result back caught it

### Patterns Established
- A demo is an app under `apps/` with a headless mode that writes pictures and a test that names every flag in the usage document
- Shots are named camera setups, and a `--time` flag shows any instant

### Key Lessons
1. Make a camera or layout error visible by looking, then fix the cause (the tour spline overshoot, the chimney, the lamps) before touching a threshold.
2. A repeat-render test needs to know the adapter: the software adapter is bit exact, a hardware GPU may not be for blended transparency.
3. Time the long suites before relying on them: software-adapter GPU tests of eight renders are not a local gate.

### Cost Observations
- Not recorded for this milestone.

---

## Cross-Milestone Trends

### Process Evolution

| Milestone | Sessions | Phases | Key Change |
|-----------|----------|--------|------------|
| v1.2 | n/a | 4 | Offscreen image review per archetype |
| v1.3 | n/a | 3 | Bit-exact baselines before each migration; partial requirements marked partial |
| v1.4 | n/a | 4 | CPU reference plus flag plus timing plus ADR per pass; limits stated in the verification table |
| v1.5 | n/a | 4 | Recorded verdict decides each GPU default; non-blocking promotion-on-ready; parity table with SKIP checks |
| v1.6 | n/a | 3 | Consumer planned with producer; whole-buffer word comparison; one-process-per-row measurement and a verdict ADR |
| v1.7 | n/a | 5 | Small tested value types with a measured cost and a written limit each; opt-in switch plus snapshot builder |
| v1.8 | n/a | 4 | Requirements worded for the shipped slice (no partial ticks); limits recorded as ADR Consequences; features still islands |
| v1.9 | n/a | 7 | Islands wired (assets, scenes, hot reload) and consumed by a lab; review and VALIDATION finally done, with real bugs found |
| v1.10 | n/a | 6 | Opt-in features with old behaviour as default; measured noise floors instead of loosened bounds; a visual gate with negative controls |
| v1.11 | n/a | 6 | Replay traces and a picture gate with negative controls; looked at every picture; benches recorded not asserted |
| v1.12 | n/a | 4 | Extended the engine's lit path instead of promoting lab code; played input is data, so sessions reuse the replay gate |
| v1.13 | n/a | 3 | Prediction runs the real solver on a clone, so equality with the played shot is a bit-for-bit test; an observation hook instead of inference |
| v1.14 | n/a | 6 | Script changes as buffered commands (one mechanism for rollback, trace and replay); gates and docs tested against the source |
| v1.15 | n/a | 6 | Failure counts before and after every guessed fix; stale claims rerun and enforced; GPU path equals CPU twin byte for byte |
| v1.16 | n/a | 7 | CPU twin per GPU path compared per pixel; every picture looked at and the look tuned, not the tolerance; crate guard tests run each phase |
| v1.17 | n/a | 7 | Every shot rendered and read; time explicit everywhere; one flag-and-doc test per app |
| v1.19 | n/a | 4 | Assets fetched, looked at and the unused ones dropped; tint, scale and tone map chosen from rendered pictures against the references (Hable filmic was tried and rejected); decode cache added after a 16-minute test run |
| v1.20 | n/a | 5 | Cameras audited by a test before light was tuned; a physical sky that would not go blue was art-directed in one documented function instead of fought with settings; a motion test that failed because a camera moved was fixed by choosing a shot that shows motion, not by a lower threshold |
| v1.22 | n/a | 4 | Masked shadows, SSR and shafts each got a CPU twin and a parity row; a dusk shot was rendered before choosing a radial pass over the froxel fog; an SSR self-hit and a step-over were root-caused (start offset, crossing bisection) rather than hidden by a tolerance; GPU test helpers were factored into one `test_util` module |
| v1.21 | n/a | 5 | A missing feature (clouds) was traced to its cause (the cover map's pole overhead) by a throwaway shader rotation before any fix; the first depth-of-field strength was judged on rendered pictures and halved; geometry tests that failed after the new layout were fixed by changing the geometry, not the tests |
| v1.23 | n/a | 5 | Rings on arch faces traced to per-sliver UV origins and fixed in the mesh builder, not hidden with a tile size; a first cloud threshold rendered an empty sky and was tuned from pictures; each shader change got a twin and a parity row |
| v1.24 | n/a | 5 | A sack heap filling the first frame of a shot was fixed in the generator (the first view is kept clear and the lens test asks per shot) instead of moving the camera; puddles that hung in the air or vanished were traced to the paving being a flat strip between its edges, fixed by lifting to the highest ground under each puddle plus 8.5 cm; weathering decals that sat inside the stone footing were moved off its plane after the picture showed them missing |
| v1.25 | n/a | 4 | The v1.24 weathering was reopened because it was geometry, not a mask: the first plan (a shader mask) was dropped after checking what the lit path can know, and the mask was baked where the building, its yaw and its ground are known; first bakes put brick everywhere and wall-wide streaks looked like corrugation, both retuned from pictures; flowers first read as a garden and tufts were invisible at their old density, both fixed from renders |
| v1.26 | n/a | 4 | The dark forest was first blamed on haze; changing the aerial strength did nothing, and the needle texture's albedo (0.04 to 0.13 per channel) was the cause; a cloud shear of 1.5 smeared the sky and a taller layer greyed it, both cut after looking; the castle was a wall surface without weathering, so it joined the wall bake instead of getting another tint |
| v1.27 | n/a | 4 | A first upper deck read from the map at a shifted longitude drew nothing (that sky has no weather there), the next covered everything; the cover was made mostly noise-shaped and tuned from pictures; two castle footings (wide flare, three tiers) looked worse than the plain one and were cut after rendering |
| v1.28 | n/a | 4 | The cool forest was traced by rendering the same view with the aerial perspective and the sky boost switched off one at a time and sampling far-forest hue (160, 147 and 133): the boost on the sun's irradiance, meant for the sky, also doubled the in-scatter over the land; the fix is a defaulted field and a planet flight showed byte-identical frames. A cone-shaped talus first made the hill a bare dome (the tree slope limit rejected every tree), and a vine row picked by the height fraction had been choosing risers, not treads; both were found by looking and then by a test of level ground |
| v1.29 | n/a | 4 | Cloud shadows first showed nothing: stripe and colour overrides in the shaders proved the mask mapped correctly and that the default sun ray crosses almost no cloud (the visible clouds were the upper deck), so the upper deck was added to the march and the gallery uses azimuth 100. Vine rows were rebuilt as contour chains; a rows-per-tread test and a measured profile of one column found why one row fitted per tread. The crag's rock texture was not attempted |
| v1.30 | n/a | 4 | The cloud shadow was invisible because the sun ray crossed no cloud at drift phase 0, found by sweeping the phase and measuring the share of the picture the shadow changes (0 up to 250000, 57 percent at 450000); the first rock bakes read as cobbles and masonry and were retuned from renders; wind was carried in two existing uniforms to avoid touching 53 draw literals |
| v1.18 | n/a | 6 | Rejected output redone against reference photographs; a tolerance was root-caused by bisecting the renderer path (OIT off, 1 puff, 3 puffs, f32) instead of kept |

## Milestone: v1.31 Village photorealism, seventh pass

Looking at renders found two root causes no earlier pass saw: lawns inside the town terrace never grew (the placement mask), and the wall bake never ran with photographic sets (map sizes differed), so chipped plaster had not been drawn since v1.25. Fixing causes beat tuning: the first horizon ring was buried in navy hills and needed halving. Lesson: measure that a bake or mask runs at all before tuning its parameters.

## Milestone: v1.32 Village photorealism, eighth pass

The frosted firs were first suspected to be the v1.31 cyan sky and the haze; switching each off one at a time changed the firs by 2 levels, and zeroing the albedo still left a blue colour, which proved a reflection: roughness-aware Fresnel on a rough 0.7 foliage map. Lesson: when a colour does not move with the suspected input, zero the albedo and see what is left. A gallery run died once on a shot while another cargo job ran; it passed alone. The first plaster paint kept the photograph's grey cast, and the courtyard stayed grey until the paint was made warm enough to survive a blue ambient.

## Milestone: v1.33 Village architecture and waterside

The first placement of the arch (13 m of wings, the stair on the east) was wrong in a way no picture was needed to find: the existing footprint-overlap test named the two houses it hit, and the lens test named the camera it swallowed. Putting new structures in `world::buildings()` as `Kind` entries bought those tests for free; that is the pattern to keep. Solid cube clumps for roses rendered as black boxes at the first look; looking before the gallery run (three throwaway renders) cost a minute each and saved a full regeneration. Waiting for a 40 minute workspace test with only polling loops is expensive in calls; one monitor on the log's EXIT line is enough. Skipped by design: the brief listed twelve items and asked to finish fewer well, so ground detail, plaster, peak and scaffolding stay open.

### Top Lessons (Verified Across Milestones)

1. Accepting tech debt at close works only if it is written down; each milestone audit has carried items forward.

## Milestone: v1.34 Village streets and ground

The footprint test again paid for itself: it found that the existing mill lane already clipped a house corner, a fault no picture had shown. Finding the slope by walking the lane over the height field (cached, since `buildings()` runs per query) removed the coordinates the v1.33 jetty needed. Throwaway renders found two cameras inside houses before the gallery run. Moss as leaf patches reads as ivy clumps: the kit has no light green surface, and a real moss needs a surface of its own or a ground mask in the shader (a CPU twin and a parity row). A peak crease finer than the far ring's cell (about 400 m) cannot show; the first one at 520 m did not.

## Milestone: v1.35 Village water, snow and ground

The water stripes were assumed to be aliasing; the first fix, a footprint band limit, changed nothing in the picture, and arithmetic (a 0.9 m wave over 0.1 m pixels) showed the waves were resolved: the spectrum, three near-equal slopes, was the cause. Lesson: compute whether the signal is resolvable before adding a filter. The band limit stayed (off by default, twinned) because far water does need it. Moss needed three things at once (a surface of its own, a continuous mesh, and a grass-free strip), each found by looking; the first moss view was inside the grass. Snow by face needed no shader because the horizon colour is vertex data.

## Milestone: v1.36 Frame profiler and culling

Five milestones had dressed the village without once measuring a frame; the first profile (60 ms of GPU, 30 of it local shadows) showed the cost was not the content but drawing everything into every shadow layer. Culling the layers cut GPU time by 2.8x, but culling by item did nothing until the large meshes were split into cells: a bounding sphere over a whole terrain is never outside any view. The exact-equality test paid for itself again: it caught two passes sharing uniform slots, a bug no picture showed and one that had made the first cascade timings look 8 ms too good. An unbounded offscreen queue exhausted device memory at 300 frames, so the benchmark syncs every 8. Lesson: measure the target machine before dressing; and a timing taken before a correctness fix is not a result. 60 fps is still ahead: cascades, fragment cost and CPU submit are next, then the anti-tiling that was not attempted.

## Milestone: v1.37 Frame budget and anti-tiling

The first re-profile of v1.36 was invalid: a dev build costs 51 ms of wgpu submit alone, and the recorded numbers were release. Shader bisection (skipping whole stages) found the cost in light evaluation, not the sun shadow, and caches of static shadow layers gave the biggest single gains (cascades 10.8 to 3 ms, 2800 local-tile draws). Lesson: build the baseline in the profile the numbers came from, and bisect by removing stages before optimising any. Anti-tiling needed little code once the hex read was explicit-gradient; a viewed before/after pair is what showed it worked.

## Milestone: v1.38 Building relief and contact light

The engine's AO pass had been in the engine for twelve milestones and the village never turned it on; the first picture with it did more for the walls than any geometry. A fixed-cost loop (49 unrolled denoise taps whatever the radius) hid 0.36 ms: the profile row, not the picture, found it. Relief of a few centimetres reads as texture at street distance, so form needs depth in the tens of centimetres, which this milestone did not attempt. Lesson: check which existing engine features a demo has left off before building new ones, and judge geometry at the distance the viewer sees it.

## Milestone: v1.39 Bay windows, hips, bulging walls and bounce light

Two earlier "not done" notes turned out to be one-line causes: the kit already had hips, dormers, oriels and a warp, but chosen for a tenth of the houses, and the warp could not bow a wall because a wall quad has four vertices; the probe volume was ADR-0151's reason for no bounce and each objection was a small change (an additive mode with a fade, a higher cap, a baker that sees surfaces). Cutting the mesh at its edges by length alone keeps faces that meet joined without a shared index. A physically right bounce is a few per cent of the sky: the strength default is a taste setting and the audit says so. Lesson: before listing a feature as missing, look at what the kit already builds and why it is rare, and measure an effect's size before promising it.

## Milestone: v1.40 Frame time, staggered cascades and the Zwerchhaus

Two plausible fixes were tried against a bisect and one of them (dropping casters under a texel) changed nothing: the bench said so in three minutes, and the arithmetic (grass 60 cm, texel 10 cm) would have said so before writing it. Skipping a whole stage in an experiment (instances out of the far cascades) located the cost better than any profile row. A bench run taken while another process used the GPU read 38.6 fps instead of 58: check `tasklist` before trusting a number, and run the baseline binary back to back (the same binary spread 54.7 to 58.9 fps across runs, so a 1080p claim needs more than one pair). Lesson: at 1080p this village is GPU-bound and CPU savings do not show; the next step is fewer triangles in the far cascades, not more caching.

## Milestone: v1.41 Start-up, first frame, grass levels and shadow level of detail

The 21 s start-up was mostly one accidental quadratic (a layout rebuilt per meadow query) plus single-threaded per-texel `powf`; a lap timer around phases found both in an hour, where guessing at "decode" would not have. The shadow level of detail built exactly as planned barely fired: the error bound of a coarse proxy is far above its real shadow difference, so the principled 6 px rule saved 0.5 % of triangles and a useful setting (96 px) had to be chosen by looking at diffs. And fewer triangles did not shorten the aerial instance draw. Lesson: measure what a draw is bound by (triangles, instances, fragments) before building a level-of-detail for it, and say plainly when a tolerance is empirical.

## Milestone: v1.42 Reference sheets: metallic x roughness matrix and procedural materials

The matrix looked right and was wrong: a white metal in a white furnace came out 0.86 at roughness 0.25, and a quick Monte Carlo of the lobe showed the geometry term losing half the light at grazing angles. Looking is not validation for a BRDF; an energy test is, and it took twenty lines. Fixing the ambient albedo exposed that a fit has to be checked against what divides by it (the old fit made the multiple-scattering factor 16 percent too bright at low roughness), and that a test at F0 = 1 is satisfied by any fit (the factor cancels it): the dielectric case caught the diffuse double count, and the half-metal case (which I first loosened to 0.6 to 1.03) was a real loss from the single-lobe shortcut: a loosened bound over a failing case is a bug report, not a tolerance. A second review pass caught the stated requirement (anti-tiling) I had filed as a limitation; the cheaper-looking answer was the wrong one. The WARP garbage after adding a four-call-site sampler cost two golden regenerations: regenerate goldens only after the parity test passes on the software adapter. Lesson: write the invariant (energy) as a test before tuning the picture, and test each invariant at a point where a wrong implementation would not cancel.

## Milestone: v1.43 The lit shader's lobes

The first village render with the new lobes came out brighter, not darker, which is the opposite of what an energy fix does and therefore a free bug report: the shadow of a local light scaled only the returned Lambert sum, so the specular and coat terms accumulated inside the light's evaluation had always leaked through the shadow, and the new diffuse accumulator joined them. Two of my tests proved less than I thought: the white furnace is 1 by algebra for any fit (it checks the weighting), and the GPU parity of a sphere failed by 3 levels in the highlights until I stopped comparing against the analytic sphere and evaluated the twin on the faceted mesh the rasteriser shades; the first answer, a whole-sphere mean for the smooth columns, would have hidden a wrong highlight (the advisor pointed it out). The real energy check is the numerical directional albedo of the direct lobe against the albedo the ambient term uses, and it also showed what the weights cannot do: a smooth dielectric at grazing views reflects up to 1.30 of what it receives because the diffuse weight is `1 - F(v.h)`, not the view albedo. Lesson: when a test is satisfied by any implementation, write the one that is not, and when a tolerance fails, find the quantity that is being compared wrongly before widening or averaging it away.

## Milestone: v1.44 Close-up quality control, plaster detail, plants, stones and a loading screen

Four milestones of wide shots and averages missed what the user saw in the first minute: flat walls, box plants, bricks without relief. Nothing in the process looked at a wall from half a metre, so the first job was a process that does. The colour bands were not quantisation (the first guess, and the detector says 0.0000): each triangle took its texture phase from its normal. A `--detail` flag that changed no pixel was a second wall material literal I had not updated; a debug red colour found it in minutes. The frame cost of real geometry (+0.9M triangles, 54 fps) came from shadow casting of details a few centimetres deep, not from the geometry; the fix was a material property, not fewer plants. Not explained: the 236 ms windowed hitch never reproduced offscreen. Lesson: view the picture at the distance the user stands before and after every look change, and when a bench falls under the floor, find which pass pays before cutting content.
