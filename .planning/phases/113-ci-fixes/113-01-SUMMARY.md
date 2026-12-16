# Phase 113: CI failures of run 49751981791

- sdk_only: `kit/mod.rs` test used `use town::...` (root `town` is not an SDK root); now `use super::town::...`.
- finish_gpu: four GPU test files wrote their pictures to a hard-coded scratch directory of the dev PC (`C:/Users/.../scratchpad`), absent on CI. They now write to `CARGO_TARGET_TMPDIR`, and `save_png` creates the directory. The references are computed in memory (`GradeSettings::apply_image`); no PNG is read.
- Mac Metal non-repeatability: nondeterministic atomic compaction in the instance cull replaced by a flag, prefix sum and scatter, in instance order (ADR-0121); parity and 50-run repeat tests.
