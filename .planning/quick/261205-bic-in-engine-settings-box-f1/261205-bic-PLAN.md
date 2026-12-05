---
phase: quick-261205-bic
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - crates/engine-diagnostics/src/lib.rs
  - crates/engine-diagnostics/src/settings.rs
  - crates/debug-ui/src/lib.rs
  - crates/engine-platform/src/input.rs
  - crates/engine-sdk/src/lib.rs
  - crates/engine-sdk/src/app.rs
  - crates/engine-sdk/src/overlay.rs
  - crates/engine-sdk/src/run.rs
  - extensions/planetary/planetary-app/Cargo.toml
  - Cargo.lock
  - extensions/planetary/planetary-app/src/lib.rs
  - extensions/planetary/planetary-app/src/lookahead.rs
  - extensions/planetary/planetary-app/src/user_settings.rs
  - extensions/planetary/planetary-app/src/settings_menu.rs
  - extensions/planetary/planetary-app/tests/sdk_only.rs
  - extensions/planetary/planetary-app/tests/settings_menu_png.rs
  - extensions/planetary/planetary-app/examples/planetary_flight.rs
  - docs/sdk-usage.md
  - docs/limitations.md
  - docs/architecture/adr/0018-debug-overlay-placement-and-font-licences.md
  - .gitignore
autonomous: true
requirements: [QUICK-261205-bic]

must_haves:
  truths:
    - "In a `--features debug-overlay` flight, F1 opens and closes an interactive Settings window (Esc also closes it); the F3 diagnostics overlay is unchanged and both can be shown together."
    - "Clicking a checkbox, radio choice or slider in the window changes the running app on the next frame (clouds, cloud quality, atmosphere, haze, post, exposure, auto exposure, sun glare, size, streaks, sun mode, orbit detail, lookahead, RT shadows, AO, reflections, denoise, casters) with no restart."
    - "One click toggles a checkbox exactly once (egui events reach one of the two passes only)."
    - "A mouse press or wheel over the window does not reach flight (no right-drag look, no speed change); cursor moves, button releases, keys, resize, focus and close always reach the app; F1, Esc and F3 are never consumed, even while egui wants the keyboard."
    - "RT items are greyed with 'needs ARC_RT=1' when the RT device is not active; turning RT on without casters turns frustum culling off only with an active device, turning RT off restores the configured culling (same rule as AppSettings::set_ray_tracing)."
    - "Startup-only values (dataset, topology, generator, relief, bathymetry scale, workers, present mode, RT device) are listed greyed with 'restart needed'; orbit detail is greyed 'needs --dataset' on procedural planets; post-chain items are greyed 'needs post' when post is off; clouds 'needs post and atmosphere'."
    - "Menu changes are saved to ./planetary_flight.ron (only the fields the user touched) when the menu closes or the window closes; the next plain `planetary_flight` start uses them; CLI flags override the file; --headless, --bench-descent, --bench-stream and --replay-path runs neither read nor write the file; a file that fails to parse is reported and never overwritten."
    - "CLI flags beat the file in every case, including --utc / --time-scale selecting the real-time sky over a file sun mode."
    - "The default builds (no egui-overlay / debug-overlay) contain no egui; UserSettings and the item-to-field mapping still compile and are tested there."
  artifacts:
    - path: "crates/engine-diagnostics/src/settings.rs"
      provides: "SettingItem / SettingValue data types (egui-free), re-exported by engine-sdk"
      contains: "pub struct SettingItem"
    - path: "crates/debug-ui/src/lib.rs"
      provides: "settings_panel, settings_window, frame_shapes_with (events, changed ids, wants_pointer)"
      contains: "pub fn settings_panel"
    - path: "crates/engine-sdk/src/overlay.rs"
      provides: "public OverlayHost with push_input (InputEvent -> egui::Event) and stage driving App::settings_menu / settings_changed"
      contains: "fn push_input"
    - path: "extensions/planetary/planetary-app/src/user_settings.rs"
      provides: "UserSettings (serde+ron, all Option, #[serde(default)]), load, save (temp + rename)"
      contains: "pub struct UserSettings"
    - path: "extensions/planetary/planetary-app/src/settings_menu.rs"
      provides: "PlanetaryApp::settings_items / apply_settings, pure item-to-field mapping, unit tests"
      contains: "fn apply_settings"
    - path: "extensions/planetary/planetary-app/tests/settings_menu_png.rs"
      provides: "offscreen render of the real planetary menu to a PNG"
  key_links:
    - from: "crates/engine-sdk/src/run.rs Host::input"
      to: "OverlayHost::push_input"
      via: "called before Runtime::handle_input; true = consumed"
      pattern: "push_input"
    - from: "crates/engine-sdk/src/overlay.rs OverlayHost::stage"
      to: "App::settings_menu / App::settings_changed"
      via: "items built by the app each frame, mutated by debug_ui::frame_shapes_with, changed ids handed back"
      pattern: "settings_changed"
    - from: "extensions/planetary/planetary-app/src/lib.rs impl App"
      to: "settings_menu.rs apply_settings"
      via: "trait methods (cfg debug-overlay) delegate to the ungated inherent methods"
      pattern: "apply_settings"
    - from: "extensions/planetary/planetary-app/examples/planetary_flight.rs main"
      to: "user_settings::prepare"
      via: "reproducible runs skip the file; file values become flag tokens placed before the CLI tokens, so the unchanged parse loop gives CLI precedence"
      pattern: "user_settings::prepare"
---

<objective>
An in-engine settings box (user request: "a config settings box inside the engine where I can turn settings on and off by selecting them, similar to game video settings, which will eliminate long command line values"). F1 opens an interactive egui window listing the planetary flight's runtime settings as checkboxes, choices and sliders; changes apply live and persist to ./planetary_flight.ron so the next start needs no long command line.

Purpose: replace long `planetary_flight` flag strings with a game-style menu, without putting planetary knowledge or egui in the engine core.
Output: generic settings panel (debug-ui), interactive input forwarding (engine-sdk, feature `egui-overlay`), planetary items, field mapping and persistence (planetary-app), docs.
</objective>

