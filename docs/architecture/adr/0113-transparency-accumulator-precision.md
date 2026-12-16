# ADR-0113: 32-bit weighted-OIT accumulation (the smoke jitter)

Status: accepted (Phase 101)

## Context

ADR-0109 recorded that two hardware renders of a frame with smoke differ in about 17 of 388,800 channels and allowed a tolerance. That is a workaround.

## Finding

On the hardware adapter, with the same inputs and the same CPU draw order: with the transparent pass off there were 0 differing channels in 18 renders; with it on and 1 puff, 0; with 3 overlapping puffs, 0 to 1 per render; with the full smoke, 1 to 3 per render, always isolated pixels one level apart, in different places on different runs. The accumulation targets were `Rgba16Float` (additive) and `R16Float` (multiplicative): in half precision a sum of several fragments depends on the order they are added, and between runs the hardware's blend order is not fixed, so a value near an 8-bit rounding boundary flips.

## Decision

`OitState` uses `Rgba32Float` and `R32Float` accumulation when the device supports `FLOAT32_BLENDABLE` (requested whenever the adapter offers it) and half precision otherwise. With 32-bit accumulation 18 renders of three shots were identical. `tests/gpu_village.rs` `assert_repeats` is now plain equality on every adapter; the tolerance is gone.

## Consequences

Transparent accumulation uses twice the memory of the half-precision targets on devices with the feature. A device without it keeps the old behaviour and its one-level noise; the software adapter in CI was already exact. The cause of the run-to-run blend order was not investigated further in the driver.
