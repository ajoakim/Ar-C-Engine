# ADR-0121: The GPU instance cull writes its visible lists in instance order, by prefix sum

Status: accepted (Phase 113)

## Context

The `village (macos)` job (ADR-0120 diagnostics) showed that renders of the same village frame on "Apple Paravirtual device (Metal)" differ run to run (about 400 of 518,400 channels, largest delta 7). The stage sweep gave 6 different pictures of 6 for every stage except with the GPU instance cull off, which gave one picture. The cull's output was therefore the cause.

`instance_cull.wgsl` compacted survivors with `atomicAdd` on the bucket's instance count and wrote the instance to `visible[start + slot]`. The slot an instance gets is the order in which invocations happen to retire, which the hardware does not define. Intel Arc and WARP retire them in order in practice, so the earlier local checks (ADR-0120: a reversed CPU cull equals the GPU cull) could not see it. The draw order of instances changes the blend order and the depth ties, so the picture moves.

## Decision

No output position may depend on invocation order. One compute pass, three dispatches of the same module (same bind group; the pass guarantees each dispatch sees the previous one's writes):

1. `cull_flags` (64 per workgroup): the old test per instance, `flags[i] = 0/1` (mode 2 still updates `state[i]`), and the workgroup's flag sum into `sums[workgroup]` (thread 0 adds the 64 shared flags in a fixed order).
2. `scan_sums` (one workgroup of 256): exclusive prefix sum over `sums` in place, the total in the last word. Each thread sums a contiguous chunk, the 256 chunk sums are added in index order.
3. `scatter` (64 per workgroup): instance `i` with flag 1 goes to `visible[bucket start + rank(i) - rank(bucket start)]`, with `rank(j)` the prefix sum of the flags before `j` (workgroup prefix plus a fixed-order sum of flags in the workgroup). The bucket's first instance writes `args[..].instanceCount = rank(bucket end) - rank(bucket start)`.

Every value is a function of the flags alone, summed in a fixed order, so the lists equal the CPU twin's `cull_instances` (ascending instance index) exactly, whatever the scheduling. `args` is no longer atomic; the flags and sums buffers grow with the instance capacity. The cost is two more small dispatches and, per instance, up to 63 extra flag reads for the rank of its bucket start (neighbours read the same cache lines); a decoupled look-back scan was rejected because it relies on forward progress between workgroups that Metal does not promise.

`cluster_cull.wgsl` uses no atomics and needed no change. `exposure_hist.wgsl` uses atomics for integer histogram bins, which are commutative and so exact.

Tests: `instance_cull_parity` compares the lists of 1, 3 and 7 buckets (starts off the 64 grid) with the CPU twin as exact lists and repeats each dispatch 50 times asserting identical lists, on hardware and on the software adapter. This could not be run on Metal here; the argument is the memory model one above, and the village `repeats` tests and the CI sweep on the Mac are the check.

## Consequences

The GPU cull output is deterministic and order-preserving on every adapter. If the Mac still varies, the cause is elsewhere and the sweep will say where (the cull is no longer a candidate).
