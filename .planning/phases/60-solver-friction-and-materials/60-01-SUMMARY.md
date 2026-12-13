# Phase 60 summary

Shipped: solver, materials, sleeping, speculative contacts, determinism gate (200 bodies x 2000 steps, golden `0x076a17e37abd6c13`; world golden re-pinned to `0x80be023d3d4623d8` because the scene now collides), bouncing-balls scene (`docs/images/physics/bouncing_sheet.png`, `bouncing/frame_000..011.png`, viewed). ADR-0076.

Gaps: no `--live` (moved to Phase 62); ball on a five-box tower keeps rocking; insertion-order shuffle is detected, not equalised; box sweeps absent.
