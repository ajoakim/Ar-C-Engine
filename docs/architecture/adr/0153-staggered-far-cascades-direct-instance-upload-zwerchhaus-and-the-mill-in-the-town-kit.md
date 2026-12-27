# ADR-0153: Staggered far cascades, a direct instance upload, the Zwerchhaus and the mill in the town kit

Status: accepted (v1.40)

## Context

v1.39 left four frame-time items open (frames over 16.7 ms, the stall, the cost of the aerial view and of the bounce bake) and two form items (the mill and the other old-kit buildings had none of the v1.39 forms; no Zwerchhaus). The first step was to measure, on the Arc B580 with `village --bench` (3000-frame tour, `ARC_BENCH_CSV` now also carries the CPU phases of every frame) and `village --live --profile`.

## Findings

- The bounce bake is not a cost: 56 to 62 ms of a start-up that takes 21 s (`--bench` now prints the phases: materials and textures 8.2 s, the town's geometry and its upload another 12.5 s, the bake 0.06 s). It was already threaded in v1.39. Start-up as a whole is the long pole and is not changed here.
- The stall of v1.37 (283 ms) is gone from the tour (maximum frame 27 to 34 ms). In a window the first frame still costs 155 to 190 ms (the first use of the render pipelines); that is not fixed.
- At 1080p the village is GPU-bound: 13.4 ms of GPU on average, 21 ms at the 95th percentile. The slow frames are the periodic redraws of the two far shadow cascades (cache age): a redraw adds 3 to 6 ms (the cascade row goes from 2.5 to 5.5 or 8.5 ms) and nearly all of it is the instance buckets: skipping the instances in cascades 2 and 3 takes the row's 95th percentile from 9.3 to 3.3 ms and its average from 3.4 to 2.65 ms. The two far cascades were refreshed on consecutive or equal frames (ages 12 and 13), so their redraws added up.
- Drawing fewer casters into the far cascades was tried and rejected: dropping casters narrower than one to two texels of the map changed nothing (the grass is wider than a texel of even the farthest cascade: about 10 cm). It was removed.
- CPU: `cpu instances` was 3.5 ms for 89 000 instances: 1.8 ms to extract and 2.0 ms to upload, the upload through a vector copy of 5.8 MB first.
- Aerial view: 53 000 instances are drawn (27 000 on the square) and the instanced draw is 3.9 ms against 0.6 ms. This follows from the number and size of the tufts and trees in view; no cause other than that was found and nothing was changed for it.

## Decision

- `build_shadow_frame_cached` (`engine-render::shadow`): a cached cascade is kept `cache_max_age` frames, and up to half as long again; when it is refitted it takes the shortest life that puts its next redraw 3 frames (`cache_max_age / 4`) away from the next redraw of every other kept cascade (`staggered_life`), so far cascades do not redraw in the same frame. The slot stores its life. `cache_max_age` is no longer "at most": it is the minimum life; the next-cascade offset of +1 is replaced by the stagger. Test: `cached_cascades_do_not_all_redraw_in_the_same_frame` (three cached cascades, 200 frames, none together, no more redraws than the plain 8-frame cycle).
- `Instancer::upload`: the models are written straight into the queue's staging memory (`Queue::write_buffer_with`) instead of through a `Vec`; one pass over 5.8 MB less. The upload is still counted (`frame_counters::upload`). No wait is added (`no_wait_guard` unchanged).
- `village --bench`: prints the set-up phases (`Village::setup_ms`); the CSV carries `update`, `instances`, `submit`, `queue_submit`, `scene_encode`, `hdr_compile` per frame.
- `TownSpec::zwerch` (`kit::town::zwerchhaus`): a gabled wall dormer on the front eave line of a gabled roof whose ridge runs along the street: a plaster block 1.9 m wide, 2 m high from the eave, a tiled gable of the main pitch whose ridge runs back until the main slope meets it, a timber sill on corbels and a framed window. Left out where the roof is too low or too shallow to meet it. The village layout gives one to the wide gabled two-storey houses with no wing (3 of 65; over the bay when it has one; it takes the place of the roof dormers).
- `kit::mill_house` is now a town-kit house (hipped roof, deep eave, stone ground storey, a bay, a chimney, pillowed walls) with the wheel mount where it was; the waterside picture changes accordingly. The church and the burnt barn keep the old kit (the barn is meant to be a ruin; the church is not a house). The tavern already used the town kit.
- Turrets with conical roofs already exist (`TownSpec::turret`, the row ends of the village); no new variant was added.

## Consequences

- Numbers: `docs/benchmarks/village_tour_v140.txt` (1080p) and `_720p.txt` against the same-session v1.39 tree (`village_tour_v139_same_session_*.txt`) and the audit.
- Bounce: the sun is fixed for a run, so nothing calls a rebake; a rebake would cost the 60 ms of the bake plus a probe upload, which is affordable if a moving sun is added. A second bounce was not made: the first is a few levels (ADR-0152) and a second would be a few per cent of that on an L1, 3 m grid.
- Remaining: the far-cascade redraw (instance casters at full detail, 13 M triangles in the cascades) is still the largest single cost of a slow frame; a shadow level of detail for the instance buckets (a proxy mesh per bucket for cascades 2 and 3) is the next step. The first presented frame of a window still compiles the pipelines. The Zwerchhaus is on 3 houses only; the church and the barn are unchanged.
