# Architecture Decision Records

To add an ADR, copy `0000-template.md` to the next free number (4-digit zero-padded) with a kebab-case title, for example `0004-my-decision.md`, and fill in every section. Never rewrite the decision of an accepted ADR: supersede it with a new ADR and set the old one's status to `superseded by ADR-XXXX`, so decision history stays auditable in git.

| ADR | Title | Status |
|-----|-------|--------|
| [0001](0001-conventions.md) | Engine Conventions | accepted |
| [0002](0002-workspace-crate-layout.md) | Workspace Crate Layout, Render Split and License | accepted |
| [0003](0003-dependency-enforcement.md) | Dependency-Direction Enforcement and CI | accepted |
| [0004](0004-worldpos-frames-rebasing.md) | WorldPos, Coordinate Frames and Origin Rebasing | accepted |
| [0005](0005-rendering-api-wgpu-behind-trait.md) | Rendering API - wgpu Behind an Engine-Owned Backend Trait | accepted |
| [0006](0006-spatial-index-hash-grid-first.md) | Spatial Index - Uniform Hash Grid First, Benchmark Later | accepted |
| [0007](0007-lit-rendering-gltf-import-and-canary.md) | Lit Rendering, Materials, glTF Import and the Planetary-Absent Canary | accepted |
| [0008](0008-deterministic-streaming-and-procedural-generation.md) | Generic Streaming and Deterministic Procedural Generation | accepted |
| [0009](0009-sdk-per-frame-gpu-hook.md) | SDK Per-Frame GPU Hook and Mesh Destruction | accepted |
| [0010](0010-terrain-lod-skirts-and-shared-border-sampling.md) | Terrain LOD - Skirts, Shared-Border Sampling and 2:1 Balance | accepted (selection superseded by 0012) |
| [0011](0011-hex-grid-planet-topology.md) | Hex-Grid Planet Topology (Aperture-4 Half-Cell Hierarchy) | accepted |
| [0012](0012-terrain-lod-selection-tight-bounds-culling-budgets.md) | Terrain LOD Selection - Tight Bounds, Culling and Budgets | accepted |
| [0013](0013-shared-index-buffers-and-index-range-draws.md) | Shared Index Buffers and Index-Range Draws | accepted |
| [0014](0014-vertex-morph-attribute-geomorphing.md) | Vertex Morph Attribute for Geomorphing (Cell Payload v4) | accepted |
| [0015](0015-scale-contrast-and-distance-haze.md) | Scale, Contrast and Distance Haze (Generator v2) | accepted (haze superseded by 0019) |
| [0016](0016-present-mode-setting-and-window-readout.md) | Present-Mode Setting and Window Readout | accepted |
| [0017](0017-no-ecs-in-p0.md) | No ECS in P0 (engine_world::World Stays) | accepted |
| [0018](0018-debug-overlay-placement-and-font-licences.md) | Debug Overlay Placement and Font Licences | accepted |
| [0019](0019-minimal-atmosphere-limb-ring.md) | Minimal Atmosphere - Opaque Limb Ring and Sun-Tinted Sky | accepted |
| [0020](0020-generator-v3-relief-and-height-derived-normals.md) | Generator v3 Relief and Height-Derived Normals | accepted |
| [0021](0021-dataset-backed-planets.md) | Dataset-Backed Planets (Real-Earth Height and Colour Source) | proposed |
| [0022](0022-hdr-post-chain-and-physical-atmosphere.md) | HDR Post Chain and Physically Based Atmosphere | proposed |
| [0027](0027-real-time-sun-and-moon-ephemeris.md) | Real-time sun and moon ephemeris, follow sun at the poles | proposed |
| [0028](0028-gpu-compute-framework.md) | GPU compute framework, capability negotiation and GPU culling | proposed |
| [0029](0029-experimental-ray-tracing.md) | Experimental hardware ray tracing (acceleration structures and ray queries) | proposed |
| [0030](0030-clock-and-timeline.md) | Clock and timeline (clamp, game time, pause, fixed step) | proposed |
| [0031](0031-appearance-morph.md) | Appearance morph (normal and surface attributes follow the geomorph factor; extends ADR-0014) | accepted |
| [0032](0032-ci-macos-goldens-and-bench-policy.md) | CI policy: macOS goldens skipped, bench non-blocking | accepted |
| [0033](0033-seeded-planet-profile.md) | Seeded planet profile and seed scheme | accepted |
| [0034](0034-render-graph-carries-the-real-frame.md) | The render graph carries the real frame | accepted |
| [0035](0035-compute-framework-capabilities-and-profiler.md) | Compute framework, capability negotiation and GPU profiler | accepted |
| [0036](0036-gpu-driven-instancing.md) | GPU-driven instancing, indirect culling and depth-pyramid occlusion | accepted |
| [0037](0037-lights-and-cascaded-shadows.md) | Light model, cascaded shadows and contact shadows | accepted |
| [0038](0038-clustered-lights-local-shadows-and-ambient-occlusion.md) | Clustered lights, local light shadows and ambient occlusion | accepted |
| [0039](0039-global-illumination-stages.md) | Global illumination stages and the probe volume | accepted |
| [0040](0040-taa-upscaling-and-oit.md) | Temporal anti-aliasing, temporal upscaling and order-independent transparency | accepted |
| [0041](0041-colour-grading-and-histogram-exposure.md) | Colour grading, tone-map operators and histogram auto-exposure | accepted |
| [0042](0042-atmosphere-compute-tables-and-aerial-perspective.md) | Generic atmosphere description, compute-built tables and aerial perspective | accepted |
| [0043](0043-froxel-fog-and-cloud-layer-interface.md) | Froxel volumetric fog and the cloud layer interface | accepted |
| [0044](0044-gpu-decodable-tile-payload-and-slot-residency.md) | GPU-decodable tile payload, decode kernel and slot residency | accepted |
| [0045](0045-gpu-terrain-detail-and-normals-kernel.md) | GPU terrain detail and normals kernel | accepted |
| [0046](0046-gpu-colour-detail-synthesis-and-tile-arrays.md) | GPU colour-detail synthesis, shared rule spec and generic tile arrays | accepted |
| [0047](0047-async-gpu-streaming-integration-and-parity-gate.md) | Async GPU streaming integration, hitch measurement and parity gate | accepted |
| [0048](0048-gpu-colour-tiles-reach-the-draw-path.md) | GPU colour tiles reach the draw path at vertex rate | accepted |
| [0049](0049-gpu-built-cells.md) | GPU-built cells: surface attribute and geomorph target kernels | accepted |
| [0050](0050-end-to-end-gpu-generation-verdict.md) | End-to-end GPU generation verdict and defaults (all paths stay off) | accepted |
| [0051](0051-job-counters-and-helping-wait.md) | Job counters, helping wait and ordered map | accepted |
| [0052](0052-typed-events-and-update-stages.md) | Typed events and update stage order | accepted |
| [0053](0053-input-actions.md) | Input actions and axes | accepted |
| [0054](0054-crash-report-and-cpu-memory-accounting.md) | Crash report, CPU memory counters and error policy | accepted |
| [0055](0055-in-process-span-ring-and-profiler-panel.md) | In-process span ring and profiler panel | accepted |
| [0056](0056-runtime-variables-and-console-commands.md) | Runtime variables and console commands | accepted |
| [0057](0057-shader-hot-reload.md) | Shader hot reload with an error overlay | accepted |
| [0058](0058-scene-file-format.md) | Scene description format and save/load | accepted |
| [0059](0059-asset-dependency-graph.md) | Asset dependency graph and lifetime classes | accepted |
| [0060](0060-pbr-material-files.md) | PBR material files and texture sets | accepted (unstable) |
| [0061](0061-material-lab-cpu-reference.md) | Material lab sheet and CPU reference render | accepted (unstable) |
| [0062](0062-material-lab-gpu-pass.md) | Material lab GPU PBR pass, relief modes, goldens and live viewer | accepted (unstable) |
| [0063](0063-glb-models-in-the-material-lab.md) | GLB models in the material lab and the assets convention | accepted (unstable) |
| [0064](0064-asset-and-scene-wiring.md) | Asset graph drives residency, scene asset check, lab wiring | accepted (unstable) |
| [0065](0065-render-pipeline-hot-reload.md) | Render pipeline hot reload, multi-directory watch, lab live reload | accepted (unstable) |
| [0066](0066-cc0-texture-import-and-starter-set.md) | CC0 texture import tool, source sidecar and the real starter set | accepted (unstable) |
| [0067](0067-reference-sheet-presets-and-labels.md) | Reference sheet, presets, labels and the live switcher | accepted (unstable) |
| [0068](0068-exact-silhouette-coverage.md) | Exact silhouette coverage and the GPU/CPU noise floor | accepted (unstable) |
| [0069](0069-threaded-cpu-lab-and-bvh.md) | Threaded CPU lab renderer and a BVH for GLB meshes | accepted (unstable) |
| [0070](0070-mips-ao-and-environment-lighting.md) | Mip filtering, the AO switch and procedural environment lighting | accepted (unstable) |
| [0071](0071-deep-relief-self-shadow-and-displacement.md) | Deep relief, height self-shadow, true displacement, sinusoidal poles and metered exposure | accepted (unstable) |
| [0072](0072-visual-regression-gate.md) | Visual regression gate for the reference sheet | accepted (unstable) |
| [0073](0073-in-house-physics-solver.md) | In-house deterministic rigid-body solver in a physics extension | accepted |
| [0074](0074-physics-demo-render-path.md) | Physics demo render path: DebugDraw data and a CPU ray tracer in `physics-demo` | accepted |
| [0075](0075-physics-collision-detection.md) | Physics collision detection, queries and time of impact | accepted |
| [0076](0076-physics-solver-friction-materials.md) | Physics contact solver, friction, materials, sleeping and impact stepping | accepted |
| [0077](0077-physics-ball-dynamics.md) | Physics ball dynamics (sliding, rolling, spin, throw, cushions) | accepted |
| [0078](0078-pool-table-demonstration.md) | Pool table demonstration: table, rack, cue strike, pictures and the live window | accepted |
| [0079](0079-physics-replay-gate-and-bench.md) | Physics replay traces, pool visual gate, step bench and allocation check | accepted |
| [0080](0080-lit-pbr-surface-path.md) | PBR surfaces in the engine's lit path (GGX, clear coat, normal and ORM maps, CPU twin) | accepted |
| [0081](0081-pool-materials-and-lighting.md) | Pool scene materials, lamps and the look of the window | accepted |
| [0082](0082-cue-aiming-and-ball-in-hand.md) | Cue, aiming, ball in hand and played-session replay | accepted |
| [0083](0083-played-session-gate.md) | Gate for the played window | accepted |
| [0084](0084-force-control.md) | Force control in the pool window | accepted |
| [0085](0085-shot-prediction.md) | Shot prediction on a clone of the game | accepted |
| [0086](0086-prediction-in-the-window.md) | The prediction in the pool window | accepted |
| [0087](0087-script-layer.md) | A sandboxed, budgeted, deterministic script layer (Rhai) | accepted |
| [0088](0088-host-layer.md) | A host layer under `apps/` where extension families meet | accepted |
| [0089](0089-host-bindings.md) | Host bindings: engine variables, scene, input and the physics world | accepted |
| [0090](0090-scripted-pool.md) | A pool game whose rules are a script | accepted |
| [0091](0091-surface-materials.md) | One surface definition for physics and look, with state | accepted |
| [0092](0092-fracture-and-script-access.md) | Fracture, and scripts that read and set material state | accepted |
| [0093](0093-scripting-visual-gate.md) | Gate for scripted scenes and materials | accepted |
| [0094](0094-rebound-speed-and-ball-torsion.md) | Rebound from the impact speed, and torsion between two balls | accepted |
| [0095](0095-first-contact-and-fouls.md) | First contact record and the wrong-ball-first foul | accepted |
| [0096](0096-in-scene-text.md) | In-scene text: built-in font, CPU raster, GPU pass | accepted |
| [0097](0097-console-text-input.md) | Text input events and the runtime console | accepted |
| [0098](0098-software-adapter-audit.md) | Software-adapter audit and the WARP concurrency crash | accepted |
| [0099](0099-instance-scatter-and-foliage.md) | Instance scatter and foliage | accepted |
| [0100](0100-mesh-level-of-detail.md) | Mesh level of detail | accepted |
| [0101](0101-image-based-lighting.md) | Image-based lighting | accepted |
| [0102](0102-gltf-pbr-materials-on-import.md) | glTF PBR materials on import | accepted |
| [0103](0103-water-surface.md) | Water surface | accepted |
| [0104](0104-content-pipeline-and-asset-sidecars.md) | Content pipeline and asset sidecars | accepted |
| [0105](0105-village-building-kit.md) | Village building kit and demo app | accepted |
| [0106](0106-tavern-interior-lighting.md) | Tavern interior lighting | accepted |
| [0107](0107-village-material-states.md) | Material states in the village | accepted |
| [0108](0108-tavern-game-room-physics.md) | Tavern game room: physics driven by a script | accepted |
| [0109](0109-animated-props-from-scene-time.md) | Animated props from scene time | accepted |
| [0110](0110-village-camera-tour.md) | Village camera tour and live window | accepted |
| [0111](0111-town-kit-and-layout.md) | Town kit and layout (village overhaul) | accepted |
| [0112](0112-trees-and-pbr-material-maps.md) | Real trees and procedural PBR material maps | accepted |
| [0113](0113-transparency-accumulator-precision.md) | 32-bit weighted-OIT accumulation (the smoke jitter) | accepted |
| [0114](0114-photographic-texture-sets.md) | Photographic texture sets | accepted |
| [0115](0115-grain-and-aberration-in-the-grade-pass.md) | Film grain and chromatic aberration in the grade pass | accepted |
| [0116](0116-blue-hour-sky-style.md) | A blue-hour sky over physical light | accepted |
| [0117](0117-aged-plaster.md) | Aged plaster from procedural layers over the photographs | accepted |
| [0118](0118-real-openings-and-old-houses.md) | Real window openings, rafter tails, cables and old houses | accepted |
| [0119](0119-parallax-depth-of-field-and-clouds-not-done.md) | Parallax, depth of field and the cloud layer: not done | accepted |
| [0120](0120-repeatability-diagnostics-and-cheap-software-village-tests.md) | Repeatability diagnostics and cheap software village tests | accepted |
| [0121](0121-deterministic-ordered-instance-cull-compaction.md) | Deterministic, ordered instance cull compaction | accepted |
| [0122](0122-cloud-map-tilt-for-ground-scenes.md) | Cloud cover map tilt: the root cause of the empty noon sky | accepted |
| [0123](0123-wet-paving-gloss.md) | Wet paving reflects the sky probe | accepted |
| [0124](0124-depth-of-field.md) | Depth of field as a gather pass after the temporal resolve | accepted |
| [0125](0125-village-form-castle-abbey-curved-street.md) | Castle, ruined abbey, curved west street and more varied houses | accepted |
| [0126](0126-parallax-occlusion-not-done.md) | Parallax occlusion mapping: still not done | accepted |
| [0127](0127-gltf-alpha-modes-and-double-sided.md) | glTF alpha modes and double-sided materials | accepted |
| [0128](0128-alpha-masked-shadow-casters.md) | Alpha-masked shadow casters | accepted |
| [0129](0129-screen-space-reflections.md) | Screen-space reflections | accepted |
| [0130](0130-light-shafts.md) | Light shafts | accepted |
| [0131](0131-parallax-occlusion-mapping.md) | Parallax occlusion mapping | accepted |
| [0132](0132-cumulus-clouds.md) | Cumulus clouds | accepted |
| [0133](0133-gothic-arches-and-castle-detail.md) | Gothic arches and castle detail | accepted |
| [0134](0134-street-bends-and-facade-detail.md) | Street bends and facade detail | accepted |
| [0135](0135-street-clutter-silhouettes-weathering-puddles.md) | Street clutter, house silhouettes, weathering and puddles | accepted |
| [0136](0136-wall-mask-weathering.md) | Wall weathering as a texture mask | accepted |
| [0137](0137-meadow-flowers-and-forest-crowns.md) | Meadow tones, wildflowers and forest crowns | accepted |
| [0138](0138-wall-span-trim-soot-and-castle-stone.md) | Wall span, trim, soot and castle stone | accepted |
| [0139](0139-vegetation-colour-and-cumulus-depth.md) | Vegetation colour and cumulus depth | accepted |
| [0140](0140-vines-castle-foot-and-upper-cloud-deck.md) | Vines, the castle's foot and an upper cloud deck | accepted |
| [0141](0141-physical-haze-castle-outcrop-and-vine-treads.md) | Physical haze over the land, the castle as an outcrop, vines on every tread | accepted |
| [0142](0142-cloud-shadows-ragged-crag-and-contour-vine-chains.md) | Cloud shadows on the ground, a ragged crag, contour vine chains | accepted |
| [0143](0143-rock-bake-visible-cloud-shadows-tree-variety-and-wind.md) | A baked crag rock, visible cloud shadows, cypress and elm, foliage wind | accepted |
| [0144](0144-ground-cover-wind-stone-cobbles-chipped-plaster-cyan-day-and-far-country.md) | Ground cover with wind, per-stone cobbles, saturated chipped plaster, a cyan day and the far country | accepted |
| [0145](0145-matt-foliage-painted-walls-with-stone-quoins-and-cached-lod-selection.md) | Matt foliage, painted walls with their own stone, quoins and a cornice, cached LOD selection | accepted |
| [0146](0146-stone-arch-staircase-pergola-jetty-and-reeds.md) | Stone arch with a walk, exterior staircase, rose pergola, jetty with a boat and reeds | accepted |
| [0147](0147-stepped-street-worn-paths-rose-beds-moss-ridged-peak.md) | Stepped street, worn footpaths, rose beds, wall-foot moss, ridged peak, cleaner lime | accepted |
| [0148](0148-band-limited-water-slope-aware-snow-sand-paths-moss-band-petal-roses.md) | Band-limited water, five-wave spectrum, snow by face, sand footpaths, a moss band, petal roses | accepted |
| [0149](0149-frame-profiler-and-shadow-and-view-culling.md) | Frame profiler, per-layer shadow culling, view culling | accepted |
| [0150](0150-shadow-caching-light-early-outs-and-hex-anti-tiling.md) | Shadow caching, light early-outs and hex anti-tiling | accepted |
| [0151](0151-building-relief-and-contact-light.md) | Roof courses, stepped window surrounds, village ambient occlusion and a warm ground | accepted |
| [0152](0152-bay-windows-hips-bulging-walls-and-bounce-light.md) | Bay windows, hipped roofs, bulging walls and baked bounce light | accepted |
| [0153](0153-staggered-far-cascades-direct-instance-upload-zwerchhaus-and-the-mill-in-the-town-kit.md) | Staggered far cascades, a direct instance upload, the Zwerchhaus and the mill in the town kit | accepted |
| [0154](0154-start-up-first-frame-grass-levels-and-shadow-level-of-detail.md) | Start-up, the first frame, grass levels and shadow level of detail | accepted |
| [0155](0155-reference-sheets-and-the-lab-specular-lobe.md) | Reference sheets (metallic x roughness matrix, procedural materials) and the lab's specular lobe | accepted |
| [0156](0156-lit-shader-lobes-with-the-lab-energy-fixes.md) | The lit shader's lobes, with the lab's energy fixes | accepted |
| [0157](0157-close-up-quality-control-plaster-detail-plants-stones-and-a-loading-screen.md) | Close-up quality control, plaster detail, plants and stones as geometry, a loading screen | accepted |
| [0159](0159-less-crooked-houses-and-rigid-windows.md) | Houses at 45 percent of the first crookedness, and windows, doors and bays that move as rigid pieces | accepted |
| [0160](0160-flicker-metric-and-the-tower-wall-seams.md) | A temporal flicker metric (`--flicker`), and the seams and fighting faces of the church tower's wall | accepted |
| [0161](0161-walking-speed-flicker-comparison.md) | A walking-speed comparison of normal and cache-free rendering (`--flicker-compare`); the cache and shadow LOD measure clean | accepted |
| [0162](0162-persistent-instance-buffers-and-the-rebase-kernel.md) | Persistent instance models: built once per batch, written to the GPU only when a bucket changes, moved to the camera by a kernel; bucket slots, cached cull bind groups; honest numbers on Intel and AMD | accepted |
| [0163](0163-chimney-courses-roof-tile-poses-walk-bounds-window-close-and-occlusion-data.md) | Chimney courses, roof-tile poses, measured walk bounds, a real window-close test, occlusion data, and a plants experiment that did not pay | accepted |
| [0165](0165-oriel-coplanar-side-faces-and-a-coincident-face-audit.md) | The oriel's timber posts shared a plane with its plaster sides and fought them (hatching on AMD); the posts stand 3 cm proud, a coincident-face audit test and an oriel flicker pass (0.2749 before, 0.0109 after on the rig) | accepted |
| [0166](0166-colour-discipline-village-grade.md) | Colour discipline of the village: muted plaster, a village-only grade, amber windows, calmer sky and night, sharper street focus | accepted |
| [0186](0186-star-systems-on-keplerian-rails.md) | Star systems on Keplerian rails: Sol as data, a libm-free solver, uniformly compressed orbits, a system clock | accepted |

The LOD transition technique (WS-05) is the combination of [ADR-0010](0010-terrain-lod-skirts-and-shared-border-sampling.md) (skirts, shared-border sampling) and [ADR-0014](0014-vertex-morph-attribute-geomorphing.md) (geomorphing), extended by [ADR-0031](0031-appearance-morph.md) (appearance morph).
