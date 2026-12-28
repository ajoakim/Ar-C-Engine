# Summary 202-01

What changed: `engine-sdk` `load.rs` (`LoadProgress`, `LoadJob`, `Staged`, `loading_labels`, `show_loading`), `App::setup_slices/load_cpu/setup_slice`, `run.rs` host state machine; village: 8 slices, `look::prebake`, `build::houses`, `build::assemble_foliage`.

What I saw and measured: `ld/loading_90.png` (scratch): LOADING, the stage name and `[====...----] 90%` in amber on dark grey, centred; text is the 5x7 font (the bar is text). Village slices on the B580: materials 2953 ms, town 1760, trees 957 and 242, grass 344, meadow 970, climbers 52, sky and props 268 (setup 7.6 s of render thread, was 10.4 s).
