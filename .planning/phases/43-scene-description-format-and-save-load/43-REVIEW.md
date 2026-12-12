# Phase 43 review: Scene description format and save/load

Reviewed 2026-12-12 in Phase 51 (QA-01). Read-only review by a gsd-code-reviewer agent (code read, nothing compiled or run by the reviewer), each finding re-checked by the author before fixing. Not a substitute for a second human review.

Scope: crates/engine-world/src/scene.rs, world.rs, transform.rs, error.rs.

## Findings

| Id | Severity | Where | Problem | Resolution | Status |
|---|---|---|---|---|---|
| 43-B1 | bug | scene.rs load_scene / world.rs | A zero-length rotation passed the is_finite check; composition normalises it, giving NaN world transforms. (Unverified by running before the fix; follows from glam normalize of a zero quaternion.) | Transform::check rejects it in spawn, spawn_child and set_local with WorldError::DegenerateRotation; tests zero_rotation_is_a_typed_error_not_a_nan_transform and entity_rejects_zero_rotation | fixed |
| 43-W1 | warning | scene.rs | No entity-count cap (only the 16 MiB text cap) and TooLarge reuses the byte-limit shape for an entity count; save_scene silently drops stale meta. | none | left (documented in limitations.md) |

## Examined and found clean

No file I/O (strings in and out); duplicate ids, dangling parents (which also rules out cycles), bad frames and non-finite values rejected; nothing is returned on error; flat format so no deep recursion in parsing.

## Not examined

The reviewer did not compile or run anything. See Gaps in 43-VALIDATION.md for what the tests do not cover.
