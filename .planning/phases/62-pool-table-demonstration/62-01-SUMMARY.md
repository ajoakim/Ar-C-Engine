# Phase 62 summary

Pool table demonstration shipped (ADR-0078): RON table with holes, turned-box cushions at nose height, jaws, rails, six pockets with below-the-bed capture; rack from a seed; cue strike as an impulse with offset spin; phenolic/cloth/rubber/wood/slate materials; a CPU ray tracer with numbered balls and a live wgpu window (`pool_demo --live`, `physics_frames --live`). 10 pool tests, 3 render tests, 2 window tests (software adapter). Pictures read and iterated: `docs/images/physics/pool/{break,spin,pocket}`.

Measured: corner capture window about 0.09 to 0.13 m at 1 m/s, 0.075 m at 3 m/s, none at 8 m/s; side pockets take straight shots from 0.8 to 9 m/s. Limits: no squirt, jaws without a nose, no aiming UI.
