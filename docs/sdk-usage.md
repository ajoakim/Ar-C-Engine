# SDK Usage Guide

How to build, run and extend applications on the engine SDK (`engine-sdk`, tier 5). Everything here is copied from the source or an example header, or was run while writing this guide; where a snippet is an excerpt, its source file is named. Use `--release` for anything you fly: debug builds are several times slower. The repo pins Rust 1.99.0 (`rust-toolchain.toml`).

## Running the examples

There are three examples. Only the SDK crate is needed to build the first; the others live in extensions that use the SDK.

### `triangle` (SDK smoke test)

```sh
cargo run -p engine-sdk --example triangle
```

Opens a window with a rotating RGB triangle. WASD moves the camera, input events are logged, Esc or closing the window exits. It takes no flags and has no headless mode (source: `crates/engine-sdk/examples/triangle.rs`).

### `basic_scene` (conventional 3D reference app)

```sh
cargo run --release -p conventional-3d --example basic_scene
cargo run --release -p conventional-3d --example basic_scene -- --model path/to/model.glb
cargo run -p conventional-3d --example basic_scene -- --headless 30
```

A lit, textured glTF scene with a directional light and a fly camera. Usage from the example: `basic_scene [--model <path.glb>] [--headless <frames>] [--instances <n>] [--gpu-instancing] [--hzb] [--shadows] [--contact-shadows] [--shadow-res <n>] [--shadow-distance <m>] [--lights <n>] [--cluster] [--local-shadows] [--ao] [--probes]`. Controls: WASD/arrows move, E/Space up, Q/Ctrl down, Shift boost, hold the right mouse button to look, Esc quits. `--headless <n>` runs n frames on the null backend and exits non-zero if the last frame had no draws (it printed `30 frames, 10 draws in last frame, 30 submits` when this guide was written). If the model fails to import, a procedural cube is used.

Instancing (Phase 24, ADR-0036): `--instances <n>` adds `n` cubes on a grid as one instance bucket (one draw call whatever `n`; `--instances 100000` is the 100k reference scene), `--gpu-instancing` culls them in a compute pass into indirect draws (default: the CPU cull with direct draws; the same picture, tested), and `--hzb` adds the depth-pyramid occlusion cull (off by default, needs `--gpu-instancing`). `--headless 30 --instances 1000` prints `1000 instances in 1 bucket(s)` after the usual line. Building with `--features egui-overlay` (`cargo run --release -p conventional-3d --features egui-overlay --example basic_scene -- --instances 100000 --gpu-instancing`) lets F3 show the GPU report: adapter and capabilities, `instances`, `instances drawn`, `instance draw calls` and the GPU time of `instance-cull`, `scene`, `instance-draw`, `depth-pyramid`, `occlusion-cull`, `instance-draw-late` (CPU encode times with a notice on a device without timestamp queries). In your own app: push an `InstanceBatch` (mesh, material, local bounding sphere from `bounding_sphere`, world-space `InstanceTransform`s) to `SceneState::instances` and set `SceneState::instancing` (`gpu_cull`, `max_distance`, `occlusion`; all off by default); the example's `conventional_3d::instances::grid_batch` is a worked layout. `WgpuBackend::set_multi_draw(true)` is a measured-and-off option (ADR-0036). The GPU tests (`cargo test -p engine-sdk --features egui-overlay --test instancing_gpu`, `cargo test -p conventional-3d --test gpu_instancing`) write their pictures to the directory named by the environment variable `ARC_INSTANCE_PNG_DIR` when it is set; they skip without a hardware adapter.

Lights and shadows (Phase 25, ADR-0037): `--shadows` renders cascaded sun shadows (4 cascades; `--shadow-res <n>`, a power of two from 256 to 8192, and `--shadow-distance <m>` set the resolution and reach), `--contact-shadows` adds screen-space contact shadows; both are off by default and F3 lists the GPU time of `shadow-cascades` and `contact-shadows`. In your own app: set `SceneState::shadows` (`ShadowSettings`, `enabled`) and `SceneState::contact_shadows`; point and spot lights come from `SceneState::lights` (`Light`, at most 16). The GPU tests (`cargo test -p conventional-3d --test gpu_shadows`, `cargo test -p planetary-app --test planet_shadows`) write pictures to the directory named by `ARC_SHADOW_PNG_DIR` when set and skip on software and paravirtual adapters.

Clustered lights, ambient occlusion and probes (Phase 26, ADR-0038, ADR-0039; all off by default): `--lights <n>` adds `n` small point lights around the props (more than 16 use the storage light pool, up to 1024), `--cluster` culls them per view cluster in the `cluster-cull` compute pass (without compute, or with `ARC_GPU_CAPS=none`, the frame loops over the pool: the same picture, slower), `--local-shadows` lets the 4 most important point or spot lights cast shadows from an atlas of at most 24 tiles, `--ao` adds ground-truth ambient occlusion (passes `ao-depth`, `ao`, `ao-denoise`, `ao-apply`) and `--probes` bakes an irradiance probe volume of the props and uses it instead of the constant ambient. `--headless 3 --lights 40 --cluster --local-shadows --ao --probes` prints `40 lights, clusters on, local shadows 4, ao on, probes on`. In your own app: `SceneState::clusters` (`ClusterSettings`), `local_shadows` (`LocalShadowSettings`), `ao` (`AoSettings`: `radius`, `intensity`, `denoise_radius`, `depth_sigma`), and `probes` (`ProbeVolume` from `bake_probe_volume`, or `ProbeVolume::new` for explicit coefficients) with `probe_settings` (`enabled`, `strength`). The GPU tests (`cargo test -p conventional-3d --test gpu_lighting`, `cargo test -p engine-render-wgpu --test clusters_gpu --test ao_gpu`) write pictures to the directory named by `ARC_LIGHT_PNG_DIR` when set; the ones that go through `Runtime` skip on software and paravirtual adapters, the parity tests also run on the software adapter.

Image quality (Phase 27, ADR-0040, ADR-0041; all off by default, the HDR chain turns on when any is set): `--taa` adds temporal anti-aliasing (jitter, motion vectors, neighbourhood-clamped history; passes `velocity`, `taa`), `--render-scale <0.5 to 1>` renders the scene at that fraction of the window and reconstructs it with the temporal upscaler (implies `--taa`), `--oit` blends draws with a base-colour alpha below 1 without sorting (passes `oit-accum`, `oit-resolve`), `--tonemap <aces|reinhard|clamp|filmic|neutral>` picks the tone-map operator, `--vignette <0..1>` and `--lut <file.cube>` run the `grade` pass (a 3D look-up table and a vignette), and `--auto-exposure-hist` meters exposure with a luminance histogram in compute passes (`exposure-hist`; without compute the grid meter is used). `--headless 3 --taa --render-scale 0.7 --oit` prints `post on, taa on (render scale 0.7), oit on, ...`. In your own app: `SceneState::post` with `PostSettings::taa` (`TaaSettings`: `render_scale`, `jitter_phases`, `feedback_min`, `feedback_max`, `cut_distance_m`), `PostSettings::grade` (`GradeSettings`: `lut` from `ColorLut::from_cube`, `lut_strength`, `vignette`, `vignette_radius`), `AutoExposure::histogram`, and `SceneState::oit` (`OitSettings`, `enabled`). Set `SceneState::taa_cut` for one frame after a camera cut or teleport and list draws that move by themselves in `SceneState::taa_motion` (`DrawMotion`); the runtime fills `PostSettings::prev_view_proj` and `frame_index` itself. The GPU tests (`cargo test -p engine-render-wgpu --test taa_gpu --test oit_gpu --test finish_gpu --test exposure_hist_gpu`) skip on software and paravirtual adapters.