<execution_context>
@$HOME/.claude/get-shit-done/workflows/execute-plan.md
@$HOME/.claude/get-shit-done/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@crates/debug-ui/src/lib.rs
@crates/engine-sdk/src/overlay.rs
@crates/engine-sdk/src/run.rs
@crates/engine-platform/src/input.rs
@extensions/planetary/planetary-app/tests/sdk_only.rs
@docs/sdk-usage.md

Read with offsets only (large files): extensions/planetary/planetary-app/src/lib.rs (AppSettings 345-574, PlanetaryApp fields 737-791, with_clock 863-972, apply_camera 1437-1470, impl App input/overlay_frame 1473-1539, set_ray_tracing tests ~1725-1740), extensions/planetary/planetary-app/examples/planetary_flight.rs (flag vars 320-378, parse loop 379-591, apply 700-800, run_app ~860, USAGE test ~930).

Rules for the executor:
- `export CARGO_TARGET_DIR=C:/development/gate-target` for every cargo command. Never `cargo bench --benches`. No push. Never name the reference game of local-research/ anywhere.
- C: has about 3 GB free: PNGs, logs and any other large output go to D:/arc-frames (create it if missing).
- The planetary-app integration suite takes 20+ minutes: run it at most once, in the background, with its log on D: (`cargo test -p planetary-app --features debug-overlay -- --skip no_wall_clock_in_planetary_crates --skip wall_clock_only_in_telemetry_module > D:/arc-frames/bic-planetary-tests.log 2>&1`). Use `--lib` and single `--test` targets for the iterations.
- Engine core stays planet-agnostic (CLAUDE.md): nothing in crates/ names planetary items, F1 semantics or the settings file.
- Default builds stay egui-free: every egui use stays behind engine-sdk `egui-overlay` / planetary-app `debug-overlay`. Do not change default features.
- Do not derive Serialize/Deserialize on engine types; only `UserSettings` (plain std types and strings) is serialised.
- Commit after each task (`feat(quick-261205-bic): ...`, docs as `docs(quick-261205-bic): ...`), message ending with the trailer line `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Commit Cargo.lock with task 3.
- Comments: one line, only the why. A shortcut with a known limit gets `// shortcut: <limit>, <when to upgrade>`.

Facts found while planning (do not re-derive):
- There is no cursor grab anywhere: mouse look is right-button held (planetary-app/src/free_flight.rs ~256-280). "Releasing the cursor" therefore needs no platform API; suppression is done by consuming pointer press/wheel events over the menu (task 2).
- `KeyCode` has no F1; add it (task 2).
- The RT device state is not reachable from the app lib today (the example calls `engine_render_wgpu::rt::ray_tracing_device_expected()` and passes it to `set_ray_tracing` as `rt_active`, which is not stored). Task 3 stores it.
- `self.frustum_culling` is read per frame (lib.rs ~1347), so runtime changes take effect; `rt_casters` in the app is derived once in with_clock (~957).
- `self.post` and `self.clouds` are `Option`s built once in with_clock; switching off then on would lose exposure, quality and the cloud map unless a template is kept (task 3).
- `orbit_detail` is forced false without a dataset (with_clock ~907).
- APP-02 guard tests/sdk_only.rs pins planetary-app `[dependencies]` to four crates and the `use` roots of src/ and examples/; adding serde/ron needs a deliberate edit there. Examples may only `use` engine_sdk, planetary_app, planetary_core, planetary_terrain, std: all file IO lives in the planetary-app lib. Dev-deps (engine-render, engine-render-wgpu, png, criterion) are already pinned and sufficient for the PNG test.
- `OverlayHost` is pub(crate) and runs two egui passes per frame (`frame_shapes_observed`).
- The APP-02 guard is ALREADY RED on master: `cargo test -p planetary-app --test sdk_only` fails `no_forbidden_crate_names` because 261205-bgj made the example call `engine_render_wgpu::rt::ray_tracing_device_expected()` (planetary_flight.rs ~722). Fix the root cause here: engine-sdk re-exports it ungated (`pub use engine_render_wgpu::rt::ray_tracing_device_expected;` in crates/engine-sdk/src/lib.rs, task 2; the function is not feature-gated) and the example calls `engine_sdk::ray_tracing_device_expected()` (task 3, so its sdk_only verify is green). Do not skip the guard test.
- `RayTracingSettings::from_mode` (engine-render/src/post.rs 213) parses comma-joined tokens `shadows`, `ao`, `reflections`, `all`, `denoise`, `morph_blas`, so any combination round-trips as a comma-joined token.
- The example fills `settings.utc_start` from the system clock on windowed runs; `resolve_sun` uses `utc_start.unwrap_or(DEFAULT_UTC_START)` and `time_scale`.
- xtask/tests/docs_policy.rs requires: every flag of the example's `USAGE` string in docs/sdk-usage.md (no new flags are added here); `fn overlay_frame` named in sdk-usage.md; ADR-0018 literals "Status: accepted", "egui-wgpu", "engine-render-wgpu", "OFL-1.1", "Ubuntu-font-1.0", "egui-winit", "F3", "## Alternatives Considered", "## Evidence" stay.

<interfaces>
Existing (use as is):
```rust
// crates/debug-ui/src/lib.rs
pub struct FrameShapes { pub primitives: Vec<ClippedPrimitive>, pub textures_delta: egui::TexturesDelta, pub pixels_per_point: f32 }
pub fn overlay(ctx: &Context, snapshot: &DiagnosticsSnapshot);
pub fn frame_shapes(ctx: &Context, size: [f32; 2], scale_factor: f32, time: f64, snapshot: &DiagnosticsSnapshot) -> FrameShapes;
// crates/engine-sdk/src/runtime.rs
pub fn frame_with(&mut self, app: &mut dyn App, dt: f64, before_submit: impl FnOnce(&mut B, &mut dyn App)) -> Result<AppControl, SdkError>;
// crates/engine-render-wgpu (backend.rs)
pub fn new_offscreen(width: u32, height: u32) -> Result<Self, RenderError>;
pub fn read_offscreen_rgba8(&self) -> Result<Vec<u8>, RenderError>;
pub fn set_overlay(&mut self, data: OverlayData); pub fn take_overlay_renderer_rebuilt(&mut self) -> bool;
// crates/engine-platform/src/input.rs
pub enum InputEvent { KeyPressed { key, repeat }, KeyReleased { key }, MouseButtonPressed(MouseButton), MouseButtonReleased(MouseButton), CursorMoved { x: f64, y: f64 /* physical px */ }, MouseWheel { lines_x: f32, lines_y: f32 }, Resized { .. }, Focused(bool), CloseRequested }
// extensions/planetary/planetary-app/src/lib.rs
impl AppSettings { pub fn set_ray_tracing(&mut self, rt: Option<RayTracingSettings>, rt_casters: bool, rt_active: bool) -> bool /* true = warn */ }
impl PlanetaryApp { pub fn set_sun_override(&mut self, travel: Option<Vec3>) }  // sun_run / sun_cfg: SunRun {Follow, Fixed(Vec3), Cycle{day_minutes}, Utc{start_unix, scale}}
engine_sdk::RayTracingSettings { shadows, ambient_occlusion, reflections, shadow_samples, ao_samples, ao_radius_m, frame, denoise, morph_blas.. } ; RayTracingSettings::from_mode(&str) -> Option<Self>
```

