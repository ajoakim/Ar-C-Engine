# Phase 114: verification

`cargo test -p engine-render-wgpu --test atmosphere_gpu -- --ignored a_tilted` (hardware: 525 pixels differ from a clear sky at the pole, 3160 tilted), `post_uniform_size_is_a_multiple_of_16` (512 bytes), `sdk-usage.md` names `CloudSettings::map_tilt_rad`. Pictures `sky.png`, `bridge.png`, `aerial.png` read with the image viewer.