Atmosphere and volumetrics (Phase 28, ADR-0042, ADR-0043; all off by default): `--atmosphere` puts a sky with aerial perspective in `basic_scene` (`--sun-elevation <deg>`, `--aerial-scale <k>` stretches the haze distance, `--compute-atmosphere` builds the tables in compute), and `--fog <density per metre>` adds the froxel volumetric fog (`--fog-g <g>` sets the phase anisotropy, `--fog-distance <m>` the range); with shadows on the sun shows light shafts. Fog passes are `fog-inject`, `fog-light`, `fog-integrate`, `fog-apply` (F3 timings); without compute the fog is skipped. In your own app: `PostSettings::atmosphere` (`AtmosphereSettings::ground_scene`, `aerial_distance_scale`, `compute_tables`, `AtmosphereTables::sun_light` for the matching directional light) and `PostSettings::fog` (`FogSettings`, `FogLayer` height layers). The GPU tests (`cargo test -p engine-render-wgpu --test atmosphere_compute_gpu --test fog_gpu`, `cargo test -p conventional-3d --test gpu_atmosphere --test gpu_fog`) skip on software and paravirtual adapters; set `ARC_ATMO_PNG_DIR` or `ARC_FOG_PNG_DIR` to write the pictures.

### `planetary_flight` (planetary reference app)

```sh
# Interactive free flight
cargo run --release -p planetary-app --example planetary_flight

# Scripted orbit-to-surface descent with a per-frame CSV log
cargo run --release -p planetary-app --example planetary_flight -- --descent --perf-log flight.csv

# Headless smoke run on the null backend (deterministic)
cargo run -p planetary-app --example planetary_flight -- --headless 30

# Headless descent benchmark with per-altitude-band statistics
cargo run --release -p planetary-app --example planetary_flight -- --bench-descent
```

`--headless 30` printed `planetary_flight headless (hex): 30 frames, 53 draws in last frame, 120 meshes` when this guide was written. The complete flag list is the `USAGE` constant of the example; the planetary-app README documents each flag and the CSV columns.

