# ADR-0088: A host layer under `apps/` where extension families meet

Status: accepted (Phase 72, HST-01)

## Context

A pool script must read and change the physics world and the pool game, a scene script must change engine entities, and the script layer is its own extension family. The dependency rule R4 forbids an extension family from depending on another, and the rule exists to keep every family replaceable and the core free of assumptions. Something has to depend on both the physics family and the scripting family.

## Decision

- Applications that bind two families live under `apps/` (`apps/scripted-demos`). `apps/` is not an extension family: `check-deps` classifies it as a host application, exempt from the tier table and from R4, but still bound by the wgpu, winit and egui rules.
- New rule R7 `app-depended-on`: nothing outside `apps/` may depend on a package under `apps/`. Without it a physics crate could silently depend on the host that depends on it, and the exemption would be a back door. A unit test in `xtask/src/check.rs` shows an app using two families passes and that physics-core or engine-core depending on an app is flagged.
- The neutral meeting point is the `Host` trait of `script-core` (strings and plain values, no engine type). The physics bindings are written once, in the host crate, against `physics-core` and `physics-demo` types; neither family knows the other. A trait in `engine-sdk` was not added: nothing needs the core to know about scripting.
- The canary rule (`conventional-3d` must not reach planetary crates) is untouched; the host crate depends on no planetary crate.

## Alternatives Considered

- A trait in `engine-sdk` implemented by physics and used by scripting: makes the core define scripting vocabulary, which the Core Value forbids.
- Putting the binding in `physics-demo` with a dependency on `script-core`: breaks R4.
- Relaxing R4 for pairs of families: weakens the rule everywhere; the app layer is the narrow, explicit exception.

## Consequences

- One more row in the dependency documentation and one more rule to know.
- The pool and scene binding code is the only code that names both vocabularies.

## Evidence

`cargo xtask check-deps` passes; `an_app_may_use_two_families_but_nothing_may_use_an_app_r7` in `xtask/src/check.rs`; `docs_policy` requires the rule to be documented.