New contracts (create exactly these; later tasks build on them):
```rust
// crates/engine-diagnostics/src/settings.rs  (re-exported from engine_diagnostics and engine_sdk, ungated)
#[derive(Debug, Clone, PartialEq)]
pub enum SettingValue {
    Bool(bool),
    /// Radio row; `selected` is clamped into range when drawn.
    Choice { options: &'static [&'static str], selected: usize },
    /// Non-finite or inverted bounds draw the item disabled.
    Slider { value: f32, min: f32, max: f32 },
    /// Read-only text (startup values).
    Label(String),
}
#[derive(Debug, Clone, PartialEq)]
pub struct SettingItem {
    pub id: &'static str,
    pub label: &'static str,
    pub value: SettingValue,
    /// `Some(reason)` greys the item and shows the reason ("restart needed", "needs ARC_RT=1").
    pub disabled: Option<&'static str>,
}

// crates/debug-ui/src/lib.rs
pub fn settings_panel(ui: &mut Ui, items: &mut [SettingItem]) -> Vec<&'static str>;   // ids whose value changed
pub fn settings_window(ctx: &Context, items: &mut [SettingItem]) -> Vec<&'static str>; // "Settings (F1)" window, centred
pub struct FrameOutput { pub shapes: FrameShapes, pub changed: Vec<&'static str>, pub wants_pointer: bool, pub wants_keyboard: bool }
pub fn frame_shapes_with(ctx: &Context, size: [f32; 2], scale_factor: f32, time: f64,
    events: Vec<egui::Event>, snapshot: Option<&DiagnosticsSnapshot>, settings: Option<&mut [SettingItem]>) -> FrameOutput;

// crates/engine-sdk/src/app.rs  (trait App, both #[cfg(feature = "egui-overlay")])
/// `Some(items)` while the app's settings menu is open (built fresh each frame from app state).
fn settings_menu(&mut self) -> Option<Vec<engine_diagnostics::SettingItem>> { None }
/// The user changed `changed` (ids) in `items` this frame.
fn settings_changed(&mut self, _items: &[engine_diagnostics::SettingItem], _changed: &[&'static str]) {}

// crates/engine-sdk/src/overlay.rs  (pub, re-exported as engine_sdk::OverlayHost under egui-overlay)
pub struct OverlayHost { /* ctx, time, events: Vec<egui::Event>, last_pointer: Option<egui::Pos2>, menu_open: bool, wants_pointer: bool, wants_keyboard: bool */ }
impl OverlayHost {
    /// Queue `event` for egui; true when it is consumed and must not reach the app.
    pub fn push_input(&mut self, event: &InputEvent, scale_factor: f32) -> bool;
    pub fn stage(&mut self, backend: &mut WgpuBackend, app: &mut dyn App, scale_factor: f32, dt: f64);
}

// extensions/planetary/planetary-app/src/user_settings.rs
pub const USER_SETTINGS_FILE: &str = "planetary_flight.ron";
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct UserSettings { /* all Option<_>, see task 3 */ }
pub fn load(path: &std::path::Path) -> Result<Option<UserSettings>, String>; // Ok(None) = no file
pub fn save(path: &std::path::Path, s: &UserSettings) -> Result<(), String>;  // temp file + rename
```
</interfaces>
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: Generic settings panel (engine-diagnostics types, debug-ui panel)</name>
  <files>crates/engine-diagnostics/src/settings.rs, crates/engine-diagnostics/src/lib.rs, crates/debug-ui/src/lib.rs, crates/engine-sdk/src/lib.rs</files>
  <behavior>
    - A frame with items [Bool clouds, Choice quality, Slider exposure, Label dataset(disabled "restart needed")] tessellates non-empty and returns no changed ids without events.
    - Click test: pass A (no events) records the first row's position (call `ui.next_widget_position()` in a test-local closure or read the checkbox response rect via a test-only route), then a frame with PointerMoved + PointerButton pressed + released at that point flips the Bool exactly once and `changed == ["clouds"]` (exactly one entry, even though two passes run).
    - The same click on an item with `disabled: Some(..)` changes nothing and returns no ids.
    - Slider with NaN value or min > max does not panic and draws disabled; Choice with selected out of range is clamped, not a panic.
    - `wants_pointer` is true with the pointer over the window, false with the pointer outside it.
    - Existing tests (frame_shapes, clock monotonic at 144 Hz, non-finite values, scale factor) still pass unchanged.
  </behavior>
  <action>Per design decision (1). Add `settings.rs` to engine-diagnostics with exactly the `SettingValue` / `SettingItem` types from the interfaces block (std only; the data types sit beside `DiagnosticsSnapshot` so planetary-app can build items in the default, egui-free build; the drawing stays in debug-ui as decided). Re-export from engine_diagnostics and add them to the existing `pub use engine_diagnostics::{...}` line of crates/engine-sdk/src/lib.rs (ungated).

In debug-ui: `settings_panel` draws one row per item: Bool as `ui.checkbox`, Choice as a horizontal row of `ui.radio_value` (no ComboBox: popups need extra passes and do not show in a still), Slider as `egui::Slider::new(&mut v, min..=max)` with the value clamped into range first, Label as plain text. A disabled item is drawn inside `ui.add_enabled_ui(false, ..)` followed by a weak small label with the reason. Collect the id of every enabled item whose response `.changed()`; dedup. `settings_window` shows it in `Window::new("Settings (F1)")` anchored `Align2::CENTER_CENTER`, not resizable, not collapsible, with a vertical `ScrollArea` (max height about 70 percent of the screen) so a long list fits at 720p.