| Flag | Meaning |
|------|---------|
| `--topology <hex\|cube>` | Planet topology (default `hex`); other values are a usage error |
| `--debug-cells` | Colour cells by level and id |
| `--headless <frames>` | Null backend, workers awaited every frame |
| `--descent`, `--ascent` | Scripted descent or ascent instead of the interactive camera |
| `--frames <n>` | Exit after n frames |
| `--perf-log <file.csv>` | One telemetry CSV row per frame |
| `--no-console` | Suppress the console telemetry summary |
| `--bench-descent`, `--budget-ms <ms>`, `--strict` | Headless descent benchmark; per-band p95 budget (default 16.7); exit non-zero on a miss |
| `--bench-stream`, `--fast`, `--settle`, `--no-adaptive`, `--frame-ms <ms>`, `--out <file.csv>` | Streaming harness and its controls |
| `--diagnostics` | Per-frame churn counters in the perf log, console line and `--out` |
| `--retain-frames <n>` | Frames a culled split cell stays split (default 8, 0 disables) |
| `--present-mode <fifo\|mailbox\|immediate\|auto>` | Surface present mode (default `fifo`) |
| `--frame-latency <1\|2\|3>` | Maximum frames in flight (default 2) |
| `--planet-seed <n>` | Start a generated planet from a seed; without `--archetype` the seed picks `rocky-airless`, `desert` or `ice`. Cannot be combined with `--dataset` or `--generator` |
| `--archetype <name>` | Force the generated archetype (`rocky-airless`, `desert`, `ice`); unknown names exit with an error |
| `--generator <1\|2\|3>` | Terrain generator version (default 2; 3 adds hills and mountains, ADR-0020) |
| `--relief <scale>` | Relief exaggeration for generator 3 (0.1 to 8, default 1.0; ignored below 3) |
| `--bathymetry-scale <scale>` | Scale of the sea-floor relief under water (dataset planets only, 0.1 to 10, default 1.0) |
| `--workers <n>` | Terrain worker threads (at least 1). Default: windowed flights use available cores minus 2, clamped to 2..8; benches and headless runs keep the library default of 2 |
| `--record-path <file>` | Record the flown camera path (free flight or `--descent`/`--ascent`) and write it on exit |
| `--replay-path <file>`, `--replay-step <s>` | Replay a recorded path at a fixed sim step per frame (default 1/30), windowed or with `--bench-stream`; header gives the default `--generator`/`--relief`/`--topology`, explicit flags override with a warning |
| `--dump-frames <dir>`, `--dump-every <n>` | PNG dump of replayed frames (default every 30); prints the command of the offscreen `replay_dump` test, which does the rendering |
| `--no-haze` | Turn the altitude haze and sky colour off |
| `--no-atmosphere` | Keep the plain haze but drop the sun-tinted sky and the limb ring (ADR-0019) |
| `--no-post` | Turn the HDR post chain off (default on for windowed flights): the scene otherwise renders into an Rgba16Float target, space is black with a procedural star field, bloom is added and ACES filmic tone mapping applied (plan 15-01) |
| `--no-clouds` | Turn the cloud layer off (default on with the physical atmosphere, plan 15-04): a global cloud shell between 1 and 6.5 km plus a cirrus slab at 9.5 km, procedural weather (narrow equatorial band, dry subtropics, storm-track vortices and fronts, trade cumulus and stratocumulus decks) rendered at half resolution and casting shadows on the ground and sea |
| `--cloud-quality <low\|medium\|high>` | Cloud march quality (default medium; about 0.16, 0.3 and 0.54 ms added at 1080p on the measured GPU when the planet fills the frame, 1.6 ms for medium looking straight down from 400 km) |
| `--no-auto-exposure` | Turn the automatic exposure off (default on with the post chain, plan 15-05: the mean log luminance of the lit part of the frame is moved towards a key of 0.14 by 15 percent per frame, clamped to -1..+4 stops around `--exposure`, so a terminator or night view is not black and a bright disc not clipped) |
| `--no-orbit-detail` | Keep the configured terrain refinement threshold at every altitude (default on for `--dataset` planets, plan 15-05: the threshold falls smoothly to 0.35 of its value between 500 and 3000 km altitude so coasts and land colour from orbit are not whole hexagons; about 4 times more cells on the disc at 9000 km) |
| `--shadows` | Cascaded sun shadows near the ground (default off; ADR-0037): the app feeds the generic shadow settings, strongest at the surface and faded out at `--shadow-altitude` |
| `--shadow-altitude <m>` | Altitude above the surface at which the shadows have faded out (default 5000; must be positive) |
| `--gpu-cull` | Cull the drawn cells (horizon and view frustum) in a compute pass on the GPU and draw them with indirect draws, instead of on the CPU (plan 16-02, ADR-0028; default off: it must win its benchmark first). Needs compute shaders and indirect execution on the adapter (Vulkan, DX12 and Metal; most GL adapters lack them); without them the CPU test runs unchanged and the flag has no effect. The GPU test is conservative (it keeps every cell the exact CPU test keeps; at most a few cells at the horizon edge are drawn that the CPU would have skipped) and never feeds back: selection, streaming and collision stay on the CPU. Measured result in `.planning/phases/16-gpu-offload/16-02-SUMMARY.md` |
| `--gpu-gen <decode,detail,colour,cell\|all\|none>` | GPU generation paths in the render-loop streaming stage (Phase 32, ADR-0047; default `none`, all-CPU: every path stays off unless the measured verdict says it wins, see `.planning/research/gpu-streaming-hitch.md`). `detail` computes the grid positions and normals of the drawn cube-sphere cells on the GPU in budgeted batches and, once the batch's fence has signalled (polled, never waited for), writes them into the vertex buffer of the cell's CPU mesh on the GPU; until then and after any failure the CPU mesh is what you see. `colour` also produces the GPU colour tiles and, once their fence has signalled, writes each tile's texel at every grid vertex into the land-colour attribute of the drawn cell's vertex buffer on the GPU (Phase 33, ADR-0048; vertex rate, only for meshes with the colour layout, that is dataset planets with a colour layer; the water colour, morph colours and the shoreline field stay CPU, and procedural cells keep their CPU colours). `cell` (Phase 34, ADR-0049) builds, from CPU-prepared inputs, the surface attribute (`uv`) and the geomorph target (position, uv and normal at the parent level) of the grid vertices on the GPU and, once the fence has signalled, writes them into the drawn cell's vertex buffer (uv, morph position, morph uv and the packed morph normal, at the offsets of the vertex layout; `all` includes it). It covers cube cells of generator-v3 earth-like terrain and dataset planets; desert, ice and airless surfaces, `--debug-cells` and layouts without morph attributes keep their CPU cells (counted as skipped), skirts, indices, the colours and the morph surface word are never written, and the CPU still builds and draws every cell first, so it has no end-to-end win. Generic API: `ComputeHost::scatter_pack(key, index, vertex_buffer, PackScatterSpec)` and its CPU twin `pack_scatter_cpu`. `decode` selects the quantised tile stream of the dataset bench and has no consumer in the cell path (ADR-0049 records why). The hex topology has no GPU kernel (use `--topology cube`). Precedence: `ARC_GPU_CAPS=none` beats everything, then `--gpu-gen`, then the environment variable `ARC_GPU_GEN` (same list), then the per-path variables `ARC_GPU_TERRAIN=1` and `ARC_GPU_COLOUR=1` of Phases 30 and 31 (`ARC_GPU_DECODE=0` stays a kill switch for the decode kernel), then the default. Counters, per-dispatch times (`dispatch:terrain_detail`, `dispatch:gpu_colour`, `dispatch:gpu_cell`, `dispatch:tile_decode`), resident and peak bytes and a fallback reason show in the overlay (F3) and as the last CSV columns (`gpu_decode_ms` to `gpu_submitted`) |
| `--gpu-batch <tiles>` | Tiles per GPU batch (default 4; at least 1). One batch is prepared on a worker thread and submitted per frame at most |
| `--gpu-upload-kb <kib>` | Kept GPU output bytes one frame may submit (default 1024) |
| `--cloud-map <file.pgm>` | Use a real cloud cover map (8-bit binary PGM, equirectangular, 0 clear to 255 overcast, north at the top, longitude -180 to 180 left to right) instead of the procedural one |
| `--rt <shadows\|ao\|reflections\|all>` | EXPERIMENTAL hardware ray tracing (ADR-0029; needs a build with `--features raytracing` and an adapter with ray query, otherwise ignored with a warning; `ARC_RT=1` must also be set in the environment (required: without it the RT device is not opened and frustum culling stays on); `ARC_RT_BACKEND=dx12\|vulkan` picks the API). Comma-combinations work (`shadows,ao`). The modifier token `denoise` (`--rt all,denoise`, `ARC_ORBIT_RT=all,denoise`; default off, not part of `all`, does nothing alone) blue-noise samples the rays, accumulates the visibility over frames with reprojection (blend 0.1, neighbourhood clamp, history rejected on depth mismatch, off-screen, resize, first frame; faster blend after the sun or moon moves more than 0.05 degrees), filters it with a 5x5 depth- and normal-aware filter and fills isolated missed water mirror rays; the runtime fills `PostSettings::camera_motion_m` (f64 camera delta, cast after subtraction) and `history_reset` itself, apps leave them default, and it advances `RayTracingSettings::frame` every frame while `denoise` is on. Shadow cost modifiers (quick 261205-clm; each off by default, not part of `all`, does nothing alone; one parser, `RayTracingSettings::apply_token`, for the CLI, the settings file and the F1 menu; out-of-range values are ignored with the default kept): `shadow_rays=<1..16>` sets the sun rays per pixel (default 4; the moon takes half, at least 1); `shadow_half` traces sun and moon shadows at half resolution (one source pixel per 2x2 block) and upsamples them with depth and normal weights; `shadow_km=<km>` (finite, > 0) traces shadow rays only for pixels nearer than that distance from the camera, farther pixels stay unshadowed. Example: `--rt shadows,shadow_half,shadow_km=100`. Ray-traced sun and moon shadows, sky visibility and water mirror rays in the deferred lighting step; also disables frustum culling so shadow casters outside the view exist. Off by default |
| `--rt-casters` | With `--rt shadows` or `all`: keep frustum culling on (raster draws are the culled set) and submit the off-screen cells whose shadow can reach the view to the acceleration structure only (`RenderItem::with_rt_only`, `FramePacket::rt_only_draws`; the planetary app relaxes the view frustum along the sun and moon directions by the shadow reach of the planet relief, 16-04d, ADR-0029 addendum). Default off: `--rt` alone turns frustum culling off only when the RT device is active (`ARC_RT=1`, `raytracing` build, ray-query adapter); otherwise culling stays on and a warning is printed. `ARC_ORBIT_RT_CASTERS=1` in `orbit_review` |
| `--exposure <ev>` | Exposure of the post chain in stops (default -0.7, range -12 to 12) |
| `--sun-glare <scale>` | Strength of the veiling glare around the sun in the post chain (default 1, range 0 to 8; 0 disables the glare passes). The sun disc is drawn at its true radiance (tens of thousands of times a lit white surface) and saturates after exposure; pixels above 8 times the display white feed a six-level blur pyramid (a quarter of the screen size and below) whose level weights follow a power-law point-spread function (tail exponent 2.5, a little flatter than the 3 of Spencer et al. 1995, so the halo reads at screen sizes). The source strength is the logarithm of the exposed luminance (a perceptual saturation, not radiometric), so a low sunset sun blows out about as much as a noon sun and a sun emerging over the limb grows with the visible part of its disc. The result is added before the bloom, so a soft halo of a few degrees surrounds the sun. The passes are skipped when the sun is behind the camera or well outside the frame, and find no source at night (the Moon never reaches the threshold and gets no glare). Measured about 0.18 ms at 1080p on the measured GPU (budget 0.3 ms; the ignored GPU test asserts the best of six frames) |
| `--sun-size <scale>` | Multiplier of the sun disc's angular size (default 1, the true radius of 0.267 degrees, range 0.1 to 16). Values above 1 are an artistic choice: the disc keeps its radiance, so it only gets wider; the sun's light on surfaces and the penumbra are unchanged |
| `--sun-streaks` | Add faint lens diffraction streaks (a six-bladed aperture) and three ghosts along the line through the screen centre, scaled by the flux the glare pyramid holds at the sun (default off, needs the glare) |
| `--sun <auto\|utc\|follow\|fixed:x,y,z\|subsolar:lat,lon\|cycle[:minutes]>` | Sun placement. `auto` (default): a dataset (real Earth) planet gets the real-time sky, a procedural planet with the HDR chain a fixed sun at the subsolar point 10 N, 5 W, and a procedural planet without it the headlight sun. `utc`: the sun and the moon stand where they do at the current UTC time and move with simulation time (ADR-0027). `follow` is a headlight sun with no night side (continuous over the poles, rising to the zenith inside 20 degrees of a pole); `fixed:x,y,z` is the direction towards the sun in world axes; `subsolar:lat,lon` puts the sun overhead at that point (degrees), giving a day side, a terminator and a night side; `cycle[:minutes]` turns the planet once every that many real minutes (default 24) from the subsolar point 10 N, 5 W |
| `--utc <YYYY-MM-DDThh:mm:ssZ>` | Start instant (UTC, ISO-8601) of the real-time sky instead of the current time; selects `--sun utc` unless another sun is given. Recorded paths store the sun mode, the start instant and the time scale, so replays reproduce the same sun and moon |
| `--time-scale <x>` | Sky seconds per second of simulation time for `--sun utc` (default 1; 3600 is one hour per second, 0 pauses the sky); selects `--sun utc` unless another sun is given |
| `--always-reselect` | Run the LOD selection every frame (same result, slower; for comparisons) |
| `--lookahead <seconds>` | Longest horizon of the velocity lookahead (default 3; 0 turns it off; off for `--bench-descent` and `--headless`): the terrain also selects for the camera pose predicted that far ahead and requests the cells only that pose needs at the lowest priority |
| `--upload-kb <kib>` | Cap on bytes uploaded to the GPU per frame (default 384 for flights, 0 = unlimited; unlimited for `--bench-descent` and `--headless`); finished cells beyond it wait for the next frame, current-view cells first |
| `--dataset <dir>` | Load a baked dataset pack (`index.bin` and `tiles.pack` written by `planetary-bake`; plus the colour layer `colour.idx`, `colour.pack`, `colour_water.idx`, `colour_water.pack` when `planetary-bake bake-colour --pack <dir> --source <rgb.tif>` has added one: then every vertex carries a real image colour that also morphs with the geometry, the water mask selects land or water colour, and the fragment shader adds world-fixed albedo and bump detail below the colour resolution; otherwise the altitude palette is used; plus the surface class layer `water.idx`, `water.pack` when `planetary-bake bake-water --pack <dir>` has added one (about two minutes on the Earth pack, no source raster needed): then the sea is the below-sea-level region connected to the global ocean, a depression that the sea does not reach (the Qattara depression, Death Valley, the Danakil) is land with its real negative heights, and lakes (Victoria, the Great Lakes, the Caspian, the Dead Sea) are inland water flat at their own level, while a pack without it keeps the old rule that every point at or below zero is sea; `planetary-bake probe-water --pack <dir> LAT,LON ...` prints the class a point gets) instead of the procedural terrain: real heights, flat water with a depth tint, both topologies. Default is the procedural planet; cannot be combined with `--generator`; `--relief` still applies to land. A scripted descent or `--bench-descent` then ends over the Himalaya unless `--target` says otherwise |
| `--dataset-detail <metres>` | With `--dataset`: cap in metres of the invented fine detail on mesh levels finer than the data (default 120, on; `0` turns it off). The detail is zero-mean, never exceeds the cap, and follows the data: amplitude by local relief, damped on glacier ice and sand, ridged on rugged ground, varied from district to district by a smooth field, warped so it has no grid look, and faded out beside water. The fragment detail of the colour layer fades with the metres a pixel covers (full within a few kilometres, gone beyond about 45 m per pixel, roughly 30 km up) so far views show the real relief and the base map |
| `--target <lat,lon>` | Degrees: the scripted descent or ascent ends (starts) over this point (default: the demo point, or the Himalaya with `--dataset`) |

