# ADR-0174: Instance buckets write only the slots that changed

Status: accepted

## Context

The walk (`village --walk default`, 1920x1080, Intel Arc B580, Vulkan) uploaded 1096 KiB a frame on average and 4.8 MiB in 842 of 5287 frames (every fourth or fifth frame); the CPU cost of those frames was 14.6 ms against 9.8 ms. ADR-0162 had left this as "a bucket is still written whole when one of its instances changes level". Counters (a temporary backtrace on every counted upload, and a log of every bucket write) showed two causes in `Instancer::write_models`:

1. A meadow level bucket (`LodBatch::select`) that gains or loses a tuft changes its `Arc`, so all of it (5000 to 40 000 models) was rewritten, and because `LodBatch` rebuilt each level in instance order one tuft changing level shifted the whole tail of two buckets.
2. The previous `Held` records were matched to the new buckets by position. A level that appears or empties shifts every later index, so every bucket after it was rewritten (4.4 MiB, with no relayout: `layout` ran only twice, at start).

## Decision

- `LodBatch` keeps each level's members in bucket order and each item's place; an item that changes level leaves by swap-remove and joins the end of its new bucket. The first selection is identical to the old one (instance order); later ones differ only in the order within a bucket.
- `write_models` matches a bucket to what its region held by the region's first slot, and when the bucket changed but its region did not, writes only the runs of slots that differ from what the region held (runs closer than 16 slots join).
- `village --walk` reports upload KiB per frame (avg, p99, max) and the walk test bounds the worst frame at 1.5 MiB.

## Measured

Walk of 5287 frames, same machine (other agents load the PC; runs under load were discarded, quiet runs shown). Master a729cf0 against this change: cpu avg 9.81 to 10.14 ms (noise), p99 18.7 to 19.5, max 26.3 to 24.5; gpu avg 13.4 to 13.5, max 22.0 to 21.8; upload avg 1096 to 309 KiB, max 4920 to 866 KiB, frames above 4 MiB 842 to 0.

Not measured: the 62 to 131 ms windowed spikes (Intel `queue.submit`, ADR-0158) were not reproduced offscreen; this removes the multi-MiB write bursts that coincide with them, not the driver stalls. Older heads (990f2a5, 7f8f314) were not rebuilt; the 4.8 MiB p95 is already in the ADR-0162 table, so the bursts are not new in this redesign.