Add `frame_shapes_with` (signature in interfaces): same sanitising and two passes as `frame_shapes_observed`, but `events` go into the RawInput of the FIRST pass only and the second pass gets none (otherwise clicks and wheel deltas would apply twice); draw `overlay(ctx, snapshot)` when given and `settings_window(ctx, items)` when given in both passes; `changed` is the deduplicated union of both passes; `wants_pointer = ctx.wants_pointer_input() || ctx.is_pointer_over_area()` and `wants_keyboard = ctx.wants_keyboard_input()` read after the second pass. Implement the pass loop once in a private inner function that takes the draw closure (`fn run_passes(ctx, size, scale, time, events, mut draw: impl FnMut(&Context) -> Vec<&'static str>) -> FrameOutput`, like `on_pass` in `frame_shapes_observed`); `frame_shapes`, `frame_shapes_observed` and `frame_shapes_with` all call it (keep their public signatures and their tests). The click test uses `run_passes` directly with a closure that draws `settings_panel` inside a `CentralPanel` and records `ui.next_widget_position()` of the first row, so it knows where to click. Check egui 0.37 event shapes in the registry source (`~/.cargo/registry/src/*/egui-0.37*/src/data/input.rs`) rather than guessing. No GPU or window code in debug-ui.</action>
  <verify><automated>CARGO_TARGET_DIR=C:/development/gate-target cargo test -p debug-ui && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-diagnostics && CARGO_TARGET_DIR=C:/development/gate-target cargo clippy -p debug-ui -p engine-diagnostics --all-targets -- -D warnings</automated></verify>
  <done>Panel tests pass, including click-once and disabled-click; types re-exported by engine-sdk in the default build; committed.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: F1 key, input forwarding and the App settings hook (engine-platform, engine-sdk)</name>
  <files>crates/engine-platform/src/input.rs, crates/engine-sdk/src/app.rs, crates/engine-sdk/src/overlay.rs, crates/engine-sdk/src/run.rs, crates/engine-sdk/src/lib.rs</files>
  <behavior>
    - engine-platform: winit F1 translates to `KeyCode::F1` (extend the existing translate test if there is one).
    - OverlayHost unit tests (no GPU, through a backend-free helper that `stage` also uses, e.g. `fn build_frame(&mut self, size, scale, dt, snapshot: Option<&DiagnosticsSnapshot>, items: Option<&mut [SettingItem]>) -> (OverlayData, Vec<&'static str>)`):
      * With the menu closed `push_input` returns false for every event and queues nothing.
      * With the menu open, CursorMoved at physical (200, 100) with scale 2.0 becomes `egui::Event::PointerMoved(pos2(100, 50))`; MouseButtonPressed/Released(Left|Right|Middle) become PointerButton at the last cursor position; MouseWheel becomes a line-unit MouseWheel event; KeyPressed/KeyReleased for Up/Down/Left/Right/Enter/Space become egui Key events; other keys are not queued.
      * Consumption: MouseButtonPressed and MouseWheel return true only when the previous frame reported wants_pointer; KeyPressed returns true only when the key is one of the six queued keys (Up/Down/Left/Right/Enter/Space) AND the previous frame reported wants_keyboard, so F1, Escape, F3 and every other key are never consumed and the menu can always be closed by keyboard; CursorMoved, MouseButtonReleased, KeyReleased, Resized, Focused, CloseRequested always return false.
      * With menu open and wants_keyboard = true, `push_input(KeyPressed F1)` and `push_input(KeyPressed Escape)` return false (explicit test).
      * The queue is drained by each build, and cleared without building when the menu is closed.
      * Changed ids from the frame are handed to `settings_changed` exactly once.
      * Existing overlay tests (snapshot -> data, non-finite, scale, reset_atlas) pass unchanged.
    - tests/overlay_hook.rs: an App with the default hooks returns None from settings_menu.
  </behavior>
  <action>Per design decision (2). engine-platform: add `F1` to `KeyCode` (non_exhaustive, append next to F3) and `K::F1 => KeyCode::F1` in `translate_physical_key`.

engine-sdk app.rs: add the two default trait methods from the interfaces block, both `#[cfg(feature = "egui-overlay")]`, documented like `overlay_frame` (the app keeps the open/closed state because OverlayHost recreates the egui Context on renderer rebuild; build items fresh each frame from app state).