Controls are the same as `basic_scene`. Immediate is a diagnostic present mode and can tear. A windowed run prints one startup line (adapter, requested and active present mode, supported modes, frame latency, monitor refresh) and shows `alt ... | ... km/s | hex L14` in the window title (ADR-0016).

## Writing an application

An application implements `engine_sdk::App` and is driven either by `run_app` (window and surface) or by a `Runtime` over any backend (headless).

### The `App` trait

`setup` creates GPU resources and fills the scene, `input` receives events, `update` advances the app and returns `AppControl::Continue` or `Exit`. The following skeleton is the head of `crates/engine-sdk/examples/triangle.rs`:

```rust
impl App for TriangleApp {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let mesh = res.create_mesh(
            "triangle",
            &[
                vertex([-0.5, -0.4, 0.0], [1.0, 0.0, 0.0]),
                vertex([0.5, -0.4, 0.0], [0.0, 1.0, 0.0]),
                vertex([0.0, 0.5, 0.0], [0.0, 0.0, 1.0]),
            ],
        )?;
        self.mesh = Some(mesh);
        let root = scene.frames.root();
        // -Z is forward (ADR-0001), so the triangle at z = 0 is in front of the camera at z = 2.
        scene.camera = Camera::new(WorldPos::from_xyz(root, 0.0, 6.4e6, 2.0)?);
        scene.items.push(RenderItem::new(
            mesh,
            WorldPos::from_xyz(root, 0.0, 6.4e6, 0.0)?,
        ));
        Ok(())
    }
```

and its `main`, which hands the app to the windowed loop:

```rust
fn main() -> Result<(), SdkError> {
    run_app(
        TriangleApp::default(),
        AppConfig {
            window: WindowConfig {
                title: "engine triangle".into(),
                ..Default::default()
            },
            ..Default::default()
        },
    )
}
```

`use engine_sdk::prelude::*;` brings in `App`, `AppConfig`, `AppControl`, `Camera`, `Resources`, `SceneState`, `SdkError`, `Transform`, `WorldPos`, `run_app` and the math types. Positions are f64 `WorldPos` values in a coordinate frame; rendering is camera-relative in f32 (ADR-0004). The coordinate conventions (Y up, -Z forward, SI units) are in ADR-0001.

### Timeline: clamp, pause, time scale, fixed step (ADR-0030)

`SceneState::timeline` (`engine_sdk::Timeline`) is advanced once per frame before `App::update`, and `update`'s `dt` is its game delta: the raw frame delta clamped to 0.25 s, multiplied by the time scale, and 0 while paused. The default leaves a normal `dt` bit-identical. Apps pause, step or rescale it, usually from `App::input`: `scene.timeline.toggle_pause()`, `request_step()` (while paused: one step), `set_time_scale(0.5)`, `set_max_dt(s)`, `set_fixed_step_ns(16_666_667)`. Read `scene.timeline.last()` for `fixed_ticks`, `alpha` (leftover fraction of a fixed step, for render interpolation) and `paused`, and `game_time()`, `real_time()`, `frame_index()` and `fixed_tick_index()` for the counters. Host code configures it with `Runtime::timeline_mut()`. Tests drive a `Timeline` with `advance_ns` or a `ScriptedClock`; the state is serde-serialisable. In `planetary_flight`, P pauses and resumes the simulation and the period key steps one frame while paused.

### Jobs: counters, helping wait, ordered map (ADR-0051)

