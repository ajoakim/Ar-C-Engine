# ADR index

Every architecture decision record in `docs/architecture/adr/`, with the title from the record. The records hold the context, the alternatives considered, the consequences and the evidence. The conventions for writing one are in [ADR-0001](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0001-conventions.md) and the template is `0000-template.md`.

| ADR | Title | Status |
|-----|-------|--------|
| [0001](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0001-conventions.md) | Engine Conventions (Units, Axes, Handedness, Depth) | accepted |
| [0002](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0002-workspace-crate-layout.md) | Workspace Crate Layout, Render Split and License | accepted |
| [0003](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0003-dependency-enforcement.md) | Dependency-Direction Enforcement and CI | accepted |
| [0004](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0004-worldpos-frames-rebasing.md) | WorldPos, Coordinate Frames and Origin Rebasing | accepted |
| [0005](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0005-rendering-api-wgpu-behind-trait.md) | Rendering API - wgpu Behind an Engine-Owned Backend Trait | accepted |
| [0006](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0006-spatial-index-hash-grid-first.md) | Spatial Index - Uniform Hash Grid First, Benchmark Later | accepted |
| [0007](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0007-lit-rendering-gltf-import-and-canary.md) | Lit Rendering, Materials, glTF Import and the Planetary-Absent Canary | accepted |
| [0008](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0008-deterministic-streaming-and-procedural-generation.md) | Generic Streaming and Deterministic Procedural Generation | accepted |
| [0009](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0009-sdk-per-frame-gpu-hook.md) | SDK Per-Frame GPU Hook and Mesh Destruction | accepted |
| [0010](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0010-terrain-lod-skirts-and-shared-border-sampling.md) | Terrain LOD - Skirts, Shared-Border Sampling and 2:1 Balance | accepted |
| [0011](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0011-hex-grid-planet-topology.md) | Hex-Grid Planet Topology (Aperture-4 Half-Cell Hierarchy) | accepted |
| [0012](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0012-terrain-lod-selection-tight-bounds-culling-budgets.md) | Terrain LOD Selection - Tight Bounds, Culling and Budgets | accepted |
| [0013](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0013-shared-index-buffers-and-index-range-draws.md) | Shared Index Buffers and Index-Range Draws | accepted |
| [0014](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0014-vertex-morph-attribute-geomorphing.md) | Vertex Morph Attribute for Geomorphing (Cell Payload v4) | accepted |
| [0015](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0015-scale-contrast-and-distance-haze.md) | Scale, Contrast and Distance Haze (Generator v2, Surface Attribute v2) | accepted |
| [0016](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0016-present-mode-setting-and-window-readout.md) | Present-Mode Setting and Window Readout | accepted |
| [0017](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0017-no-ecs-in-p0.md) | No ECS in P0 (engine_world::World Stays) | accepted |
| [0018](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0018-debug-overlay-placement-and-font-licences.md) | Debug Overlay Placement and Font Licences | accepted |
| [0019](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0019-minimal-atmosphere-limb-ring.md) | Minimal Atmosphere - Opaque Limb Ring and Sun-Tinted Sky | accepted |
| [0020](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0020-generator-v3-relief-and-height-derived-normals.md) | Generator v3 Relief and Height-Derived Normals | accepted |
| [0021](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0021-dataset-backed-planets.md) | Dataset-Backed Planets (Real-Earth Height and Colour Source) | accepted |
| [0022](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0022-hdr-post-chain-and-physical-atmosphere.md) | HDR Post Chain and Physically Based Atmosphere | proposed |
| [0023](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0023-deferred-surface-lighting-and-ocean-shading.md) | Deferred Surface Lighting from the Atmosphere and Ocean Shading | proposed |
| [0024](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0024-cloud-shell.md) | Global Cloud Shell | proposed |
| [0025](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0025-cloud-weather-half-resolution-pass-and-auto-exposure.md) | Cloud weather, half-resolution cloud pass, auto exposure, far relief and shelf water | proposed |
| [0026](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0026-shoreline-field-and-cloud-depth-texel.md) | Shoreline field per vertex and the cloud pass depth texel | proposed |
| [0027](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0027-real-time-sun-and-moon-ephemeris.md) | Real-time sun and moon ephemeris, follow sun at the poles | proposed |
| [0028](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0028-gpu-compute-framework.md) | GPU compute framework, capability negotiation and GPU culling | proposed |
| [0029](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0029-experimental-ray-tracing.md) | Experimental hardware ray tracing (acceleration structures and ray queries) | proposed |
| [0030](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0030-clock-and-timeline.md) | Clock and timeline | proposed |
| [0031](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0031-appearance-morph.md) | Appearance morph (normal and surface attributes follow the geomorph factor) | accepted |
| [0032](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0032-ci-macos-goldens-and-bench-policy.md) | CI policy, macOS image goldens skipped and bench job non-blocking | accepted |
| [0033](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0033-seeded-planet-profile.md) | Seeded planet profile and seed scheme | accepted |
| [0034](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0034-render-graph-carries-the-real-frame.md) | The render graph carries the real frame | accepted |
| [0035](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0035-compute-framework-capabilities-and-profiler.md) | Compute framework, capability negotiation and GPU profiler | accepted |
| [0036](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0036-gpu-driven-instancing.md) | GPU-driven instancing, indirect culling and depth-pyramid occlusion | accepted |
| [0037](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0037-lights-and-cascaded-shadows.md) | Light model, cascaded shadows and contact shadows | accepted |
| [0038](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0038-clustered-lights-local-shadows-and-ambient-occlusion.md) | Clustered lights, local light shadows and ambient occlusion | accepted |
| [0039](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0039-global-illumination-stages.md) | Global illumination stages and the probe volume | accepted |
| [0040](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0040-taa-upscaling-and-oit.md) | Temporal anti-aliasing, temporal upscaling and order-independent transparency | accepted |
| [0041](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0041-colour-grading-and-histogram-exposure.md) | Colour grading, tone-map operators and histogram auto-exposure | accepted |
| [0042](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0042-atmosphere-compute-tables-and-aerial-perspective.md) | Generic atmosphere description, compute-built tables and aerial perspective | accepted |
| [0043](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0043-froxel-fog-and-cloud-layer-interface.md) | Froxel volumetric fog and the cloud layer interface | accepted |
| [0044](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0044-gpu-decodable-tile-payload-and-slot-residency.md) | GPU-decodable tile payload, decode kernel and slot residency | accepted |
| [0045](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0045-gpu-terrain-detail-and-normals-kernel.md) | GPU terrain detail and normals kernel | accepted |
| [0046](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0046-gpu-colour-detail-synthesis-and-tile-arrays.md) | GPU colour-detail synthesis, shared rule spec and generic tile arrays | accepted |
| [0047](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0047-async-gpu-streaming-integration-and-parity-gate.md) | Async GPU streaming integration, hitch measurement and parity gate | accepted |
| [0048](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0048-gpu-colour-tiles-reach-the-draw-path.md) | GPU colour tiles reach the draw path at vertex rate | accepted |
| [0049](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0049-gpu-built-cells.md) | GPU-built cells (surface attribute and geomorph target kernels) | accepted |
| [0050](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0050-end-to-end-gpu-generation-verdict.md) | End-to-end GPU generation verdict and defaults | accepted |
| [0051](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0051-job-counters-and-helping-wait.md) | Job counters, helping wait and ordered map | accepted |
| [0052](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0052-typed-events-and-update-stages.md) | Typed events and update stage order | accepted |
| [0053](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0053-input-actions.md) | Input actions and axes | accepted |
| [0054](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0054-crash-report-and-cpu-memory-accounting.md) | Crash report, CPU memory counters and error policy | accepted |
| [0055](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0055-in-process-span-ring-and-profiler-panel.md) | In-process span ring and profiler panel | accepted |
| [0056](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0056-runtime-variables-and-console-commands.md) | Runtime variables and console commands | accepted |
| [0057](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0057-shader-hot-reload.md) | Shader hot reload with an error overlay | accepted |
| [0058](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0058-scene-file-format.md) | Scene description format and save/load | accepted |
| [0059](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0059-asset-dependency-graph.md) | Asset dependency graph and lifetime classes | accepted |
| [0060](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0060-pbr-material-files.md) | PBR material files and texture sets | accepted |
| [0061](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0061-material-lab-cpu-reference.md) | Material lab sheet and CPU reference render | accepted |
| [0062](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0062-material-lab-gpu-pass.md) | Material lab GPU PBR pass, relief modes, goldens and live viewer | accepted |
| [0063](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0063-glb-models-in-the-material-lab.md) | GLB models in the material lab and the assets convention | accepted |
| [0064](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0064-asset-and-scene-wiring.md) | Asset graph drives residency, scene asset check, lab wiring | accepted |
| [0065](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0065-render-pipeline-hot-reload.md) | Render pipeline hot reload, multi-directory watch, lab live reload | accepted |
| [0066](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0066-cc0-texture-import-and-starter-set.md) | CC0 texture import tool, source sidecar and the real starter set | accepted |
| [0067](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0067-reference-sheet-presets-and-labels.md) | Reference sheet, presets, labels and the live switcher | accepted |
| [0068](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0068-exact-silhouette-coverage.md) | Exact silhouette coverage and the GPU/CPU noise floor | accepted |
| [0069](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0069-threaded-cpu-lab-and-bvh.md) | Threaded CPU lab renderer and a BVH for GLB meshes | accepted |
| [0070](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0070-mips-ao-and-environment-lighting.md) | Mip filtering, the AO switch and procedural environment lighting | accepted |
| [0071](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0071-deep-relief-self-shadow-and-displacement.md) | Deep relief, height self-shadow, true displacement, sinusoidal poles and metered exposure | accepted |
| [0072](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0072-visual-regression-gate.md) | Visual regression gate for the reference sheet | accepted |
| [0073](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0073-in-house-physics-solver.md) | In-house deterministic rigid-body solver in a physics extension | accepted |
| [0074](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0074-physics-demo-render-path.md) | Physics demo render path | accepted |
| [0075](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0075-physics-collision-detection.md) | Physics collision detection, queries and time of impact | accepted |
| [0076](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0076-physics-solver-friction-materials.md) | Physics contact solver, friction, materials, sleeping and impact stepping | accepted |
| [0077](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0077-physics-ball-dynamics.md) | Physics ball dynamics (sliding, rolling, spin, throw, cushions) | accepted |
| [0078](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0078-pool-table-demonstration.md) | Pool table demonstration and the live window | accepted |
| [0079](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0079-physics-replay-gate-and-bench.md) | Physics replay traces, pool visual gate, step bench and allocation check | accepted |
| [0080](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0080-lit-pbr-surface-path.md) | PBR surfaces in the engine's lit path | accepted |
| [0081](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0081-pool-materials-and-lighting.md) | Pool scene materials, lamps and the look of the window | accepted |
| [0082](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0082-cue-aiming-and-ball-in-hand.md) | Cue, aiming, ball in hand and played-session replay | accepted |
| [0083](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0083-played-session-gate.md) | Gate for the played window | accepted |
| [0084](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0084-force-control.md) | Force control in the pool window | accepted |
| [0085](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0085-shot-prediction.md) | Shot prediction on a clone of the game | accepted |
| [0086](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0086-prediction-in-the-window.md) | The prediction in the pool window | accepted |
| [0087](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0087-script-layer.md) | A sandboxed, budgeted, deterministic script layer (Rhai) | accepted |
| [0088](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0088-host-layer.md) | A host layer under `apps/` where extension families meet | accepted |
| [0089](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0089-host-bindings.md) | Host bindings: engine variables, scene, input and the physics world | accepted |
| [0090](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0090-scripted-pool.md) | A pool game whose rules are a script | accepted |
| [0091](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0091-surface-materials.md) | One surface definition for physics and look, with state | accepted |
| [0092](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0092-fracture-and-script-access.md) | Fracture, and scripts that read and set material state | accepted |
| [0093](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0093-scripting-visual-gate.md) | Gate for scripted scenes and materials | accepted |
| [0094](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0094-rebound-speed-and-ball-torsion.md) | Rebound from the impact speed, and torsion between two balls | accepted |
| [0095](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0095-first-contact-and-fouls.md) | First contact record and the wrong-ball-first foul | accepted |
| [0096](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0096-in-scene-text.md) | In-scene text: built-in font, CPU raster, GPU pass | accepted |
| [0097](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0097-console-text-input.md) | Text input events and the runtime console | accepted |
| [0098](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0098-software-adapter-audit.md) | Software-adapter audit and the WARP concurrency crash | accepted |
| [0099](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0099-instance-scatter-and-foliage.md) | Instance scatter and foliage | accepted |
| [0100](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0100-mesh-level-of-detail.md) | Mesh level of detail | accepted |
| [0101](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0101-image-based-lighting.md) | Image-based lighting | accepted |
| [0102](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0102-gltf-pbr-materials-on-import.md) | glTF PBR materials on import | accepted |
| [0103](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0103-water-surface.md) | Water surface | accepted |
| [0104](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0104-content-pipeline-and-asset-sidecars.md) | Content pipeline and asset sidecars | accepted |
| [0105](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0105-village-building-kit.md) | Village building kit and demo app | accepted |
| [0106](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0106-tavern-interior-lighting.md) | Tavern interior lighting | accepted |
| [0107](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0107-village-material-states.md) | Material states in the village | accepted |
| [0108](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0108-tavern-game-room-physics.md) | Tavern game room: physics driven by a script | accepted |
| [0109](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0109-animated-props-from-scene-time.md) | Animated props from scene time | accepted |
| [0110](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/adr/0110-village-camera-tour.md) | Village camera tour and live window | accepted |

By area: 0001-0010 conventions, layout and the first renderer; 0011-0027 the planet and its look; 0028-0050 GPU compute, lighting, atmosphere and GPU generation; 0051-0059 runtime foundations and content tooling; 0060-0072 the material lab; 0073-0086 physics and the pool demo; 0087-0093 scripting and material simulation; 0094-0095 contact rebound and fouls.