overlay.rs: make `OverlayHost` `pub` (re-export `pub use overlay::OverlayHost;` under the feature in lib.rs; also add the ungated `pub use engine_render_wgpu::rt::ray_tracing_device_expected;` described in the context facts) so headless runtimes can draw the overlay through `Runtime::frame_with` (task 5 uses it). Add fields `events: Vec<egui::Event>`, `last_pointer: Option<egui::Pos2>`, `menu_open: bool`, `wants_pointer: bool`, `wants_keyboard: bool` (the wants flags are the previous frame's, one frame stale; that is fine for clicks). Give `OverlayHost`, `push_input` and `stage` doc comments (public surface: what is consumed, that the app owns the menu state, how a headless runtime drives it through `frame_with`). Key rule: a KeyPressed is consumed only if it was queued to egui (the six keys) and wants_keyboard is set; F1/Esc/F3 must always reach the app. `push_input`: always update `last_pointer` from CursorMoved (physical px / sanitised scale, same sanitising as debug-ui) so a click without a prior move has a position; when `!menu_open` return false without queueing. Map buttons Left/Right/Middle to egui PointerButton Primary/Secondary/Middle (others ignored), wheel to `MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(lines_x, lines_y), .. }`, the six keys to egui `Key` events. `stage`: on `take_overlay_renderer_rebuilt` reset as today; ask `app.overlay_frame()` and `app.settings_menu()`; when either is Some, run `debug_ui::frame_shapes_with` with the drained events, `set_overlay` the data, store wants flags and `menu_open = items.is_some()`, then if `changed` is non-empty call `app.settings_changed(&items, &changed)`; when both are None, clear events, set `menu_open = false` and wants false, stage nothing (same as today for a hidden overlay).

run.rs: in `Host::input`, under the feature, compute the scale like `redraw` does and `if self.overlay.push_input(&event, scale) { return; }` before `rt.handle_input`. Resize therefore always reaches the runtime. Keep the non-feature path byte-identical.</action>
  <verify><automated>CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-platform && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-sdk --features egui-overlay && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-sdk && CARGO_TARGET_DIR=C:/development/gate-target cargo clippy -p engine-sdk --all-targets --features egui-overlay -- -D warnings && CARGO_TARGET_DIR=C:/development/gate-target cargo clippy -p engine-sdk --all-targets -- -D warnings</automated></verify>
  <done>F1 exists; input forwarding, consumption rules and hook calls covered by unit tests; default engine-sdk build unchanged and egui-free; committed.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: Planetary items, field mapping and UserSettings (planetary-app lib, ungated)</name>
  <files>extensions/planetary/planetary-app/Cargo.toml, Cargo.lock, extensions/planetary/planetary-app/tests/sdk_only.rs, extensions/planetary/planetary-app/src/user_settings.rs, extensions/planetary/planetary-app/src/settings_menu.rs, extensions/planetary/planetary-app/src/lib.rs, extensions/planetary/planetary-app/src/lookahead.rs, extensions/planetary/planetary-app/examples/planetary_flight.rs (one line)</files>
  <behavior>
    - UserSettings: default round-trips through ron; a file with only `(clouds: Some(false))` loads with every other field None; unknown fields are tolerated; malformed text returns Err (not a panic); `load` of a missing path is Ok(None); `save` then `load` returns the same struct; save writes through a temp file and rename (test in a temp dir under the cargo target or std::env::temp_dir).
    - Mapping (unit tests in settings_menu.rs, `PlanetaryApp::new(AppSettings{..})`, no GPU, default features):
      * items contain the runtime ids listed in the action, with values equal to the app fields;
      * toggling `clouds` off sets `self.clouds = None`, on restores the template (quality and map kept); `cloud_quality` choice changes the template and the live settings;
      * toggling `post` off then on restores exposure, glare, size, streaks, auto exposure and RT as they were;
      * exposure, sun glare and sun size sliders write both the template and the live post settings;
      * sun mode: "follow" sets SunRun::Follow, "configured" restores sun_cfg, "day cycle" sets `SunRun::Cycle { day_minutes: DEFAULT_DAY_MINUTES }` (the configured minutes if sun_cfg is already a cycle) and "real time" sets Utc with `start_unix = settings.utc_start.unwrap_or(DEFAULT_UTC_START)` and `scale = settings.time_scale`, both kept in the app at construction (the same sky `resolve_sun` would give after a restart; the lib never reads a clock);
      * lookahead slider 0 gives `LookaheadParams::off()`, 3 gives the same params the example builds for 3 s;
      * RT items are disabled with "needs ARC_RT=1" when `rt_device` is false and enabled when true; with device, RT shadows on and casters off gives frustum_culling false, all RT off gives the configured culling back, casters on keeps culling and sets the app's rt_casters (same results as AppSettings::set_ray_tracing for the same inputs);
      * orbit detail disabled "needs --dataset" without a dataset; post items disabled "needs post" with post off; clouds disabled "needs post and atmosphere" when either is off;
      * startup Labels (dataset, topology, generator, relief, bathymetry scale, workers, present mode, RT device) are disabled "restart needed";
      * `apply_settings` with a changed id updates only that field of the held UserSettings and marks it dirty; nothing is written when persistence is off.
    - The existing set_ray_tracing test still holds its intent (warn without device; culling off only with device; RT off restores culling), rewritten against the pure rule if the field no longer changes.
    - tests/sdk_only.rs passes with the new deps listed.
  </behavior>
  <action>Per design decisions (3) and (4).

Deps: add `serde.workspace = true` and `ron.workspace = true` to planetary-app `[dependencies]` only (workspace Cargo.toml ~62-63 already defines them; serde has `derive`). Update tests/sdk_only.rs deliberately: the planetary-app list in `manifest_dependencies_are_sdk_and_planetary_only` becomes `["engine-sdk", "planetary-core", "planetary-dataset", "planetary-terrain", "ron", "serde"]` (sorted) and `serde` / `ron` join the allowed `use` roots for planetary-app src only (not planetary-core / terrain / examples); add a one-line comment why. Commit the Cargo.lock change. In the example replace `engine_render_wgpu::rt::ray_tracing_device_expected()` with `engine_sdk::ray_tracing_device_expected()` (re-exported in task 2) so the APP-02 guard, already red on master, is green again.

user_settings.rs: `UserSettings` with `#[serde(default)]` and only std types: runtime fields `clouds: Option<bool>, cloud_quality: Option<String> /* low|medium|high */, atmosphere, haze, post, auto_exposure, sun_streaks, orbit_detail, rt_casters: Option<bool>, exposure_ev, sun_glare, sun_size: Option<f32>, sun: Option<String> /* same tokens as --sun */, lookahead_s: Option<f64>, rt: Option<String> /* same comma-joined token as --rt (e.g. "shadows,ao,denoise"), parsed by RayTracingSettings::from_mode */`; hand-edit-only startup fields `dataset: Option<PathBuf>, topology, present_mode: Option<String>, generator: Option<u32>, relief, bathymetry_scale: Option<f64>, workers: Option<usize>`. `load` maps a missing file to Ok(None) and a read or ron error to Err(message with the path). `save` uses `ron::ser::to_string_pretty`, writes `<path>.tmp` then `std::fs::rename` (no torn file on a crash). Value validation and the CLI merge are task 4 (same module).

AppSettings (lib.rs): add `pub rt_device: bool` (default false) and `pub user_settings: Option<(std::path::PathBuf, UserSettings)>` (None = persistence off, the default for library and test runs). Add a pure `pub fn rt_culling(culling_cfg: bool, rt: Option<RayTracingSettings>, rt_casters: bool, rt_active: bool) -> (bool, bool)` returning (frustum culling, caster selection active) with the existing rules: culling is `culling_cfg && !(rt.is_some() && !rt_casters && rt_active)`, casters active is `rt_casters && culling_cfg && rt.is_some_and(|r| r.shadows)`. `set_ray_tracing` stores `rt`, `rt_casters` and `rt_device = rt_active` and keeps returning the warn bool, but no longer mutates `frustum_culling`; `with_clock` derives the app's `frustum_culling` and `rt_casters` through `rt_culling(settings.frustum_culling, ..., settings.rt_device)` and keeps `culling_cfg = settings.frustum_culling`. Grep every reader of `settings.frustum_culling` after `set_ray_tracing` (example, tests/orbit_review.rs, tests/replay_dump.rs set it directly and are unaffected) and rewrite the 261205-bgj unit test (~1725-1740) to assert the same three outcomes through `rt_culling` / the built app. This keeps one rule for startup and the menu.

lookahead.rs: add `LookaheadParams::with_horizon(h: f64) -> Self` (h > 0: `max_horizon_s: h, base_horizon_s: 0.5 * h, ..default()`, else `off()`), and use it in the example instead of the inline struct (the example's `lookahead` derivation stays otherwise unchanged).

PlanetaryApp new fields (ungated): `menu_open: bool`, `culling_cfg: bool`, `rt_device: bool`, `rt_casters_cfg: bool`, `post_cfg: engine_sdk::PostSettings` (always built from settings like today's `post`), `clouds_cfg: engine_sdk::CloudSettings` (always built), `lookahead_s: f64`, `utc_cfg: (f64, f64)` (start, scale as above), `startup_lines: Vec<(&'static str, String)>` (built in with_clock from settings: dataset dir or "procedural", topology name, generator, relief, bathymetry scale, workers, RT device on/off; present mode appended in `setup` from `scene.startup.present`), `user: Option<(PathBuf, UserSettings, bool /* dirty */)>`. `self.post = settings.post.then(|| post_cfg.clone())`, same for clouds.

settings_menu.rs (`mod settings_menu;` in lib.rs; a child module, so it can use PlanetaryApp's private fields): `impl PlanetaryApp { pub fn settings_items(&self) -> Vec<SettingItem>; pub fn apply_settings(&mut self, items: &[SettingItem], changed: &[&'static str]); }` plus the unit tests. Ids and widgets: `clouds` Bool, `cloud_quality` Choice ["low","medium","high"], `atmosphere` Bool, `haze` Bool, `post` Bool, `exposure_ev` Slider, `auto_exposure` Bool, `sun_glare` Slider, `sun_size` Slider, `sun_streaks` Bool, `sun` Choice ["configured","follow","day cycle","real time"], `orbit_detail` Bool, `lookahead_s` Slider 0..=10, `rt_shadows`, `rt_ao`, `rt_reflections`, `rt_denoise`, `rt_casters` Bool; slider bounds equal to the example's CLI validation for --exposure, --sun-glare, --sun-size (read them at planetary_flight.rs 449-487, keep one source by moving the bounds to pub consts in lib.rs if they are literals there). Apply: write the live field and the template; post on/off swaps `Some(post_cfg.clone())` / None; RT toggles edit `post_cfg.ray_tracing` (any of shadows/ao/reflections on gives `Some` keeping the other RayTracingSettings fields from the current value or `RayTracingSettings::default()`; all off gives None; denoise edits the Some value) and then recompute `(frustum_culling, rt_casters)` with `rt_culling(culling_cfg, rt, rt_casters_cfg, rt_device)`; sun uses `sun_run` directly (SunRun stays private); clouds on/off swaps `Some(clouds_cfg.clone())` / None. After applying, for each changed id write the matching UserSettings field (sun "configured" writes None; RT writes the comma-joined `--rt` token of the new combination, keeping `morph_blas` if it was on, or None when all effects are off) and set dirty. Disabled reasons exactly as in the must_haves.

Before writing the RT apply code, read the RT path in engine-render-wgpu (backend.rs `ray_tracing_active`, rt/mod.rs and where `PostSettings::ray_tracing` is consumed per frame) and confirm that switching shadows/ao/reflections/denoise on and off between frames, and `ray_tracing` between Some and None, is accepted (no pipeline or resource created only at startup); if it is not, or you cannot confirm it, grey the affected items with "restart needed" and record it in the summary for docs/limitations.md (task 5).

lib.rs input handling (ungated): F1 (non-repeat) toggles `menu_open`; without the `debug-overlay` feature print once "settings menu needs --features debug-overlay" instead. While `menu_open`, Esc closes the menu and is not passed to flight or quit. On every close (F1 / Esc) and on CloseRequested, if dirty: `user_settings::save`, print a one-line result, clear dirty, `tracing::warn!` on error. Under `#[cfg(feature = "debug-overlay")]` in `impl App`: `settings_menu` returns `self.menu_open.then(|| self.settings_items())` and `settings_changed` calls `apply_settings`.</action>
  <verify><automated>CARGO_TARGET_DIR=C:/development/gate-target cargo test -p planetary-app --lib && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p planetary-app --features debug-overlay --lib && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p planetary-app --test sdk_only -- --skip no_wall_clock_in_planetary_crates --skip wall_clock_only_in_telemetry_module && CARGO_TARGET_DIR=C:/development/gate-target cargo clippy -p planetary-app --all-targets -- -D warnings && CARGO_TARGET_DIR=C:/development/gate-target cargo clippy -p planetary-app --all-targets --features debug-overlay,raytracing -- -D warnings</automated></verify>
  <done>Items, mapping, RT culling rule and UserSettings tested in the default build; APP-02 guard updated and green; committed with Cargo.lock.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 4: Settings-file precedence as tested lib functions, example wiring</name>
  <files>extensions/planetary/planetary-app/src/user_settings.rs, extensions/planetary/planetary-app/src/lib.rs, extensions/planetary/planetary-app/examples/planetary_flight.rs</files>
  <behavior>
    - `is_reproducible_run(args)` is true when any of `--headless`, `--bench-descent`, `--bench-stream`, `--replay-path` is present, false otherwise.
    - `prepare(cli, path)` on a reproducible run returns `args == cli`, `persist == None` and never touches the file (test: path points at a malformed file, still no warning and no read error).
    - Missing file: `args == cli`, `persist == Some((path, UserSettings::default()))`.
    - Malformed file: `args == cli`, one warning naming the path, `persist == None` (so the file is never overwritten; test that its bytes are unchanged after a later `save` is impossible because persistence is off).
    - `file_args(file, cli)` turns file values into the equivalent flag tokens placed BEFORE the CLI tokens: `clouds: Some(false)` gives `--no-clouds`, `exposure_ev: Some(1.0)` gives `--exposure 1`, `rt: Some("shadows,ao")` gives `--rt shadows,ao`, `sun: Some("follow")` gives `--sun follow`, etc.; a `Some(true)` for a default-on switch emits nothing.
    - CLI beats file: a file token is dropped when the CLI contains any flag of the same setting (e.g. file `exposure_ev` vs CLI `--exposure`; file `clouds: Some(false)` is not dropped by anything because there is no `--clouds` flag, documented).
    - The --utc case: file `sun: Some("follow")` with CLI `--utc 2026-01-01T00:00:00Z` (or `--time-scale 60`, or `--sun utc`) emits no `--sun` token, so the example's real-time-sky rule (`(utc_arg.is_some() || time_scale.is_some()) && sun == Auto`, planetary_flight.rs ~745) still fires.
    - A bad file value (exposure out of the CLI range, unknown sun/rt/topology/cloud-quality/present-mode token, generator not 1..=3, relief or bathymetry out of range, workers 0, NaN anywhere) emits no token and one warning; the other fields still apply.
    - Combinations the example rejects are never produced from the file: file `generator` is dropped with a warning when a dataset is set by the file or the CLI (read the conflict checks at planetary_flight.rs ~590-660 and mirror every one that a file field can trigger).
  </behavior>
  <action>Per design decision (4), implemented so every derived rule of the example stays exactly as it is: the file is translated into CLI tokens that the existing, unchanged parse loop reads before the real CLI tokens. That avoids re-checking each derived default (post, lookahead.unwrap_or, utc_start, workers, upload) because they see the same variables a user typing the flags would produce.

In user_settings.rs add (pure, std only, unit tested in the same file):
```rust
pub fn is_reproducible_run(cli: &[String]) -> bool;
pub fn file_args(file: &UserSettings, cli: &[String]) -> (Vec<String> /* file tokens */, Vec<String> /* warnings */);
pub struct Prepared { pub args: Vec<String>, pub warnings: Vec<String>, pub persist: Option<(std::path::PathBuf, UserSettings)> }
pub fn prepare(cli: &[String], path: &std::path::Path) -> Prepared; // args = file tokens ++ cli
```
Field to flag table (one const table, and each entry lists the CLI flags that override it): clouds -> `--no-clouds`; atmosphere -> `--no-atmosphere`; haze -> `--no-haze`; post -> `--no-post`; auto_exposure -> `--no-auto-exposure`; orbit_detail -> `--no-orbit-detail`; sun_streaks -> `--sun-streaks`; rt_casters -> `--rt-casters`; cloud_quality -> `--cloud-quality`; exposure_ev -> `--exposure`; sun_glare -> `--sun-glare`; sun_size -> `--sun-size`; sun -> `--sun` (overridden by `--sun`, `--utc`, `--time-scale`); lookahead_s -> `--lookahead`; rt -> `--rt`; dataset -> `--dataset`; topology -> `--topology`; generator -> `--generator`; relief -> `--relief`; bathymetry_scale -> `--bathymetry-scale`; workers -> `--workers`; present_mode -> `--present-mode`. Validate each value with the same parser or range the example uses: move the example's numeric bounds to pub consts in lib.rs if they are literals (task 3 may already have done this for the sliders) and use `RayTracingSettings::from_mode`, `SunSetting::parse`, `TopologyKind::parse`, the cloud-quality parser and the present-mode token set; if a parser lives only in the example (e.g. `parse_present_mode`), move it into the lib and call it from both. Format floats with `{}` so they re-parse exactly.

Example (planetary_flight.rs): replace `let mut args = std::env::args().skip(1);` with `let cli: Vec<String> = std::env::args().skip(1).collect(); let prep = planetary_app::user_settings::prepare(&cli, std::path::Path::new(planetary_app::user_settings::USER_SETTINGS_FILE));`, print each warning as `warning: planetary_flight.ron: ...`, print one line saying whether the file was used, and iterate `prep.args`. After the settings are built set `settings.user_settings = prep.persist`. Nothing else in the example changes (APP-02: the example only names planetary_app and engine_sdk; no serde or file IO there). Any CLI usage error caused by a file token would be a bug in the validation above; add a lib test that feeds every emitted token list of the tests through the same validation table to guard it.</action>
  <verify><automated>CARGO_TARGET_DIR=C:/development/gate-target cargo test -p planetary-app --lib user_settings && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p planetary-app --example planetary_flight && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p planetary-app --test sdk_only -- --skip no_wall_clock_in_planetary_crates --skip wall_clock_only_in_telemetry_module && CARGO_TARGET_DIR=C:/development/gate-target cargo clippy -p planetary-app --all-targets -- -D warnings</automated></verify>
  <done>Precedence (defaults < file < CLI, the --utc case included), reproducible-run exclusion, bad-value warnings and parse-error persistence-off are unit tested in the lib; the example only calls `prepare`; committed.</done>
</task>

<task type="auto">
  <name>Task 5: Offscreen PNG of the menu, docs, gates</name>
  <files>extensions/planetary/planetary-app/tests/settings_menu_png.rs, .gitignore, docs/sdk-usage.md, docs/limitations.md, docs/architecture/adr/0018-debug-overlay-placement-and-font-licences.md</files>
  <action>Per design decision (5).

Add `planetary_flight.ron` and `planetary_flight.ron.tmp` to the root .gitignore.

PNG test `tests/settings_menu_png.rs`, `#![cfg(feature = "debug-overlay")]`: build `PlanetaryApp::new(AppSettings::default())` (post off, so the software adapter does not crash), `Runtime::new(Engine::new(EngineConfig::default()), WgpuBackend::new_offscreen(1280, 720))` (skip with a printed line when no adapter, as replay_dump does), send `app.input(KeyPressed F1)` through the runtime, run 3 frames with `rt.frame_with(&mut app, 1.0/60.0, |b, a| host.stage(b, a, 1.0, 1.0/60.0))` using `engine_sdk::OverlayHost`, read `read_offscreen_rgba8`, render the same with the menu closed and assert that a central region differs by more than a few thousand pixels. Then, unless `scene.caps.software` / the adapter is software (the HDR post chain crashes WARP), render a second open-menu frame from an app built with `post: true` so the post, exposure and cloud items are enabled (`settings_menu_post.png`); otherwise print that it was skipped. When `ARC_SETTINGS_PNG_DIR` is set, write `settings_menu.png` (and `settings_menu_closed.png`) there with the png dev-dependency. Run it with `ARC_SETTINGS_PNG_DIR=D:/arc-frames` and then open D:/arc-frames/settings_menu.png (and settings_menu_post.png when written) with the Read tool and look at it yourself: every item readable, greyed items visibly greyed with their reason, the window fits inside 1280x720 or scrolls, no overlap with the F3 overlay position (top-left). Fix and re-render until it looks right; describe what you saw in the summary.

Docs: docs/sdk-usage.md gets a section "Settings menu (F1) and settings file" after the F3 section: how to run (`cargo run --release -p planetary-app --features debug-overlay --example planetary_flight`; state plainly that the cargo feature is the price of the menu, because default builds stay egui-free; without it the settings file is still read at start and F1 prints a hint), F1 / Esc, what is live, what is greyed and why, the file name and location (current directory), precedence defaults < file < CLI, reproducible runs ignore it, `--no-*` flags can only turn things off (turn them back on in the menu or the file), and the SDK hooks `App::settings_menu` / `App::settings_changed` with `SettingItem` / `SettingValue`; keep `fn overlay_frame` and every existing flag mention. Change the "read-only" sentence of the F3 section only as far as needed (F3 stays read-only). docs/limitations.md: replace the "The overlay is read-only" bullet with: F3 overlay read-only; F1 menu covers runtime settings only; startup values need a restart and are set by flags or by editing the file; dev-only flags (headless, perf-log, replay, bench, dump, diagnostics, upload, retain) are CLI-only; keyboard navigation limited to arrows/Enter/Space (no Tab); the menu needs the debug-overlay feature; it has not been looked at in a window by a human yet; `ray_tracing_device_expected()` ignores surface support, so RT items can be offered and the windowed run can still fall back to raster (the backend warns); plus any RT item task 3 could not confirm as switchable mid-run. ADR-0018: append an "Addendum (2026-12-05): interactive settings window" stating the F1 window, input translated from engine `InputEvent` in engine-sdk (not egui-winit, unchanged), pointer press/wheel over the window consumed, settings data types in engine-diagnostics so apps stay egui-free, planetary persistence in the app; keep every literal docs_policy requires.

Gates (all with CARGO_TARGET_DIR=C:/development/gate-target): `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets -- -D warnings`; the same with `--features planetary-app/raytracing`, with `--features planetary-app/debug-overlay`, and with `--features engine-sdk/egui-overlay`; `cargo test -p debug-ui -p engine-diagnostics -p engine-platform`; `cargo test -p engine-sdk` and `--features egui-overlay`; `cargo test -p xtask --locked`; `cargo run -p xtask -- check-deps`; `cargo deny check`; then the planetary-app integration suite ONCE in the background with its log on D: (command in the context rules) and read the log tail when it finishes. If deny or check-deps complain about serde/ron in planetary-app, fix the configuration narrowly and say so in the summary.</action>
  <verify><automated>export CARGO_TARGET_DIR=C:/development/gate-target; ARC_SETTINGS_PNG_DIR=D:/arc-frames cargo test -p planetary-app --features debug-overlay --test settings_menu_png -- --nocapture && test -f D:/arc-frames/settings_menu.png && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --features planetary-app/raytracing -- -D warnings && cargo clippy --workspace --all-targets --features planetary-app/debug-overlay -- -D warnings && cargo clippy --workspace --all-targets --features engine-sdk/egui-overlay -- -D warnings && cargo test -p xtask --locked && cargo run -p xtask -- check-deps && cargo deny check && grep -q "planetary_flight.ron" C:/development/Ar-c_engine/docs/sdk-usage.md && grep -q "F1" C:/development/Ar-c_engine/docs/limitations.md</automated></verify>
  <done>The menu PNG exists on D:/arc-frames and was inspected by the executor; docs, limitations and ADR addendum updated; all gates green and the integration log clean; committed; SUMMARY written.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| settings file to app | ./planetary_flight.ron is user-editable text parsed at start and rewritten by the menu |
| OS input to egui | window events translated into egui events while the menu is open |

## STRIDE Threat Register

| Threat ID | Category | Component | Disposition | Mitigation Plan |
|-----------|----------|-----------|-------------|-----------------|
| T-bic-01 | T | user_settings::load / example seeding | mitigate | ron parse errors become Err (no panic); each value passes the same parser and range check as its CLI flag, invalid values warn and are ignored |
| T-bic-02 | D (data loss) | user_settings::save | mitigate | a file that failed to parse disables saving for the run; writes go to a temp file then rename; only touched fields change |
| T-bic-03 | R | reproducible runs | mitigate | --headless, --bench-*, --replay-path never read or write the file, so goldens and replays stay deterministic |
| T-bic-04 | D | input forwarding | mitigate | non-finite cursor and scale values sanitised; releases, resize, focus and close never consumed so flight cannot get stuck |
| T-bic-05 | I | settings file content | accept | holds only render toggles and paths the user chose; written to the current directory, no secrets |
</threat_model>

<verification>
- `cargo test -p debug-ui`, `-p engine-sdk --features egui-overlay`, `-p planetary-app --lib` (default and `--features debug-overlay`) green; precedence tests (task 4) green.
- Default builds name no egui (clippy and tests without the overlay features pass; check-deps green).
- D:/arc-frames/settings_menu.png inspected by the executor.
- Gates listed in task 5 green; integration suite run once, log on D:.
</verification>

<success_criteria>
F1 in a `--features debug-overlay` flight opens a game-style settings window whose toggles, choices and sliders change the running flight immediately, persist to ./planetary_flight.ron and are restored at the next plain start, with CLI flags still winning and reproducible runs untouched; the engine core stays planet-agnostic and the default build egui-free.
</success_criteria>

<output>
After completion, create `.planning/quick/261205-bic-in-engine-settings-box-f1/261205-bic-SUMMARY.md`
</output>