`JobSystem` (re-exported by the SDK) runs prioritised, cancellable jobs. To fan work out and join it, give the jobs a `JobCounter` (`submit_counted`) and call `wait_counter`; to run a function over a vector and get the results back in input order, call `map`. Both wait by helping: the calling thread runs queued jobs while it waits, so a job already running on the pool can wait for its own children even on a one-worker pool (`JobHandle::wait` still blocks, `wait_helping(&system)` helps). `stats()` returns submitted, completed, cancelled, panicked and helped counts. No new flags or environment variables. Rule: a parallel stage whose output order matters sorts by a stable key (`map` does by index). If jobs also use rayon, build the job system with fewer workers than cores minus the rayon threads.

### Input actions (ADR-0053)

`engine_sdk::ActionMap` maps named actions and axes to bindings (`Binding::Key`, `Mouse`, `Pad`), chords, axis sources and a dead zone, grouped in contexts. Build one with `define(context, action, ActionDef::buttons([..]))` or load it with `ActionMap::from_ron(text)` (typed `ActionError` for bad files; `to_ron` saves). Feed it `map.handle_input(&event)` from your input callback and gamepad values as `map.handle_pad(PadEvent::Axis { .. })` (there is no device backend). Query `held`, `pressed`, `released`, `value`; call `end_frame()` once per frame after reading. `rebind(context, action, chords)` and `set_axes` change bindings at runtime and `set_context` switches a group. `FreeFlight::actions_mut()` and `FlyCamera::actions_mut()` expose the flight maps (`default_flight_actions()`, `default_fly_actions()`) so keys can be rebound. No new flags or environment variables.

### Crash reports, CPU memory counters and error policy (ADR-0054)

`run_app` installs a panic hook that keeps the normal panic message and also writes `crash-<time>-<pid>-<n>.txt` with the message, location, thread, frame number, adapter, CPU memory counters, a backtrace when `RUST_BACKTRACE=1` is set, and the last 64 log lines. The environment variable `ARC_CRASH_REPORT=0` turns it off; `ARC_CRASH_DIR` sets the directory (default `crash-reports/` in the working directory). Headless hosts and tests call `engine_sdk::install_crash_hook(CrashConfig { app, version, dir })` (idempotent). CPU memory: `engine_sdk::memory::{set, add, sub, get, all}` are named byte counters (the terrain system feeds `streaming.cpu`); `DiagnosticsSnapshot::cpu_memory()` adds them to an overlay snapshot as gauges. Error policy: library crates return `thiserror` errors for anything that can happen at run time, and panic only for broken invariants (bugs); `anyhow` is for binaries. To see what a frame allocates run `cargo test -p alloc-bench -- --nocapture` (a counting allocator in a tooling crate, never in the engine).

### Profiler panel (ADR-0055)

Set the environment variable `ARC_PROFILER=1` to record spans into a ring of the last 8192 (`engine_diagnostics::spans`, also `engine_sdk::SpanProfiler`) and to let job spans through the log filter. Unset, the ring costs one atomic load per span event and stores nothing. Spans come from `tracing`: the frame stages (`app_update`, `engine_tick`, `extract`, `build_packet`, `submit`), `streaming_update`, `engine_frame`, `module_update` and `job`; add your own with `info_span!("name")` (static names only). To show them, append `.profiler()` to the `DiagnosticsSnapshot` you return from `overlay_frame` (like `.cpu_memory()`): `debug_ui::panel` then draws a collapsing "profiler" section with the call tree (count, total ms, self ms per name, one tree per thread). Headless tools build their own ring with `SpanProfiler::new(capacity)`, `set_enabled(true)` and `with_default(profiler.subscriber(), ...)`, then read `profiler.lines()`.

### Runtime variables and console commands (ADR-0056)

