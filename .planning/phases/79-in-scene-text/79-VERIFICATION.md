# Phase 79 verification

- TXT-01/02: `engine-render` text tests, `engine-render-wgpu/tests/text_gpu.rs` (3 tests, byte-exact).
- TXT-03: `engine-sdk` builds and tests; labels taken each frame.
- TXT-04: `physics-demo/tests/live.rs::the_meter_shows_the_power_and_speed_as_digits_and_contacts_are_labelled` (digits differ in the meter region, the reading changes with power, contact labels change the frame); pictures `live_digits_030.png`, `live_digits_080.png`, `predict_labels.png`.
- Limits: no depth test for world labels, no rotation, no anti-aliasing, upper case ASCII only.
