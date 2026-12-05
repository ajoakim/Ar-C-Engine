# Handoff: tasks 1-3 of 261205-bic

Commits: de83c3c (task 1), 013baa7 (task 2), a62596b (task 3). Tasks 4 and 5 are not started.

## Done
- Task 1: `SettingItem`/`SettingValue` in engine-diagnostics (re-exported by engine-sdk), `debug_ui::{settings_panel, settings_window, frame_shapes_with, FrameOutput}`; events go to the first egui pass only; click-once, disabled-click, NaN slider, wants_pointer tests.
- Task 2: `KeyCode::F1`; `App::settings_menu` / `settings_changed` (feature `egui-overlay`); public `engine_sdk::OverlayHost` with `push_input` and `stage`; `Host::input` calls `push_input` first. Consumption rules as reviewed: press/wheel consumed only when the previous frame wanted the pointer, the six nav keys only when it wanted the keyboard; F1/Esc/F3 never consumed (tested). `engine_sdk::ray_tracing_device_expected` re-exported (see deviation 1).
- Task 3: `user_settings.rs` (UserSettings, load, save via temp + rename), `settings_menu.rs` (`PlanetaryApp::settings_items`, `apply_settings`, `menu_key`, `save_user_settings`), `rt_culling`, `AppSettings::{rt_device, user_settings}`, `LookaheadParams::with_horizon`, pub consts `EXPOSURE_EV_MAX`, `SUN_GLARE_MAX`, `SUN_SIZE_MIN/MAX`, `LOOKAHEAD_MAX_S` (the example now uses them, so task 4 can too). APP-02 guard (`sdk_only`) is green again.

## Deviations
1. The plan said to re-export `ray_tracing_device_expected` in engine-sdk `lib.rs`; `tests/facade.rs` bans the text `wgpu::` there, so the `pub use` sits in `run.rs` (beside the present-mode re-exports) and `lib.rs` re-exports it from `run`.
2. `OverlayHost::app_frame` (backend-free half of `stage`) added so tests cover the hook calls; `build` is kept as a `#[cfg(test)]` wrapper so the old overlay tests are unchanged.
3. Extra reason string "needs an RT effect" on `rt_denoise` when no RT effect is on (denoise edits the Some value). RT items are also "needs post" when post is off (RT runs in the HDR chain only).
4. `PlanetaryApp` got a separate `sun_choice` and `sun_file_orig` field (sun "configured" restores the file's sun value, not None) and `user` stays the planned tuple. The menu's `sun` choice writes `follow`, `cycle:<minutes>`, `utc` or the original file value.
5. `static` `Once` used for the "needs --features debug-overlay" hint (no feature: F1 prints it once and is swallowed).
6. C: was full (176 MB free): LNK1318 PDB link error. I deleted `C:/development/gate-target/debug/incremental` (a cache only) which freed 14 GB. Watch free space on C: during task 5 (the PNG/test builds); delete it again if needed.

## RT per-frame switching (confirmed in code)
`PostSettings::ray_tracing` is read every frame in engine-render-wgpu (`backend.rs` ~1059 `want_rt = post.ray_tracing.is_some_and(any)`, trace targets and the denoiser are created lazily, `post.rs` gates uniforms/denoise per frame). So shadows/ao/reflections/denoise and Some<->None switch between frames; the app reads `frustum_culling` and `rt_casters` each frame. No item needed "restart needed" greying. Not exercised on a real RT device (none available): this is code reading only.

## For limitations.md (task 5)
- `ray_tracing_device_expected()` ignores surface support: RT items can be offered and the windowed run can still fall back to raster (backend warns).
- Saving rewrites the file with `ron` pretty printing: comments and ordering in a hand-edited file are lost on the first menu save.
- Not looked at in a window by a human yet.

## For task 4
- Validators for the file need their own RT token check (tokens `shadows`, `ao`, `reflections`, `all`, `denoise`, `morph_blas`, and `off`/`none`/`0`): `RayTracingSettings::from_mode` silently ignores unknown tokens. The menu writes `rt` as a comma list (e.g. `shadows,ao,denoise`) or `None` when no effect is on; `sun` as `follow`, `cycle:<minutes>`, `utc`.
- Example flag bounds are now the pub consts above; `parse_present_mode` is still only in the example (move it to the lib if the validator needs it).
- `AppSettings::user_settings = Some((path, UserSettings))` turns persistence on; the example must set it from `prepare(..).persist`. The example's `utc_start` fill and the `--utc`/`--time-scale` rule are unchanged.
- File `generator`/`dataset` conflict rules at planetary_flight.rs ~590-660 are untouched.
- `no_forbidden_crate_names` bans the substrings `wgpu` and `engine_render` in planetary-app src and examples (also in code lines of new files).

## Verified
fmt clean; clippy -D warnings (debug-ui, engine-diagnostics, engine-sdk with and without egui-overlay, engine-platform, planetary-app default and debug-overlay+raytracing, all targets); tests: debug-ui 11, engine-diagnostics, engine-platform, engine-sdk (both feature sets), planetary-app `--lib` (default and debug-overlay, 92), example test, `sdk_only` (minus the two slow scans).
Not run: planetary-app integration suite, xtask/deny/check-deps, workspace-wide clippy, any GPU/window check.