`SceneState::vars` (`engine_sdk::Vars`) is a registry of typed, documented, ranged variables. Register in `setup` with `VarDef::boolean`, `int`, `float` (name such as `render.exposure`: lowercase ascii, digits, `_`, dots), read with `vars.get_float(name)` each frame or react to `vars.drain_changed()` (each changed name once). A change comes from `vars.set(name, text)` (parsed as the variable's kind; out-of-range, non-finite or wrong-kind input is an error and the value stays), from the text commands `vars.execute("set render.exposure 2")` (`help`, `list [prefix]`, `get`, `set`, `reset`; errors are lines starting `error:`), from a per-user ron file (`vars.user_layer_ron()` writes only non-default values, `vars.load_user_layer(text)` reads them) or from the environment variable `ARC_VARS=name=value;name=value`, which `Runtime::new` applies. Values for names that are not registered yet wait and are checked at `register`; bad entries land in `vars.rejected()` and never abort. `vars.overlay_lines()` lists the non-default values for `DiagnosticsSnapshot::note`. The F3 overlay stays read-only; there is no text entry widget yet (the platform delivers no text input events), so an app wires `execute` to its own input.

Shader hot reload (dev only, ADR-0057, ADR-0065): set `ARC_SHADER_RELOAD=1` to watch `crates/engine-render-wgpu/src/shaders` (relative to the working directory) or `ARC_SHADER_RELOAD=<dir>` for another directory; a list of directories separated like `PATH` (`;` on Windows, `:` elsewhere) watches several, for example `ARC_SHADER_RELOAD="crates/engine-render-wgpu/src/shaders;extensions/conventional-3d/src"` reloads both the material lab's compute pass (`lab_pbr.wgsl`) and the lit pipeline that shows its image in `material_lab --live`. File names must be unique across the directories. Code can do the same without the environment: `WgpuBackend::watch_shaders(&dirs, every_frames)`, `ComputeRunner::watch_shaders` and `LabViewConfig::shader_dirs` (compute pass only, scanned every frame); a host that never submits frames calls `poll_shader_reload` (the lab viewer does once per frame, so the compute pass reloads and redraws, and the error lines go to the window title and, with `egui-overlay`, the overlay). Render pipelines: a valid edit of `lit_textured.wgsl` or `unlit_vertex_color.wgsl` rebuilds every pipeline made by `create_pipeline` (and its HDR variant) together or not at all; the OIT, shadow caster, post, atmosphere, fog, AO, TAA and grade pipelines still need a restart. A kernel built from several concatenated files reloads when one of them is edited. Every 30 submitted frames the wgpu backend checks the `*.wgsl` files' modified time; a valid edit swaps the compute kernels built from that file, a broken edit keeps the previous pipeline, logs naga's or wgpu's error text and publishes it in `SceneState::shader_notes` (add the lines with `DiagnosticsSnapshot::note`; `conventional-3d`'s `basic_scene` does). Unset, nothing is watched and the embedded shaders are used unchanged.

Scene files (ADR-0058, format unstable, no flag or env var): `engine_world::save_scene(&world, &meta)` writes a versioned RON text of entities, hierarchy, transforms and per-entity `EntityMeta` (name, plain `Prop` values, asset `Uuid`s from `AssetId::as_uuid`); `load_scene(&text, &frames)` returns a fresh `World` and metadata or a typed `SceneError`. Rebuild the `FrameRegistry` in the same order first (frames are saved by index), and call `update_transforms` after loading. File I/O is the caller's.

Asset dependencies (ADR-0059, no flag or env var): `engine_sdk::AssetGraph` holds `add(id, Lifetime)`, `add_dependency(dependent, dependency)` (cycles are `AssetError::DependencyCycle`), `closure(id)` (dependencies first), `release_class(Lifetime::Level)` (returns the ids to free, dependents first; an asset with a live dependent outside the class stays until a later call) and `mark_loaded` plus `run_post_load(hook)` (each hook runs once, after all its dependencies' hooks). It does not load or free anything itself.

### Update stages and typed events (ADR-0052)

A frame runs in a fixed order: input, pre-simulation (timeline advance), simulation (`App::update`), post-simulation (`Engine::tick`, `App::gpu_frame`), extract, render (pass build, the submit hook, submit). `scene.stage` (`UpdateStage`) tells a callback where it runs and `Runtime::stage()` reads it from the host; `update`'s signature and `dt` are unchanged. Typed events go through `scene.events` (`Events`, one `EventQueue<T>` per `Clone` type, created on first use): `scene.events.send(MyEvent { .. })` from any callback, and `scene.events.queue_mut::<MyEvent>().read(&mut cursor)` with an `EventCursor` the app keeps. Last-frame-read rule: the runtime swaps every queue once at the end of each frame, so an event is readable in the frame it was sent and the next one, then dropped. A cursor read at least once per frame sees each event exactly once; `iter_all` shows an event twice; a cursor that skips more than a frame loses events (`missed()` counts them). No string keys, no callbacks, no new flags or environment variables.

### Per-frame GPU hook: `gpu_frame` (ADR-0009)

`App::gpu_frame(&mut self, resources, scene)` runs once per frame after `update` and the engine tick, before extraction, with access to `Resources`. Use it to upload or free resources produced at runtime, such as streamed terrain meshes (`create_lit_mesh`, `create_index_buffer`, `destroy_mesh`, `destroy_index_buffer`). The default does nothing. The app owns mesh lifetimes and must reconcile eviction against GPU residency; destroying a handle twice is a returned error, not a panic.

### Headless runs: `Runtime` and `frame_with`

`Runtime` drives frames against any `RenderBackend`. This is the headless branch of `extensions/conventional-3d/examples/basic_scene.rs`:

```rust
let mut rt = Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new())?;
rt.setup(&mut app)?;
for _ in 0..n {
    rt.frame(&mut app, 1.0 / 60.0)?;
}
let draws = rt
    .backend()
    .last_frame()
    .map_or(0, |f| f.passes.iter().map(|p| p.draws.len()).sum::<usize>());
```

One frame is: `update`, engine tick, `gpu_frame`, extract, build the frame packet, submit. `Runtime::frame_with(app, dt, before_submit)` is the same frame with a closure called with the backend and the app right before submit (not called if the app exits or the target is empty). `Runtime::frame` is `frame_with` with an empty hook. `run_app` uses the hook to stage the debug overlay; `crates/engine-sdk/tests/overlay_hook.rs` shows it headless:

```rust
rt.frame_with(&mut Idle, 0.016, |_, _| calls += 1)
    .expect("frame");
```

### Present mode

`AppConfig` has three fields: `window`, `engine` and `present`. `PresentConfig { mode: PresentModeSetting, frame_latency: FrameLatency }` defaults to `Fifo` with a latency of 2. `PresentModeSetting` is `Fifo`, `Mailbox`, `Immediate` or `Auto` (Mailbox when supported, otherwise Fifo, never Immediate). An unsupported request falls back to Fifo with a logged warning. `FrameLatency::new(n)` accepts 1 to 3 and returns an error otherwise. None of these types carries a GPU API type (ADR-0016). For example:

```rust
let config = AppConfig {
    present: PresentConfig {
        mode: PresentModeSetting::Immediate,
        ..PresentConfig::default()
    },
    ..AppConfig::default()
};
```

Before `setup`, the host fills `scene.startup` (`StartupInfo`: adapter string, `PresentInfo`, monitor refresh in millihertz); an app may set `scene.window_title` and the host applies it after the frame.

## Debug overlay (F3)

The F3 overlay is read-only and off by default (ADR-0018); the interactive F1 menu is the next section. It needs two feature flags, both off in the default build so no egui code is compiled:

- `engine-sdk` feature `egui-overlay` adds `App::overlay_frame(&mut self) -> Option<DiagnosticsSnapshot>`, called once per frame after `update`, just before submit. Return `Some(snapshot)` to draw the overlay and `None` to draw nothing. The SDK owns the egui context and the painter in `engine-render-wgpu`; the application never names egui or GPU types. `DiagnosticsSnapshot`, `Budget` and `Histogram` are re-exported by the SDK.
- `planetary-app` feature `debug-overlay` turns that on for the planetary app: F3 toggles an overlay with LOD histograms, the streaming queue, memory and upload budgets and frame and prepare times. It is hidden at start.

```sh
cargo run --release -p planetary-app --features debug-overlay --example planetary_flight
```

Press F3 in the window to show it. Headless runs ignore the overlay.

The overlay's first rows are the GPU report (ADR-0035): adapter and graphics API, whether compute and the GPU cull kernel are available, which optional capabilities the device was opened with (timestamp queries, indirect first instance, multi-draw indirect, subgroups, ray query) and, for each one that is off, the fallback the engine uses. Below the gauges come the per-pass times (`gpu <pass>`, by render-graph pass name) and per-dispatch times (`gpu dispatch:cull`). When the device has no timestamp queries the rows read `cpu <pass>` (CPU encode time) and a `timing: CPU timers` line says so. The environment variable `ARC_GPU_CAPS=none` opens the device without requesting any optional feature, which is the all-off set the fallbacks are tested on; every other value negotiates normally. On Windows, wgpu's own `WGPU_DX12_COMPILER=fxc|dxc` picks the DX12 shader compiler of every device the engine opens. Default: FXC for the software-adapter constructor (what the hosted CI runners use, so test results do not depend on software installed on the machine); wgpu's own default for hardware and window devices (`dxcompiler.dll` on the PATH if any, else FXC; FXC limits DX12 to shader model 5.1 and drops the subgroup and ray query features, measured on the Arc B580). A DXC 1.8.2505 build crashes (an internal trap) creating any render pipeline whose shader has a loop (`planetary-core/tests/dxc_loop_repro`), so `WGPU_DX12_COMPILER=dxc` with that build is not usable for the planetary renderer. Run GPU tests under both compilers: Phase 47 found an FXC miscompile of an unsigned wrap test that DXC does not have.

GPU tile decode and residency (Phase 29, ADR-0044; not yet wired into streaming, that is Phase 32): `engine_sdk::encode_tile_payload(samples, nodes, Quant, prefer_delta)` writes a versioned quantised tile payload (16-bit values with a per-tile base and scale, optionally 8-bit row deltas; `Quant::Fixed { base, scale: 1.0 }` is lossless for whole-metre heights) and `decode_tile_payload` is its CPU twin; `SlotTable` is the pure LRU slot bookkeeping (byte budget, per-frame upload cap, pins, several arrays past the per-array limit). `WgpuBackend::decode_tiles` decodes a batch on the GPU kernel (`tile_decode`) or, when the adapter cannot run it or a payload is invalid, with the CPU twin; `tile_store_create`, `tile_store_upload`, `tile_store_pin`, `tile_store_stats` and `tile_decode_timing` keep decoded tiles resident in a few storage buffers under a byte budget. The environment variable `ARC_GPU_DECODE=0` forces the CPU decode, and `ARC_GPU_CAPS=none` does too (the GPU decode is an optional path). `dispatch:tile_decode` has its own GPU timestamp pair; without timestamp queries `tile_decode_timing` returns CPU encode time with the notice `timing: CPU timers (no timestamp queries)`. The device also negotiates BC and ASTC texture compression (shown as `texture compression BC` and `ASTC` in the capability lines, fallback `uncompressed textures`); nothing uses them yet. `cargo test -p engine-render-wgpu --test tile_decode_gpu` checks the kernel against the CPU twin on the software and the hardware adapter; `cargo test -p planetary-dataset --release --test tile_decode_bench -- --nocapture` prints bytes and decode times per tile against the LZ4 codec and dumps height and normal PNGs to `target/phase29/`.

## Settings menu (F1) and settings file

F1 opens an interactive "Settings (F1)" window in the planetary flight; Esc or F1 closes it. The F3 overlay stays unchanged and both can show together. The menu needs the cargo feature, which is the price of the menu: default builds stay egui-free, so without `--features debug-overlay` F1 only prints a hint once. The settings file is still read at start without the feature.

```sh
cargo run --release -p planetary-app --features debug-overlay --example planetary_flight
```

What changes live (next frame, no restart): HDR post chain, atmosphere, haze, clouds and cloud quality, exposure, auto exposure, sun glare, sun size, sun streaks, sun mode (configured, follow, day cycle, real time), orbit detail, lookahead, RT shadows, RT shadow resolution (full, half), RT shadow rays (4, 2, 1), RT shadow distance (unlimited, 100 km, 30 km, 10 km), ambient occlusion, reflections, denoise and off-screen casters. Greyed items show their reason on the same row: `needs post`, `needs post and atmosphere`, `needs --dataset` (orbit detail on a procedural planet), `needs ARC_RT=1` (no RT device), `needs an RT effect` (denoise), `needs RT shadows` (the three shadow cost rows), `restart needed` (dataset, topology, generator, relief, bathymetry scale, workers, RT device, present mode: set them by flag or by editing the file). Keyboard: arrows, Enter and Space. A mouse press or wheel over the window does not reach flight; everything else does. The list scrolls when it is taller than the screen.

Settings file: `planetary_flight.ron` in the current directory (git-ignored). The menu rewrites it when it closes or the window closes, with only the settings you touched; start-up fields (`dataset`, `topology`, `generator`, `relief`, `bathymetry_scale`, `workers`, `present_mode`) are hand-edit only. Precedence is defaults, then file, then command line: each file value becomes the flag you would have typed, placed before the real flags. Rules:

| File setting | Overridden by CLI flag |
|--------------|------------------------|
| `clouds`, `atmosphere`, `haze`, `post`, `auto_exposure`, `orbit_detail` (only `Some(false)` has an effect) | the matching `--no-*` flag (a flag can only turn things off, so the CLI cannot turn on what the file turned off: use the menu or edit the file) |
| `sun_streaks`, `rt_casters` (only `Some(true)`) | `--sun-streaks`, `--rt-casters` |
| `cloud_quality`, `exposure_ev`, `sun_glare`, `sun_size`, `lookahead_s`, `rt`, `topology`, `relief`, `bathymetry_scale`, `workers`, `present_mode` | `--cloud-quality`, `--exposure`, `--sun-glare`, `--sun-size`, `--lookahead`, `--rt`, `--topology`, `--relief`, `--bathymetry-scale`, `--workers`, `--present-mode` |
| `sun` | `--sun`, `--utc` or `--time-scale` (so the real-time sky rule still fires) |
| `dataset` | `--dataset`; also dropped with a warning when the CLI has `--generator` |
| `generator` | `--generator`; dropped with a warning when the CLI has `--dataset` or the file itself has a `dataset` |

A value that fails the flag's own check (range, unknown token) is ignored with a warning and the rest applies. A file that fails to parse is reported, left untouched and never overwritten that run. `--headless`, `--bench-descent`, `--bench-stream` and `--replay-path` runs neither read nor write the file. The `rt` value is a comma list of `shadows`, `ao`, `reflections`, `all`, `denoise`, `morph_blas`, `shadow_half`, `shadow_rays=<1..16>`, `shadow_km=<km>`, or `off`, checked by the same parser as `--rt`.

For applications: with `engine-sdk` feature `egui-overlay`, `App::settings_menu(&mut self) -> Option<Vec<SettingItem>>` returns the rows while the menu is open (the app owns the open state and builds the items fresh each frame) and `App::settings_changed(&mut self, items, changed_ids)` receives the edits. `SettingItem` and `SettingValue` (Bool, Choice, Slider, Label) are plain data in `engine-diagnostics`, re-exported by the SDK, so apps stay egui-free. The public `engine_sdk::OverlayHost` is the surface a headless runtime uses to draw the overlay and menu: `push_input` queues an `InputEvent` for egui and returns true when it is consumed, `stage` draws the frame from the `Runtime::frame_with` hook (the offscreen test `tests/settings_menu_png.rs` does this).

## Tests, goldens and benchmarks

```sh
cargo test --workspace --locked                      # all unit and integration tests
cargo test -p xtask --locked --test docs_policy      # documentation policy tests
cargo xtask check-deps                               # layer and dependency rules
cargo xtask check-canary                             # conventional app must not reach planetary crates
cargo test -p engine-render-wgpu --locked --test image_diff -- --nocapture
```

The `image_diff` suite renders scenes on a software adapter (WARP on Windows, lavapipe on Linux) and compares them with goldens in `crates/engine-render-wgpu/tests/golden`. It reads these environment variables:

- `ARC_REQUIRE_ADAPTER=1`: a missing software adapter fails instead of skipping.
- `ARC_REQUIRE_GOLDENS=1`: a missing golden fails instead of skipping.
- `ARC_UPDATE_GOLDENS=1`: rewrite the goldens. Only do this deliberately and review the images; CI sets it only in the manual update workflow.

Benchmarks are criterion benches. Run them per target, because `--benches` also selects library test targets that reject criterion's flags:

```sh
cargo bench -p engine-spatial --bench spatial --locked -- --noplot --quick
cargo bench -p planetary-core --bench select --locked -- --noplot --quick
cargo bench -p planetary-core --bench mesh --locked -- --noplot --quick
cargo bench -p planetary-app --bench stream --locked -- --noplot --quick
cargo bench -p ecs-bench --bench ecs --locked -- --noplot --quick
```

Measured results are in `.planning/phases/08-hardening-decisions/08-BENCH-RESULTS.md`. See also [limitations.md](limitations.md) for what is and is not covered, and the [architecture overview](architecture-overview.md) for where each crate sits.
GPU terrain detail and normals (Phase 30, ADR-0045; off by default, not yet wired into streaming): `planetary_core::gpu_detail::generate_grids(&TerrainDetailWorkload { terrain, model }, &caps, &ids, run)` returns the grids (origin-relative positions, heights, normals) of a batch of patches and a `GpuDetailReport` (`path`, `notice`, `ms`); `ARC_GPU_TERRAIN=1` opts in, unset or `0` uses the CPU twin, and `ARC_GPU_CAPS=none`, an adapter without compute, a generator below v3 or a failed dispatch fall back with the notice `gpu terrain: CPU fallback (reason)`. The generic runner is `WgpuBackend::run_program` (blocking) and `submit_program_resident` (kept on the GPU under a byte budget). `cargo test -p planetary-app --release --test gpu_detail_review -- --nocapture` writes CPU, GPU and difference PNGs to `target/phase30/`; `ARC_GPU_TERRAIN_BENCH=1 cargo test -p planetary-core --release --test gpu_detail_bench -- --nocapture` (and the same in `planetary-dataset`) prints the per-tile benchmark.
GPU colour-detail synthesis (Phase 31, ADR-0046; off by default, not yet wired into streaming): `planetary_core::gpu_colour::generate_tiles(&caps, &tiles, run)` returns 64x64 RGBA8 colour tiles (`ColourTile::procedural` from a patch mesh and palette, `ColourTile::dataset` from the ADR-0021 sidecar) and a `GpuColourReport` (`path`, `output`, `notice`, `ms`); the rules are one table (`RULE_VALUES`) read by the CPU twin `synth_tile` and the WGSL kernel. `ARC_GPU_COLOUR=1` opts in, unset or `0` uses the CPU twin, and `ARC_GPU_CAPS=none`, no compute or a failed dispatch fall back with `gpu colour: CPU fallback (reason)`. The generic part is the tile array in the core API: `TileArrayDesc`, `choose_tile_output(&caps)` (`StorageTexture` when `capabilities().storage_rgba8`, else `Buffer`), the CPU `TileArray::sample`, and `WgpuBackend::tile_array_create / _upload / _read / _release / _copy_from_resident / _run_texture_program / _sample / _texture` (a layer becomes a draw texture on the GPU; size a multiple of 64; see `conventional-3d/tests/tile_array_scene.rs`). `cargo test -p planetary-app --release --test gpu_colour_review -- --nocapture` writes palette, CPU, GPU and difference PNGs to `target/phase31/`; `ARC_GPU_COLOUR_BENCH=1 cargo test -p planetary-core --release --test gpu_colour_bench -- --nocapture` prints the per-tile benchmark.

Material files (Phase 45, ADR-0060; the format is unstable; no environment variable): `conventional_3d::load_material_named(dir, "stone")` reads `dir/stone.material.ron` and the PNGs `albedo` (sRGB), `normal`, `roughness`, `metallic`, `ao`, `height` (all linear) from `dir/stone/`; a missing map falls back to the factors and a bad one is a `MaterialError`. `engine_sdk::Material` now carries `roughness`, `metallic`, `emissive` and four optional map ids (build it with `..Material::default()`; the lit shader ignores them until the PBR pass). The starter set (stone, brick, cobble, clay, gravel, plank) is in `extensions/conventional-3d/assets/materials/` and is regenerated with `cargo run -p conventional-3d --example gen_materials -- --out <dir>` (the only flag).

Material lab (Phases 46 and 47, ADR-0061 and ADR-0062): `cargo run --release -p conventional-3d --example material_lab -- --sheet extensions/conventional-3d/assets/sheets/starter.sheet.ron --out sheet.png` renders a grid of lit spheres on black on the CPU (the default; checked-in results are `docs/images/material-sheet-starter.png` and, for the relief comparison sheet `relief.sheet.ron` (flat, normal map, bump and parallax of one material), `docs/images/material-sheet-relief.png`); `--material <name> [--size <px>] --out <png>` renders one sphere (default 512 px); `--materials <dir>` replaces the material folder (default: the starter set; a sheet may set `materials_dir` relative to itself). `--gpu` renders the same sheet with the WGSL PBR pass (`lab_pbr.wgsl`) on the best adapter and fails instead of falling back to the CPU; the CPU image is the reference and the GPU image stays within 2 levels of it (bit-identical on WARP, at most 1 level on Intel Arc). `--live` (no `--out`) opens a window showing the sheet: Up/Down pick the sheet, Left/Right the material (the first stop is the whole sheet), Space switches CPU and GPU, Esc quits; the same choices are the `Vars` `lab.sheet`, `lab.material`, `lab.gpu`, `lab.exposure` and `lab.ambient`, settable at start with `ARC_VARS` (for example `ARC_VARS="lab.sheet=relief;lab.gpu=true"`) and from the console. Exactly one of `--sheet` and `--material` is required offscreen, as is `--out`; `--live` takes at most one of them. Exit code 0 on success, 1 on a bad sheet, material, adapter or write error, 2 on a usage error. A sheet is RON `(version: 1, materials: [..], columns, rows, resolution: (w, h))` plus optional `camera: (distance, fill)`, `lights: [(direction, color, intensity)]` (1 to 4; the default is a strong key from the left and a weak cool fill from the right, so every sphere has a dark side), `sky: (top, bottom)`, `ambient` (multiplier of the sky terms, default 1, 0 = lights only), `supersample` (1 to 4), `tiling` (1 to 8), `exposure`, `materials_dir`, `models` and `models_dir` (below). A material file (`<name>.material.ron`, ADR-0060) takes, besides the Phase 45 fields, `relief: Auto | Flat | Normal | Bump` (which normal shades the surface: `Auto` keeps the normal map if there is one and otherwise bumps from the height map; `Flat` ignores the maps; `Normal` uses the tangent-space normal map scaled by `normal_strength`; `Bump` tilts the normal by the height-map gradient scaled by `height_scale`, per unit of texture coordinate so the look does not depend on the map size) and `parallax_scale` (0 to 0.25 of the sphere radius, default 0 = off; needs a height map; 16-step steep parallax with refinement). GLB models (Phase 48, ADR-0063, conventions in `assets/README.md`): `models: [None, Some((file: "rounded_cube.glb", file_material: true))]` puts a glTF mesh in a slot (same order as `materials`; shorter lists leave spheres) with its own glTF material (`file_material: false` uses the slot's named material instead); `models_dir` (relative to the sheet) defaults to the repository's `assets/models`. The model is fitted to the unit sphere and rendered by both the CPU and the `--gpu` pass; a bad file is a typed error printed by the CLI (exit 1). `extensions/conventional-3d/assets/sheets/model.sheet.ron` shows a sphere, the sample GLB with its own material and the sample wearing `brick` (`docs/images/material-sheet-model.png`). The sample is built from Blender with `"C:\Program Files\Blender Foundation\Blender 5.3\blender.exe" --background --factory-startup --python assets/blender/make_lab_sample.py -- assets/models/rounded_cube.glb` and checked in, so Blender is not needed to build or test; model asset ids for scene files come from `lab_mesh::model_asset_id`. Asset wiring (Phase 49, ADR-0064): `engine_sdk::ManagedAssets` (graph plus residency: `request_closure`, `begin_generating` waits for dependencies, `evict`, `release_class`), `engine_sdk::load_scene_checked(text, frames, exists)` (all unknown asset uuids in one `SceneError::MissingAssets`) and `conventional_3d::lab_assets::load_sheet_assets` (the lab's materials and models as assets; `LoadedSheet::resolver` feeds the scene check, `release` frees the sheet). No flags or env vars. In code: `conventional_3d::lab` (`load_sheet`, `load_sheet_materials`, `render_sheet`, `RenderedImage::write_png`), `lab_gpu::GpuSheet` (pack a sheet, `run_blocking` with any blocking compute runner such as `engine_sdk::ComputeRunner`, the headless runner of tools and tests: `new`, `new_software`, `adapter`, `supports`, `run`) and `lab::load_sheet_slots` (materials and models), `lab_mesh::load_model` and `lab_live::{LabViewConfig, LabViewer}` (an `App`). The GPU tests (`cargo test -p conventional-3d --test gpu_lab --test lab_live`) compare against the CPU image and per-OS goldens under `tests/golden/`; `ARC_UPDATE_GOLDENS=1` rewrites them, `ARC_REQUIRE_ADAPTER=1` and `ARC_REQUIRE_GOLDENS=1` make a missing adapter or golden fail, and `ARC_LAB_PNG_DIR` writes the compared pictures.
