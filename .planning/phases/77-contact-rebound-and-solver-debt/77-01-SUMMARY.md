# 77-01 summary

Done. `Con::accel` (gravity along the normal) drives the corrected restitution; ball-ball torsion; no drop rises (all 27 combinations); `a_real_drop_still_bounces` and the 1.58 m `frames.rs` bound (8 %) hold. Insertion-order independence: not done, reason in ADR-0094 (a body key would have to replace the index in the broadphase, solve order, island roots and the replay format; no consumer needs it).

Regenerated: `GOLDEN_CROWD`, `golden_hash_after_1000_steps`, the three pool replay traces, `pool_break.png`, `pool_spin.png` (contact sheet looked at: a few balls end elsewhere), and in `scripted-demos` the scene and fracture goldens and the pool, scene and fracture pictures.
