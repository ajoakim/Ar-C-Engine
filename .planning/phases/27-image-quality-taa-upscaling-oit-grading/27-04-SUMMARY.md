# 27-04 Summary: TAA: jitter, motion vectors, history

Requirements: TAA-01, TAA-02, TAA-04

`taa.rs` (Halton, `HistoryTracker`, `taa_resolve`), `velocity` and `taa` passes, jitter on scene and instance draws, `SceneState::taa_cut/taa_motion`, timing caps raised; `taa_gpu` tests (static edge 0.40 to 0.05, scripted pan 0.40 to 0.018, trail rejection, reset equals fresh frame, moving draw vectors).

Commit: feat(27): temporal anti-aliasing with Halton jitter, motion vectors, neighbourhood-clamped history and reset rules (TAA-01, TAA-02, TAA-04)
