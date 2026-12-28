# Milestones

## v1.36 Frame profiler and culling (Shipped: 2026-12-23)

**Delivered:** (ADR-0149) a frame profiler (`FrameProfiler`, draw-call, triangle and upload counters, `village --profile` with overlay, `village --bench` over the tour) and the fixes it pointed to: per-layer GPU culling of shadow casters, bounding-sphere culling of shadow and scene draws, the village's big meshes in 64 m cells. On an Intel Arc B580 at 1080p the tour went from 59.9 to 21.3 ms of GPU time per frame (15.7 to 38.7 fps sustained), submitted triangles 372 M to 36 M.

**Phases completed:** 3 phases (175-177), goal 1 met, goal 2 partly (60 fps not reached), goal 3 (anti-tiling) not attempted

**Known gaps (tech debt):** shadow cascades still about 11 ms; main passes fragment bound; 4900 draw calls; per-frame instance upload; textures still tile; nothing pushed.

---
## v1.35 Village water, snow and ground (Shipped: 2026-12-23)

**Delivered:** (ADR-0148) water without stripes (five scattered waves, a pixel-footprint band limit `WaterSettings::band_limit` with CPU twin and parity), snow on the horizon peak by face direction, sand footpaths, petal-card rose blooms, a continuous textured moss band at the wall foot (`Surface::Moss`, a bare meadow strip), lighter reeds, rarer plaster chips.

**Phases completed:** 3 phases (172-174), 2 of 3 goals met, 1 in part (plaster still chipped); tower scaffolding not attempted

**Known gaps (tech debt):** no scaffolding; snow cannot show features finer than the far ring's cell; the sand tone is by eye; nothing pushed.

---

## v1.34 Village streets and ground (Shipped: 2026-12-23)

**Delivered:** (ADR-0147) a stepped street found by walking the mill lane over the height field (`kit::stepped_street`, a `Kind` so the overlap and lens tests cover it), worn dirt footpaths with a dry verge and wandering edges, rose beds, wall-foot moss, a peak with crests and gullies, cleaner lime plaster; gallery shots `steps`, `footpath`, `wallfoot`.

**Phases completed:** 3 phases (169-171), 1 of 3 goals met, 2 in part (path is dirt not sand, moss is clumps, peak snow by height only, plaster cleaner but chipped); tower scaffolding, reed tint and ripple banding not attempted

**Known gaps (tech debt):** no landings or handrail on the stepped street; fixed footpath coordinates; no snow-by-face rule; nothing pushed.

---

## v1.33 Village architecture and waterside (Shipped: 2026-12-23)

**Delivered:** `kit/structures.rs` (ADR-0146): a stone arch over the mill lane with a turned-baluster balustrade walk, the exterior two-flight staircase with a landing up to it, a pergola with climbing roses, a timber jetty with steps and a moored rowing boat, reed clumps; world placement through `Kind` so the existing overlap and lens tests cover them; gallery shots `arch`, `stairs`, `waterside`, the `lane` shot moved through the pergola and arch.

**Phases completed:** 3 phases (166-168), 2 of 3 goals met, 1 in part (nothing in the ground, plaster, peak or scaffolding goals was attempted)

**Known gaps (tech debt):** no sloped street with stepped kerbs, sand paths, ground rose beds, wall-foot moss, courtyard plaster tuning, snow-only-on-upward-faces peak or tower scaffolding; roses are blobs with cube blooms; `JETTY_AT` and `REEDS` are fixed coordinates; nothing pushed.

---
## v1.32 Village photorealism, eighth pass (Shipped: 2026-12-21)

**Delivered:** Conifers read green (the frost was sky specular at grazing angles on rough foliage: foliage maps are matt); saturated painted plaster (`WallWear` and `WallPaint`) with smooth irregular chips over grey and warm stone that is not paint coloured, stone quoins and a stepped cornice, a wider palette; the meadow's LOD selection measured (1.4 ms for 25 000 tufts, 2.5 to 3 ms for the whole village) and cached per 0.25 m camera cell; a ridged snow peak (ADR-0145).

**Phases completed:** 4 phases (162-165), 3 of 4 requirements met, 1 met in part

**Known gaps (tech debt):** no trellis arch with roses; the wall maps upload once per plaster surface (about twice the GPU memory); one stone set for all walls; quoins and cornice only on plain plaster faces; nothing pushed.

---
## v1.31 Village photorealism, seventh pass (Shipped: 2026-12-20)

**Delivered:** Ground cover with wind (a negative `sway` selects `wind_weight_low`, CPU twin and parity), meadow grass with LOD, flower clumps, ivy and roses on walls; per-stone cobble colour; the wall bake fixed so plaster finally chips, saturated tints; a cyan day sky and vivid grade; a far country of ridges and a snow peak; six new matching framings (ADR-0144).

**Phases completed:** 5 phases (157-161), 2 of 5 requirements met, 3 met in part

**Known gaps (tech debt):** opaque ivy and rose cards, no trellis arches or moss geometry, no sand paths, quoins, cornices, slopes or scaffolding; revealed stone tinted by the paint; the snow peak and ridges are smooth; nothing pushed.

---
## v1.30 Village photorealism, sixth pass (Shipped: 2026-12-20)

**Delivered:** A baked procedural rock (strata, cracks, lichen, moss, normal map) on the castle crag and its boulders; cloud shadows visible at the default azimuth (the village sky starts later in the drift, the ground march keeps its detail, the ambient dims in shade); cypress, elm and poplar variety and a vertex wind with a CPU twin and parity row (`--wind`) (ADR-0143).

**Phases completed:** 4 phases (153-156), 2 of 4 requirements met, 2 met in part (ADR-0143)

**Known gaps (tech debt):** rock texture seams where the projection axis changes and a smooth mud band; the cloud shadow is a broad bank of shade, not dapples; no bark sway or shadow-map sway, fixed wind direction; nothing pushed.

---

## v1.29 Village photorealism, fifth pass (Shipped: 2026-12-19)

**Delivered:** Soft cloud shadows on the village ground (a sun-aligned mask pass, `CloudSettings::ground_shadow_km`, `--cloud-shadow`, CPU twins and a parity row, planet frames byte-identical); the crag's earth borders ragged by noise and boulders in three shape classes; vine rows as contour chains of 2.5 m pieces with several rows per tread and the west planted (ADR-0142).

**Phases completed:** 4 phases (149-152), 1 of 3 requirements met, 2 met in part, optional goal not attempted (ADR-0142)

**Known gaps (tech debt):** crag rock face still has no texture, strata or normal map; cloud shadows are weak at the default azimuth and only the sun term is shadowed; flat light-green canopy patches not separately fixed; nothing pushed.

---

## v1.28 Village photorealism, fourth pass (Shipped: 2026-12-19)

**Delivered:** The cool distant forest fixed at its cause (the daylight sky boost also doubled the in-scatter over the land; `AtmosphereSettings::aerial_inscatter_gain` with default 1, planet frames byte-identical); the castle as a cut crag of stone ground and seeded boulders instead of a plinth; vine rows on every level terrace with alpha-cut leaves, visible wires and a close-up picture (ADR-0141).

**Phases completed:** 4 phases (145-148), 1 of 4 requirements met, 2 met in part, 1 not attempted (ADR-0141)

**Known gaps (tech debt):** unhazed conifer hue a little cooler than reference 8; the crag's rock face is smooth at distance and its earth bands step at 1.5 m; one vine row per terrace in the main shot and the west terraces are empty; no ground cloud shadows (the village lit shader has no cloud mask); the upper deck's parallax in motion is still unrecorded; nothing pushed.

---

## v1.27 Village photorealism, third pass (Shipped: 2026-12-19)

**Delivered:** Vine rows of leaf cards on posts and wires with grapes; the castle on a battered rough-stone footing with boulders instead of a tan slab; a second cloud deck (`CloudSettings::upper_deck`, altocumulus at 6.2 km drifting faster than the cumulus, density function with CPU twin and parity row); warmer tree tints (ADR-0140).

**Phases completed:** 4 phases (141-144), 1 of 4 requirements met, 2 met in part, 1 not met (ADR-0140)

**Known gaps (tech debt):** vine wires and grapes are invisible at distance, leaves are opaque cards, rows only on flat terrace parts; the castle footing is not blended into the terrain and its boulders repeat one shape; the upper deck casts no ground shadow and its parallax was not recorded in motion; the distant forest is still cooler and hazier than reference 8; nothing pushed.

---

## v1.26 Village photorealism, second pass (Shipped: 2026-12-19)

**Delivered:** Greener vegetation (the conifer albedo was the cause: twice as bright, a more saturated meadow, ADR-0139); the wall bake two periods wide, string courses excluded from it, sooted chimneys, eave streaks, and the castle drawn from a weathered stone bake instead of a pale block (ADR-0138); cumulus with wind shear (shader function with CPU twin and parity row) and darker bases.

**Phases completed:** 4 phases (137-140), 1 of 4 requirements met, 3 met in part (ADR-0138, ADR-0139)

**Known gaps (tech debt):** distant forest still cooler and hazier than the references; sill and eave streaks and soot are geometry; walls over 18.3 m repeat the bake; round towers show stone facets; no towering anvils and no second cloud deck (parallax needs a second march); cloud march and ambient change have no CPU twin; nothing pushed.

---

## v1.25 Village weathering and vegetation (Shipped: 2026-12-18)

**Delivered:** Wall weathering as a texture mask (replacing v1.24's geometry decals): each plaster photograph is baked into a wall-sized lookup with rising damp, moss (more on a north wall), rain streaks and plaster fallen to show brick, mapped at placement by distance along the wall and height over the ground with a per-building offset and one of six hue/value tones (ADR-0136). A meadow with lush and dry tone patches, grass tufts in three palettes at four times the density and clumps of wildflowers; tree crowns darker inside and lighter at the rim in groves of slightly different green (ADR-0137). No shader changed.

**Phases completed:** 4 phases (133-136), 2 of 4 requirements met, 1 met in part, 1 not attempted (ADR-0136, ADR-0137)

**Known gaps (tech debt):** streaks under sills and soot near chimneys are not in the wall texture (sill streaks stay geometry), orientation is north or not, a long wall repeats its 9 m bake and a tall gable stretches it, about 96 MB more GPU memory for the bakes; meadow tones step on 1.5 m triangles, flowers and tufts exist only round the town, the distant fir forest is still a dark hazy mass; towering cumulus not attempted; nothing pushed.

---

## v1.24 Village lived-in detail (Shipped: 2026-12-17)

**Delivered:** Street clutter from the procedural kit: hand carts, crate and barrel stacks, sacks, firewood, hay, benches, sign posts, market stalls with striped awnings, a well, washing lines, bunting and banners, seeded along streets and the square (village `--props <0..1>`, shots `clutter` and `market`), kept out of the first view of a camera. House silhouette variety: per-house storey heights and eaves, off-centre ridges, cross-wings, lean-to sheds, shed dormers, brick and paired chimneys, thatch. Wall weathering (moss, stain, fallen plaster showing brick, stone footings, per-house wear). Puddles on wet cobbles that reflect the buildings (shot `puddles`). ADR-0135.

**Phases completed:** 5 phases (128-132), 4 of 4 requirements satisfied (ADR-0135)

**Known gaps (tech debt):** clutter is static, sparse at distance and has no villagers; weathering is thin geometry with crisp edges and subtle on low-wear houses; rows share a footprint size and no corner buildings; puddles are plates above the paving and reflect only what is on screen; seven more surfaces and GPU material copies; nothing pushed.

---

## v1.23 Village photorealism gaps (Shipped: 2026-12-17)

**Delivered:** Parallax occlusion mapping from the photo sets' height maps, riding in the orm alpha, with a CPU twin and a GPU parity test; village `--pom` (ADR-0131). Cumulus-shaped clouds through `CloudSettings::cumulus` and a shaping function with a CPU twin and compute parity (ADR-0132). Pointed Gothic arches and tracery on the abbey, the arch-face rings fixed at their cause (per-sliver UVs), a more detailed castle (ADR-0133). The north street and south road bend, doors in three styles, slatted shutters in three paints, plaster damp bands and streaks (ADR-0134).

**Phases completed:** 5 phases (123-127), 4 of 4 requirements satisfied (ADR-0131 to ADR-0134)

**Known gaps (tech debt):** POM moves faces only (no silhouette, no self-shadow); clouds are fair-weather cumulus on a half-resolution pass, only the shaping has a twin; abbey tracery unglazed; castle small at distance; plaster ageing is geometry; houses come from one generator; nothing pushed.

---

## v1.22 Commercial-engine capability gaps (Shipped: 2026-12-17)

**Delivered:** Alpha-masked materials cast the shadow of their cut-out (ADR-0128). Screen-space reflections in the HDR chain, with sky-probe fallback and roughness fade, so wet paving shows the lit buildings (ADR-0129). Radial light shafts from the sun (ADR-0130). The scalar `KHR_materials_specular` factor imports as reflectance. Each GPU pass has a CPU twin and a parity row; the village has `--ssr` and `--shafts`.

**Phases completed:** 4 phases (119-122), 4 of 4 requirements satisfied (ADR-0127 to ADR-0130)

**Known gaps (tech debt):** SSR reflects only what is on screen, one sharp ray, scalar Fresnel weight, no water or transparent surfaces; shafts need the sun in front of the camera, only the sky lets light through, and ignore shadows in the fog; morph casters cast solid shadows; no `specularColor`/specular textures or `TEXCOORD_1`; nothing pushed.

---

## v1.22 Commercial-engine capability gaps (Shipped: 2026-12-17)

**Delivered:** Alpha-masked materials cast the shadow of their cut-out (ADR-0128). Screen-space reflections in the HDR chain, with sky-probe fallback and roughness fade, so wet paving shows the lit buildings (ADR-0129). Radial light shafts from the sun (ADR-0130). The scalar `KHR_materials_specular` factor imports as reflectance. Each GPU pass has a CPU twin and a parity row; the village has `--ssr` and `--shafts`.

**Phases completed:** 4 phases (119-122), 4 of 4 requirements satisfied (ADR-0127 to ADR-0130)

**Known gaps (tech debt):** SSR reflects only what is on screen, one sharp ray, scalar Fresnel weight, no water or transparent surfaces; shafts need the sun in front of the camera, only the sky lets light through, and ignore shadows in the fog; morph casters cast solid shadows; no `specularColor`/specular textures or `TEXCOORD_1`; nothing pushed.

---

## v1.21 Village sky, depth and form (Shipped: 2026-12-16)

**Delivered:** The noon sky draws clouds: the root cause was the pole of the cloud cover map standing overhead in a ground scene, fixed in the engine by `CloudSettings::map_tilt_rad` (ADR-0122). Wet paving glosses and reflects the sky probe (ADR-0123). A depth of field pass (24-tap gather, CPU twin, GPU parity test, parity-table row) focuses every shot (ADR-0124). The village has a castle with curtain wall, towers, gatehouse and keep on a hill, a ruined abbey on a terrace, a bending west street and steeper, more varied houses with deeper jetties, dormers, oriels and chimneys (ADR-0125); new shots `sky`, `castle`, `abbey`.

**Phases completed:** 5 phases (114-118), 4 of 5 requirements satisfied (parallax occlusion not done, ADR-0126; ADR-0122 to ADR-0126)

**Known gaps (tech debt):** clouds are soft fibrous cover-map cumulus, not towering; no reflections of buildings in wet streets or puddles; DoF is a display-colour gather (no bokeh, no foreground spread); abbey arches are round with ring artefacts on the ashlar; only the west street bends; the castle is plain boxes and cylinders; no parallax occlusion; nothing pushed. See `milestones/v1.21-MILESTONE-AUDIT.md`.

---

## v1.20 Village form and light (Shipped: 2026-12-15)

**Delivered:** The village looks more like the reference photographs. Every camera was re-aimed (no lamp post through the square, a test keeps props and walls out of the lens); the default light is a blue hour (blue sky and shade, warm lanterns and windows) and the valley shots are a bright day (ADR-0116); plaster is desaturated and aged with blotches and rain streaks (ADR-0117); windows are real openings with reveals and recessed glass, dark ones have closed shutters, eaves have rafter tails, wires with lanterns cross the streets and houses lean, bow and sag by a seeded displacement (ADR-0118); the ground is a CC0 meadow with denser grass and forest and less shore foam.

**Phases completed:** 5 phases (107-111), 5 of 5 requirements satisfied with cuts (ADR-0116 to ADR-0119)

**Known gaps (tech debt):** no parallax occlusion or depth of field and no clouds in the noon sky (ADR-0119), generic plaster ageing, flat doors, no abbey or proper castle, straight streets, dark-box vineyard, visible ground tiling at distance, nothing pushed. See `milestones/v1.20-MILESTONE-AUDIT.md`.

---

## v1.19 Photoreal materials (Shipped: 2026-12-15)

**Delivered:** The village is drawn with scanned CC0 photographic PBR textures (16 Poly Haven sets at 1K under `assets/photo`, each with licence, author, source URL and retrieval date, enforced by a test; fetched by `scripts/fetch_polyhaven.py`) instead of procedural noise: cobbles, three weathered plasters tinted into the palette, beams and planks, terracotta, slate, reed, stone, iron, moss and earth, bark. Textures repeat at real-world size with a per-building phase and dirt or moss baked into the crevices; `--procedural-textures` keeps the v1.18 maps. The grade pass gained film grain and chromatic aberration with a CPU twin, GPU parity tests on the software adapter and an enforcing CI step. Pictures were re-rendered and compared with the reference photographs.

**Phases completed:** 4 phases (103-106), 4 of 4 requirements satisfied with cuts (ADR-0114, ADR-0115)

**Known gaps (tech debt):** no parallax or displacement (no height slot in the lit path), no depth of field, leaf cards and needles still procedural, no CC0 foliage or props, ACES kept over Hable filmic, per-surface GPU copies of the maps, nothing pushed. See `milestones/v1.19-MILESTONE-AUDIT.md`.

---

## v1.18 Village overhaul (Shipped: 2026-12-15)

**Delivered:** The v1.17 village was rebuilt to show the engine's materials, bump mapping and sky. A town kit v2 (seeded house types, steep roofs, jetties, real half-timbering, oriels, turrets, signs, lanterns, a clock gate, stone bridge with twin gate towers, wall, castle) and a row-based layout enclose narrow cobbled streets around a half-timbered square on a river terrace with vineyards and wooded hills. Real branching trees (oak, round, poplar, fir, spruce) are scattered with LOD. Every surface has procedural albedo, normal, roughness and occlusion maps (irregular cobbles with a wet variant, plaster, tiles, slate, timber, ashlar, bark, iron); `--no-bump` and `--azimuth` give the bump on/off and time-of-day pictures. The smoke jitter of v1.17 was traced to half-precision order-dependent OIT accumulation; a 32-bit accumulator removed it and the test tolerance.

**Phases completed:** 6 phases (97-102), 7 of 7 requirements satisfied (ADR-0111 to ADR-0113)

**Known gaps (tech debt):** painted window openings, geometric leaf cards (no alpha cut-out), straight streets, no ruined abbey, simplified half-hip, half-precision OIT remains where 32-bit blending is unsupported, a white river-bank line in aerial shots. See `milestones/v1.18-MILESTONE-AUDIT.md`.

---

## v1.17 German village demonstration (Shipped: 2026-12-14)

**Delivered:** The first demonstration scene: a small German village at dusk (`apps/village-demo`). A procedural Rust building kit makes half-timbered houses, a church, a mill with a water wheel, a bridge, props and a furnished tavern from specifications and seeds (no modelling tool is installed); a layout on a height function adds a square, streets, a stream, forests and a burnt barn. It draws with the v1.16 foundations (scatter with LOD, image-based lighting, water) plus cascaded shadows, fog and clustered lights; the tavern is lit by a flickering fire and lamps while the sky's ambient fades out indoors. Wet, snow and char variants come from the material state library. A Rhai script on the scripted-demos host runs a game room where a tankard shatters and a ball scatters nine pins, replaying bit for bit. The wheel, a swinging sign and chimney smoke move from scene time, and a keyframed camera tour (or a fly camera in a window) shows it all.

**Phases completed:** 7 phases (90-96), 7 plans, 15 of 15 requirements satisfied (ADR-0105 to ADR-0110)

**Key accomplishments:**

1. A picture was looked at after every change and the look tuned instead of any tolerance; the pictures found a chimney stack filling the hearth, lights wrongly added to every house and an interior as bright as the street.
2. Time is explicit everywhere (waves, flicker, smoke, wheel, sign, physics, tour), so a picture at `--time t` is reproducible; the physics run is bit identical across runs.
3. A spline tour that dipped under the ground was caught by a test and replaced by an eased straight path.

**Known gaps (tech debt):** boxes, beams and lathes only, no GLB export of the kit; indoors by camera position, no light through walls; wet is subtle; no rain or falling snow; pins and tankards are boxes in the physics, no sound or player input; on a hardware adapter two renders of a frame with smoke differ in a few silhouette pixels (software adapter exact, cause not found); the live window was not used interactively; a white band shows at the far horizon of the aerial shot; nothing was pushed. See `milestones/v1.17-MILESTONE-AUDIT.md`.

---

## v1.16 Demonstration foundations (Shipped: 2026-12-14)

**Delivered:** What a conventional showcase scene needs and the engine lacked. Seeded instance scatter with slope, height and density masks and foliage meshes (conifer, broadleaf, grass, rice) draw a meadow of nearly nine thousand instances where the GPU cull equals the CPU cull; mesh level of detail (vertex-clustering chains, screen-space error with hysteresis, per-level batches) halves the triangles with a picture that stays close. Image-based lighting (SH irradiance and prefiltered specular from a procedural or equirect environment) lights the lit path, with a CPU twin that equals the GPU. glTF materials keep their normal, metallic-roughness and occlusion maps, factors and emissive on import. A water plane in the post chain (Fresnel blend of reflection and refraction, absorption, foam, waves) has a CPU twin and a pond picture. Asset sidecars record each committed file's licence and a test enforces them.

**Phases completed:** 7 phases (83-89), 7 plans, 22 of 22 requirements satisfied (ADR-0099 to ADR-0104)

**Key accomplishments:**

1. Every GPU path has a CPU twin and a parity test that runs on the hardware and the software adapter (IBL within 0.6 of 255, water within 0.93 of 255, imported material equal to the hand-built one).
2. Spacing of scattered instances holds by construction (cell shrunk by half the minimum spacing), not by rejection.
3. Pictures were rendered and looked at: the first render of the foliage had inverted bands and the first pond had moire and a wide foam band; both were fixed at the cause.

**Known gaps (tech debt):** no wind, billboards or alpha-cut leaves; level changes pop; no probes or multi-scattering in IBL; alpha mask, emissive textures and texture transforms are not imported; the water reflects a sky gradient only, writes no depth and has no river picture; nothing was pushed, so hosted CI (and the 35 minute image-diff cap) is untested. See `milestones/v1.16-MILESTONE-AUDIT.md`.

---

## v1.15 Debt paydown and in-scene text (Shipped: 2026-12-13)

**Delivered:** The debts carried since v1.11 and v1.14, and a text path. A ball set down millimetres above a floor no longer hops higher than it fell (the rebound used the closing speed after the substep's gravity; it now uses the impact speed at the touch), balls can share spin about their line of centres, and the engine records which ball the cue ball touched first so the scripted pool calls wrong-ball-first fouls. The engine has in-scene text: a built-in 5x7 font, a CPU rasteriser, a GPU pass equal to it byte for byte, screen and world-anchored labels through the SDK; the pool window shows the power as percent and m/s and names the contacts of the prediction. Typed text reaches the engine (`InputEvent::Text`) and a console runs `Vars` commands (HOT-02, open since v1.9). The software-adapter claims ("WARP crashes") were audited: the tests pass there and are now enforced in CI, and the one real crash (`terrain_relief`, `d3d10warp.dll`) was root-caused to WARP corrupting memory when two devices of one process render at once and fixed with one software device per process (0 crashes in 300 cold launches, 3 in 100 before).

**Phases completed:** 6 phases (77-82), 6 plans, 17 of 17 requirements satisfied (ADR-0094 to ADR-0098)

**Key accomplishments:**

1. Evidence by counts: the crash fix is justified by 100 and 300 cold-launch loops and a captured faulting stack, and a creation-only lock that failed (4 of 200) was dropped.
2. Text with a CPU twin: `rasterize_rgba8` is the truth and the GPU pass matches it byte for byte on hardware and WARP.
3. Goldens that moved (pool traces, scripted scene and fracture) were regenerated only for contacts whose maths changed, with the pictures looked at.

**Known gaps (tech debt):** a step still depends on body insertion order; at 60 Hz a 50 mm drop at restitution 0.95 returns 73 % (e^2 is 90 %); world labels have no depth test and the font is upper-case ASCII; the console has no IME preview, cursor movement or history; the WARP fault inside `d3d10warp.dll` is not identified and no upstream report is filed; `desert_golden` and `frame_baseline_planet` are not in CI; nothing was pushed, so hosted CI is untested. See `milestones/v1.15-MILESTONE-AUDIT.md`.

---

## v1.14 Scripting and material simulation (Shipped: 2026-12-13)

**Delivered:** A sandboxed, deterministic script layer (Rhai: closed host surface, per-call operation budget with no clock, typed errors with file and line, hot reload that keeps script state), a host layer under `apps/` where scripting meets the physics world, and two demonstrations: a pool game whose rules (scratch, turn, groups, the eight ball) and autoplayer are a script that is edited while the window runs, and a scene script that spawns bodies. Materials that behave: one RON surface definition gives the physics contact table, density and PBR look; wetness, wear, heat and char change grip and appearance through one rule and are advanced from zones and lost energy; glass and ceramic break into momentum-conserving shards; scripts read and set the state and see fractures. Every scripted run is a trace that replays without the script.

**Phases completed:** 6 phases (71-76), 6 plans, 22 of 22 requirements satisfied (ADR-0087 to ADR-0093)

**Key accomplishments:**

1. A new dependency rule (apps may use several families, nothing may depend on an app) keeps the core and the extensions free of each other.
2. `physics-core` gained `remove`, per-body grip and a per-step impact impulse without changing any existing golden hash.
3. A picture gate with 21 negative controls over five pictures, a window test on the software adapter enforced in CI, and a documentation test that every flag, environment variable and script function is in `docs/sdk-usage.md`.

**Known gaps (tech debt):** Rhai is not hardened against hostile code; no foul for the wrong first contact; fixed fracture patterns; heat does not conduct; the default 60 Hz step hops a ball released a few millimetres above the floor; the PBR sheet golden was made on Windows only; nothing was pushed, so hosted CI is untested. See `milestones/v1.14-MILESTONE-AUDIT.md`.

---

## v1.13 Pool game: force and prediction (Shipped: 2026-12-13)

**Delivered:** Force control for the cue (a power meter on the rail, percent and m/s in the title, coarse and fine adjustment, mouse pull-back and release) and a shot prediction: the shot is played ahead on a clone of the game with the real solver (spin and squirt included) and drawn on the cloth two interactions deep, the cue ball to its first contact with a ghost ring, then the struck ball and the deflected cue ball to their next contact, with markers and distinct colours; `F` shows or hides it, `X` switches the depth, `--predict` sets the start.

**Phases completed:** 3 phases (68-70), 3 plans, 12 of 12 requirements satisfied (ADR-0084 to ADR-0086)

**Key accomplishments:**

1. The prediction equals the played shot bit for bit at every step of every path (tests in `predict.rs` and through the window).
2. `physics-core` got an observation-only per-substep contact log, because balls at pool speeds meet and part inside one fixed step.
3. Bounded work: slices of 40 steps, reused buffers, cost measured in a bench.

**Known gaps (tech debt):** numbers only in the title, frozen balls not seen as hit, only two object colours, pictures by looking, no real window run by a person. See `milestones/v1.13-MILESTONE-AUDIT.md`.

---
## v1.12 Pool game: look and play (Shipped: 2026-12-13)

**Delivered:** PBR surfaces in the engine's lit path (GGX, clear coat, normal and ORM maps, CPU reference, GPU parity on hardware and the software adapter) and a pool window that uses them (felt, scanned walnut, numbered phenolic balls, three shadowed lamps), plus a playable cue: mouse and key aiming, power and spin, cue stick and aim line drawn in the scene, ball in hand after a scratch, optional squirt, and played sessions written as replay traces that `--verify` reproduces.

**Phases completed:** 4 phases (64-67), 14 of 14 requirements satisfied (ADR-0080 to ADR-0083)

**Known gaps (tech debt):** window pictures are checked by looking, not by golden; squirt is linear; no camera control in the aiming window. See `milestones/v1.12-MILESTONE-AUDIT.md`.

---

## v1.11 Physics foundations (Shipped: 2026-12-12)

**Delivered:** A small deterministic rigid-body physics extension (`extensions/physics`) and a pool table that exercises it: fixed-step f64 world, spheres, planes and boxes, broadphase, narrow phase, ray and overlap queries, sphere time of impact, a sequential-impulse solver with friction, spin, rolling and material pairs, a table with cushions, six pockets and a rack, a cue strike API, ray traced PNG sequences, a live window on the engine wgpu path, replay traces, a picture gate with negative controls, benches and an allocation check. The core stays free of any physics assumption.

**Phases completed:** 6 phases (58-63), 6 plans, 24 of 24 requirements satisfied

**Key accomplishments:**

1. In-house deterministic solver chosen over wrapping rapier; state hash over every body; a 200-body golden (ADR-0073, ADR-0076).
2. Collision detection, queries and speculative sphere time of impact (ADR-0075); ball dynamics with sliding to rolling and spin (ADR-0077).
3. Pool table, rack, cue strike, six pockets, ray traced frames (break, spin, pocket) and a live window (ADR-0078).
4. Replay traces with 13 negative controls, a picture gate with 12, step benches and an allocation test (ADR-0079).

**Known gaps (tech debt):** no squirt or cue model; the step allocates temporaries; CI steps not yet run on a runner. See `milestones/v1.11-MILESTONE-AUDIT.md`.

---

## v1.10 Material lab II: photographic materials (Shipped: 2026-12-12)

**Delivered:** The material lab renders a photographic 3x3 sheet of nine real CC0 scans on the CPU and the GPU: an importer and a licence sidecar per material, presets, labels and a live switcher, an exact-silhouette parity fix and a threaded renderer with a BVH, mip filtering, AO and procedural image-based lighting, deep parallax with height self-shadow and true displacement, sinusoidal poles and metered exposure, and a visual regression gate with negative controls and a golden-regeneration command that writes a contact sheet. No planetary code in the general crates, no new dependency.

**Phases completed:** 6 phases (52-57), 6 plans, 22 of 22 requirements satisfied (the nine scans are 512 px instead of 1K-2K)

**Key accomplishments:**

1. `import_material` turns an ambientCG-style pack into a material folder with correct sRGB and linear slots, caps and a licence sidecar; nine real CC0 materials ship (ADR-0066); a 3x3 reference sheet with presets (`photo-rim`), bitmap labels and a live switcher (ADR-0067).
2. The Phase 53 GPU tolerance of 32 levels hid a real divergence; the root cause (float silhouette tests on edge samples and a cancelling discriminant) was fixed with an integer coverage test, the bound returned to 2 levels (ADR-0068); the CPU renderer runs over `engine-jobs` byte-identically for any thread count and GLB meshes use a BVH (ADR-0069); a 2048 x 2048 sheet takes 2.2 s on one thread.
3. Trilinear mips from ray-differential footprints (71 levels of aliasing on a 2K checker to 0), an AO switch and procedural studio and daylight environments with SH9 irradiance and prefiltered specular, on both renderers (ADR-0070).
4. Deep parallax, height-field self-shadow, ray-marched true displacement of spheres with changing silhouettes, a sinusoidal projection without pole pinching and metered exposure so plaster and gravel keep their detail, with GPU parity of 1 level on WARP and the Arc (ADR-0071).
5. `gpu_lab` is now a visual regression gate: the reference sheet on the software adapter against the shared CPU golden, nine sheet changes that must fail, and `scripts/update-lab-goldens.sh` that rewrites goldens and writes a contact sheet (ADR-0072).

**Stats:** 8 commits since `560d751` (`docs: start milestone v1.10`), 2026-12-12; 141 files changed (+5957/-271) including images and scans, no new dependency, `Cargo.lock` unchanged.

**Known gaps / tech debt accepted at close (see milestones/v1.10-MILESTONE-AUDIT.md, status tech_debt, no blockers):**

- 512 px scans, no anisotropic filtering, subsurface, clearcoat or bloom, procedural instead of HDRI environment
- Displacement is a shell ray march on spheres only; one hardware pixel at 13 levels on the Intel Arc is a documented branch-flip noise floor
- Linux lavapipe lab goldens never regenerated, macOS has no GPU goldens by design, nothing pushed so CI has not run; no full-workspace test run (disk)
- HOT-02 console text-entry widget still deferred

Known deferred items at close: 22 pre-existing open items (4 old verification gaps, 13 quick tasks, 5 todos), unchanged (see STATE.md Deferred Items).

---

## v1.9 Quality and material lab (Shipped: 2026-12-12)

**Delivered:** A headless, golden-testable material lab in the conventional app and the debt of the earlier general-core phases paid: PBR material files with texture sets, a CPU reference renderer of a material sheet, a WGSL PBR pass with software-adapter goldens and a live viewer, glTF/GLB models in the lab, the asset graph wired to residency with checked scene loads, render-pipeline shader reload, and a code review plus VALIDATION files for phases 36-44. No planetary code in the general crates, no ECS, physics, scripting or new heavy dependency.

**Phases completed:** 7 phases (45-51), 7 plans, 28 of 29 requirements satisfied (HOT-02 console text entry deferred: the platform delivers no text input)

**Key accomplishments:**

1. `*.material.ron` plus PNG map folders load into `Material` with typed errors and a starter set of six materials (ADR-0060); a versioned sheet file and a deterministic CPU sphere renderer write PNGs headlessly (ADR-0061).
2. A WGSL PBR pass with normal, bump and parallax relief matches the CPU image within 2 levels, with per-OS goldens on software adapters and a `--live` viewer driven by `Vars` (ADR-0062); the FXC unsigned-carry miscompile behind the WARP divergence was found and fixed, with a repro.
3. GLB models in the lab and an `assets/` convention with a Blender sample (ADR-0063); `ManagedAssets` drives residency from the asset graph and `load_scene_checked` reports every missing asset (ADR-0064).
4. Shader hot reload covers the lit and unlit render pipelines, keeping the old pipeline on error, reloading live in the lab (ADR-0065).
5. Phase 51 reviewed phases 36-44 and fixed real bugs with regression tests: shader reload dying after a first failed edit, zero-length rotations producing NaN transforms, stack overflow on long asset chains, plus caps and validation gaps in crash reports, action maps and runtime variables.

**Stats:** 11 commits since `b9c206f^` (`docs: start milestone v1.9`), 2026-12-12; 198 files changed (+8137/-239) at the time of the phase 51 fix commit, no new dependency.

**Known gaps / tech debt accepted at close (see milestones/v1.9-MILESTONE-AUDIT.md, status tech_debt, no blockers):**

- HOT-02: no console text-entry widget; other render pipelines (OIT, post, shadow, atmosphere) still need a restart to reload
- Reviews were by read-only agents; no full-workspace test run and no slow planetary suites at close (disk); Linux and macOS goldens for the lab and free-flight not verified here
- Left review findings: unbounded event queues if a host never swaps, no entity-count cap in scene files, integer variable ranges exact only to 2^53, profiler panel row cap, FlyCamera/FreeFlight bad-dt ordering
- Carry-overs unchanged: 999.36, 999.37, GRAPH-02, PROF-01, AO-01, VOL-02, sky-view table, hex kernels, 999.34; deferred by choice: cook tool, asset sources, semver tooling, collision trait

Known deferred items at close: 22 pre-existing open items (4 old verification gaps, 13 quick tasks, 5 todos), unchanged (see STATE.md Deferred Items).

---

## v1.8 Content and tooling (Shipped: 2026-12-11)

**Delivered:** The general core gained content and iteration tooling with no planetary code, ECS, physics, scripting or new dependency: a typed runtime variable registry with a command interpreter, shader hot reload with an error overlay, a versioned scene file with save/load, and an asset dependency graph with lifetime classes.

**Phases completed:** 4 phases (41-44), 6 plans (2, 2, 1, 1), 15/15 requirements satisfied (SHD-02 and SHD-03 for single-file compute kernels only)

**Key accomplishments:**

1. `engine_core::Vars`: typed bool/int/float/text variables with ranges, change observation, a per-user ron layer, an `ARC_VARS` override and a `help/list/get/set/reset` command interpreter carried by `SceneState` (ADR-0056).
2. Shader hot reload: naga validation without a device, a pipeline swap inside a wgpu error scope that keeps the old pipeline on any error, an opt-in `ARC_SHADER_RELOAD` mtime watcher and errors shown as overlay notes (ADR-0057).
3. A versioned, size-capped ron scene file in `engine-world` with exact `World` round trip (hierarchy, f64 transforms, frames, metadata), typed errors and a marked-unstable format (ADR-0058).
4. `AssetGraph` and `Lifetime` in `engine-assets`: cycle-rejecting dependency graph, stable dependencies-first closure, release by lifetime class that keeps a shared asset while a dependent lives, and an once-only post-load hook in dependency order (ADR-0059).

**Stats:** 9 commits since `93c030e` (`docs: start milestone v1.8`), 2026-12-11; 32 files changed in total, 22 under crates, extensions and xtask (+1960/-20), no new dependency.

**Known gaps / tech debt accepted at close (see milestones/v1.8-MILESTONE-AUDIT.md, status tech_debt, no blockers):**

- Shader reload covers single-file compute kernels only; render pipelines need a restart; the GPU swap test skips on software adapters; watcher-to-overlay never run in a live window
- No console text-entry widget; scene asset references unchecked on load; asset graph not wired to `ResidencyManager`; untyped graph edges
- No VALIDATION.md and no code review for 41-44; full workspace tests not run for 43-44 (disk); slow planetary suites not run
- Carry-overs: 999.36, 999.37, GRAPH-02, PROF-01, AO-01, VOL-02, sky-view table, hex kernels, 999.34; deferred by choice: cook tool, asset sources, semver tooling, collision trait

Known deferred items at close: 22 pre-existing open items (4 old verification gaps, 13 quick tasks, 5 todos), unchanged from v1.7 (see STATE.md Deferred Items).

---

## v1.7 Engine foundations (Shipped: 2026-12-11)

**Delivered:** The general core gained CPU-side runtime foundations with no planetary code, ECS, physics or new dependency: a job counter with a helping wait and ordered map, typed events with a declared stage order, input actions, a crash report with CPU memory counters and a written error policy, and an in-process profiler panel that costs nothing when off.

**Phases completed:** 5 phases (36-40), 10 plans (2 each), 14/16 requirements satisfied and 2 partial (CRASH-02, SPAN-02)

**Key accomplishments:**

1. `JobCounter`, `submit_counted`, `wait_counter`/`wait_helping` (a worker can fan out and join on a small pool), `JobSystem::map` in input order and `stats()` (ADR-0051).
2. `EventQueue<T>` with a cursor and an `Events` registry, `UpdateStage` order tracked by `Runtime`, one swap per frame on every exit path; the queue costs about 1 percent of a 20k-entity world update (ADR-0052).
3. `ActionMap` with actions, axes, contexts, chords, dead zones, rebinding and ron; the flight controllers run on default maps with the scripted trace pinned bit for bit (ADR-0053).
4. A panic hook that writes a crash report (message, location, frame, adapter, memory counters, recent log, backtrace flag), named CPU memory counters, the error policy, and a measured baseline of 7 allocations per headless frame (ADR-0054).
5. A bounded span ring with per-thread call-tree aggregation and a debug-ui profiler section; release cost 68 ns disabled (baseline 91 ns), 248 ns enabled per span (ADR-0055).

**Stats:** 18 commits (2026-12-11), git range a87d2c3 (`docs: start milestone v1.7`) to the close commit; 52 non-planning files changed in the phases, +3356/-111 lines.

**Known gaps / tech debt accepted at close (see milestones/v1.7-MILESTONE-AUDIT.md, status tech_debt, no blockers):**

- CRASH-02 partial: only `streaming.cpu` is fed; no jobs memory counter
- SPAN-02 partial: render passes are not individual spans; no per-frame bars; no Tracy or puffin export
- No gamepad device backend; events are not fed by input; typed entity data not started
- Thread budget against rayon is policy only
- No VALIDATION.md or code review for 36-40; slow planetary debug suites not run this milestone
- Carry-overs: 999.36, GRAPH-02, PROF-01, AO-01, VOL-02, sky-view table, hex kernels, 999.34, 999.35; new 999.37

Known deferred items at close: unchanged from v1.6 (see STATE.md Deferred Items).

---

## v1.6 GPU cell completion and debt cleanup (Shipped: 2026-12-10)

**Delivered:** Synthesised colour now reaches the drawn vertex buffer (vertex rate) with a mesh-level pair comparison, the uv and geomorph target of cube cells are produced by a kernel and the whole GPU-built vertex buffer is verified word by word against the CPU mesh, the Phase 30 process debt is closed, and one honest cold and warm end-to-end measurement plus the slow suites settled the defaults: no GPU path wins, so all stay off.

**Phases completed:** 3 phases (33-35), 11 plans (4, 4, 3), 10/12 requirements satisfied and 2 partial (CELL-03, CELL-04)

**Key accomplishments:**

1. A generic pack-scatter kernel and stage promotion write GPU colour tiles into the land colour of drawn dataset cells; mesh-level comparison on the Arc B580 and WARP, reviewed renders, vertex-rate limit recorded (ADR-0048).
2. A cell kernel (uv by the shared rule table, geomorph target in an origin-relative f32 formulation) with CPU twins that equal the CPU morph exactly, tolerances measured on both adapters, and a whole-vertex-buffer ledger (ADR-0049).
3. Phase 30 got its VERIFICATION.md and real SUMMARYs.
4. The stream bench now covers cpu, detail, colour, cell and all on the cube and the real dataset, cold and warm, with process CPU and peak working set; no row hitched or waited, none lowered render-thread or total CPU time, dataset `all` cost +23 % CPU (ADR-0050).
5. The slow suites ran in release on the hardware adapter (terrain_stream, gpu parity, appearance_handover*, dataset_descent_gate with the real pack, the whole planetary-app crate) with no failure and no changed golden.

**Stats:** 13 commits (2026-12-09 to 2026-12-10), git range 4dfe2b1 (`docs: start milestone v1.6`) to the close commit; 37 non-planning files changed, +2872/-93 lines.

**Known gaps / tech debt accepted at close (see milestones/v1.6-MILESTONE-AUDIT.md, status tech_debt, no blockers):**

- CELL-03 partial: the worker still builds the CPU mesh and the CPU draws first
- CELL-04 partial: no decode consumer (pack stores no quantised payload, dataset height read is a CPU cross-tile bicubic); reason in ADR-0049
- No end-to-end win; all `--gpu-gen` paths default none (ADR-0050)
- Colour at vertex rate only; desert, ice, airless, hex and `--debug-cells` stay CPU cells
- Worker CPU time derived from process CPU time; handover suites run on the null backend (CPU data)
- No VALIDATION.md or code review for 33-35; WARP skips detail parity; hardware parity evidence is local
- Carry-overs: GRAPH-02, PROF-01, AO-01, VOL-02, sky-view table, hex kernels, backlog 999.34, 999.35, new 999.36

Known deferred items at close: 22 (see STATE.md Deferred Items).

**Archives:** [v1.6-ROADMAP.md](milestones/v1.6-ROADMAP.md), [v1.6-REQUIREMENTS.md](milestones/v1.6-REQUIREMENTS.md), [v1.6-MILESTONE-AUDIT.md](milestones/v1.6-MILESTONE-AUDIT.md)

---

## v1.5 GPU generation and streaming (Shipped: 2026-12-08)

**Delivered:** The renderer and planetary extension can decode, hold, detail and colour terrain tiles on the GPU through budgeted, non-blocking, parity-tested compute paths with a CPU fallback, and the hitch and latency effect is measured. Every GPU path stays off by default because the measurements show no end-to-end win.

**Phases completed:** 4 phases (29-32), 20 plans (5, 5, 5, 5), 28/30 requirements satisfied and 2 partial (TER-03, COL-04)

**Key accomplishments:**

1. A versioned GPU-decodable quantised tile payload beside the existing codec, a generic decode kernel with a CPU twin, and a slot residency store (byte budget, LRU, upload cap, spans several arrays), all without planet types (ADR-0044).
2. Generator v3 detail layers and height-derived normals in a WGSL kernel (camera-relative f32), parity table on WARP and Intel Arc B580, CPU heights, collision and goldens untouched; kernel 0.036 ms per tile but 1.2x to 1.5x end to end at batch 32, so default off (ADR-0045).
3. Colour synthesis from one shared rule table read by the CPU twin and WGSL, per-adapter storage format choice with a buffer fallback, and a generic tile-array API usable by the conventional scene (ADR-0046).
4. Budgeted non-blocking streaming: a promotion queue polled each frame, tiles drawn from the CPU until the GPU result is ready, a no-wait guard test, lost-device fallback, per-kernel timings in the overlay and CSV, and `--gpu-gen`, `--gpu-batch`, `--gpu-upload-kb` flags (ADR-0047).
5. Hitch and latency harness (CPU only, GPU detail, detail plus colour, cold and warm): no hitches in any mode, zero blocking waits, peak resident 8.85 MB of 64 MiB; one parity table lists every kernel, tolerance and adapter.
6. Engine core boundary held (`check-deps` OK); `ARC_GPU_CAPS=none` flies the scripted descent against the all-CPU goldens.

**Stats:** 26 commits (2026-12-06 to 2026-12-07), git range 2d9d3c1 (`docs: start milestone v1.5`) to 535fcc4; 80 non-planning files changed, +12853/-38 lines.

**Known gaps / tech debt accepted at close (see milestones/v1.5-MILESTONE-AUDIT.md, status tech_debt, no blockers):**

- TER-03 partial: morph targets and uv are not produced by the GPU, so the CPU mesh build is not removed
- COL-04 partial: colour tiles viewed (60 PNGs) but not sampled by the draw path and no mesh-level pair comparison
- No end-to-end speedup: GPU rows show equal or slightly higher render-thread work and 2 to 5 frames of latency; all `--gpu-gen` paths default none
- The decode kernel and quantised payload have no consumer in the cell path; the payload is larger than the LZ4 codec (132 KB vs 86 KB)
- Hex topology has no GPU kernel (the flag prints a notice)
- WARP skips detail parity; GPU tests skip on CI software and paravirtual adapters, so only the local hardware GPU records a parity pass
- Phase 30 has no VERIFICATION.md; no VALIDATION.md or code review for 29-32; SUMMARY files have no requirements-completed frontmatter
- appearance_handover and appearance_series not run in this milestone's gates
- Carry-overs: GRAPH-02, AO-01, VOL-02, sky-view table, backlog 999.34; new backlog 999.35

Known deferred items at close: 22 (see STATE.md Deferred Items).

**Archives:** [v1.5-ROADMAP.md](milestones/v1.5-ROADMAP.md), [v1.5-REQUIREMENTS.md](milestones/v1.5-REQUIREMENTS.md), [v1.5-MILESTONE-AUDIT.md](milestones/v1.5-MILESTONE-AUDIT.md)

---

## v1.4 Lighting and atmosphere (Shipped: 2026-12-06)

**Delivered:** The general renderer now has a lighting and image-quality baseline (directional, point and spot lights, cascaded, contact and local shadows, clustered lights, ambient occlusion, baked probe ambient, TAA with temporal upscaling, order-independent transparency, tone-map, grade and auto-exposure) and a generic atmosphere interface with compute-built scattering tables, aerial perspective and froxel volumetric fog, with planet atmosphere parameters supplied from the planetary extension only.

**Phases completed:** 4 phases (25-28), 23 plans (6, 6, 6, 5), 32/34 requirements satisfied and 2 partial (AO-01, VOL-02)

**Key accomplishments:**

1. Light model and cascaded shadows: lights declared in the scene and carried through extraction without GPU types, a depth-only cascade pass with PCF and bias, contact shadows, and the planetary extension feeding sun and shadow ranges (ADR-0037).
2. Clustered lights in compute with a CPU twin and a loop fallback (1000 lights), shadowed local lights from a depth-array atlas, GTAO with denoise, and a baked L1 irradiance probe volume replacing the constant ambient (ADR-0038, ADR-0039).
3. Image quality: Halton-jittered TAA with motion vectors and history rejection, a temporal upscaler (render scale 0.5 to 1.0), weighted blended OIT, tone-map operator set, 3D LUT grade, vignette and histogram auto-exposure (ADR-0040, ADR-0041).
4. Generic atmosphere description in `engine-render` with compute-built transmittance, multi-scattering and sky-view tables checked against CPU references, aerial perspective with a time-of-day sun, and per-archetype planet parameters (ADR-0042).
5. Froxel volumetric fog (inject, light with cascade shadows and clustered lights, integrate, temporal reprojection) with a reviewed light-shaft image; cloud-layer decision recorded (ADR-0043).
6. Engine core boundary held (`check-deps` OK); every new pass is a graph pass with a flag and GPU timing, off by default, with a CPU reference or fallback.

**Stats:** 33 commits (2026-12-06, one day), git range 6b49844 (`docs: start milestone v1.4`) to 62eb19b; 113 non-planning files changed, +16984/-108 lines.

**Known gaps / tech debt accepted at close (see milestones/v1.4-MILESTONE-AUDIT.md, status tech_debt, no blockers):**

- AO-01 partial: AO multiplies the finished lit colour after the lit passes; the lit shader does not read it and there is no depth pre-pass (ADR-0038)
- VOL-02 partial: fog over an atmosphere sky holds only by pass order; the two were never rendered together
- The sky-view table is built and tested but nothing consumes it
- SHAD-02 uses deterministic sweeps, not proptest; SHAD-04 was tested only up to an 80 m by 200 m wall
- Only the sun casts shadows in the base path; local shadows are capped at 4 lights and 24 tiles
- Probe GI holds sky visibility only; the planetary app uses neither AO, probes nor fog
- The new HDR and compute GPU tests skip on CI software and paravirtual adapters, so only the local hardware GPU exercises them; WARP crashes compiling the colour-morph lit pipeline (pre-existing)
- The instancing_gpu pacing fix is time-based (30 ms per frame) and the macOS paravirtual skip may hide a real issue (undetermined)
- TAA and the upscaler were judged on synthetic edges only; OIT covers lit textured meshes only; fog needs HDR and compute, has no local-light shadows and no planet clouds
- No *-VALIDATION.md (Nyquist) and no code review for phases 25-28; SUMMARY files have no frontmatter, so no requirements-completed
- Carry-overs: GRAPH-02 and PROF-01 (v1.3), backlog 999.34 (per-archetype crater layouts), v1.2 items

Known deferred items at close: 22 (see STATE.md Deferred Items).

**Archives:** [v1.4-ROADMAP.md](milestones/v1.4-ROADMAP.md), [v1.4-REQUIREMENTS.md](milestones/v1.4-REQUIREMENTS.md), [v1.4-MILESTONE-AUDIT.md](milestones/v1.4-MILESTONE-AUDIT.md)

---

## v1.3 Renderer foundations (Shipped: 2026-12-06)

**Delivered:** The renderer now schedules the whole frame through a declared render graph, negotiates optional GPU capabilities in one place with CPU fallbacks and timing per pass, and can draw 100k instances of a mesh in one GPU-culled indirect draw, all in the generic render crates with no planetary dependency.

**Phases completed:** 3 phases (22-24), 15 plans, 17/19 requirements satisfied and 2 partial (GRAPH-02, PROF-01)

**Key accomplishments:**

1. Render graph carries the real frame: 13 declared passes (HDR post, atmosphere, bloom, composite, cull, ray tracing, denoise) with resource lifetimes, per-pass flags, pass culling and GPU time per pass name; image goldens bit-identical through every migration (ADR-0034).
2. Capability negotiation in one place with fallbacks and an overlay readout; a compute-pass framework (kernel cache, buffer pool, indirect dispatch) with the Phase 16 cull ported onto it (ADR-0035).
3. CPU/GPU parity harness on the software adapter (0 of 3000 outside tolerance) and a timestamp profiler with CPU-timer fallback.
4. GPU-driven rendering: instancing, GPU frustum/distance cull into indirect draws, optional multi-draw (benchmarked, left off), HZB two-phase occlusion (off by default); 100k instances in one draw call, GPU and CPU images identical (ADR-0036).
5. Engine core boundary held (`check-deps` OK for 22 packages); every GPU path off by default with a CPU fallback.

**Stats:** 19 commits (2026-12-05 to 2026-12-06), git range 6955212 (`test(22-01)`) to f8e5deb; 55 non-planning files changed, +6807/-768 lines.

**Known gaps / tech debt accepted at close (see milestones/v1.3-MILESTONE-AUDIT.md, status tech_debt, no blockers):**

- GRAPH-02 partial: transient texture pooling realised only for glare and bloom
- PROF-01 partial: RT, denoise and BLAS-morph dispatches timed only inside their graph pass
- Phase 22 goldens are exact hashes from one machine (Intel Arc B580) and may differ on other hardware
- basic_scene instancing flags run only headless (null backend), not in a real window
- No test for a device without vertex-stage storage buffers; 6.4 MB per-frame instance upload at 100k
- No *-VALIDATION.md (Nyquist) and no code review for phases 22-24; SUMMARY files lack requirements-completed frontmatter
- Backlog 999.34 (per-archetype crater layouts) open; v1.2 carry-overs unchanged

Known deferred items at close: 22 (see STATE.md Deferred Items).

**Archives:** [v1.3-ROADMAP.md](milestones/v1.3-ROADMAP.md), [v1.3-REQUIREMENTS.md](milestones/v1.3-REQUIREMENTS.md), [v1.3-MILESTONE-AUDIT.md](milestones/v1.3-MILESTONE-AUDIT.md)

---

## v1.2 Planet Generator (Shipped: 2026-12-06)

**Delivered:** `planetary_flight --planet-seed <n> [--archetype <name>]` now builds a planet deterministically from a seed as rocky airless, desert or ice, on the Earth terrain, atmosphere and lighting pipeline with new palettes, a crater layer and an ice ridge layer, all in the planetary extension.

**Phases completed:** 4 phases (18-21), 18 plans, 11/11 requirements (GEN-01..04, DOC-01, CLI-01..02, ARCH-01..04)

**Key accomplishments:**

1. Seeded `PlanetProfile::from_seed` with independent parameter streams, a weighted archetype table and golden tests (ADR-0033).
2. `--planet-seed` / `--archetype` flags with conflict errors; airless worlds switch atmosphere and clouds off; offscreen review routine.
3. Rocky airless archetype with a crater layer; desert archetype with a thin dusty atmosphere, basins and craters.
4. Ice archetype: ice palette, generic light specular, ridge-line layer, few craters.
5. Engine core boundary held (`check-deps` OK for 22 packages); one small deviation: `DirectionalLight.specular` (default 0) in `crates/` for ice.

**Stats:** 50 commits (2026-12-05, about 1 day), git range e9801be (`feat(18-01)`) to dc9ce76.

**Known gaps / tech debt accepted at close (see milestones/v1.2-MILESTONE-AUDIT.md, status tech_debt, no blockers):**

- Phase 18 VERIFICATION human_needed: profile goldens (GEN-02) run on Windows x86_64 only; Linux and macOS hosted CI run pending (ADR-0008 policy)
- Image goldens are per-machine hardware-adapter output (WARP crashes on the planetary pipeline); the CPU hash golden is the portable guard
- Visual notes: seed 2 steep-wall tone step; desert basin floors grey-beige under haze and faint orbit limb glow; ice near-surface pose is usually a plain and ridges read as colour bands from orbit
- Ice not implemented: frozen-sea polygons, subsurface leads, plumes, thin-atmosphere variant
- No *-VALIDATION.md for phases 18-21 (Nyquist missing); only phase 18 has a code review artifact

Known deferred items at close: 18 (see STATE.md Deferred Items).

**Archives:** [v1.2-ROADMAP.md](milestones/v1.2-ROADMAP.md), [v1.2-REQUIREMENTS.md](milestones/v1.2-REQUIREMENTS.md), [v1.2-MILESTONE-AUDIT.md](milestones/v1.2-MILESTONE-AUDIT.md)

---

## v1.1 Visual Fidelity & Flight (Shipped: 2026-12-05)

**Delivered:** The planetary reference app now flies a dataset-backed real Earth (GEBCO heights, Blue Marble colour, water classes) in free 6DOF flight, with relief normals, smoother LOD handover, a physical atmosphere with HDR post, and an opt-in GPU ray-tracing path.

**Phases completed:** 8 phases (9-16), 65 plans

**Key accomplishments:**

1. Free-flight 6DOF camera, overlay accuracy and CI/image-diff hygiene (phases 9-10).
2. Generator v3 terrain relief with height-derived normals and bounded generation cost (phase 11); LOD detail transition without blur-then-sharpen pops (phase 12).
3. Real Earth (phase 14, ADR-0021 accepted 2026-12-05): deterministic bake to a level-6 tile pyramid (about 460 m), sparse pack keeping land below sea level, tile-cache telemetry, hypsometric/ice/descent gates, licences recorded.
4. Photographic orbit look (phase 15): HDR target, tone mapping, bloom, Rayleigh/Mie atmosphere LUTs, ocean Fresnel and glint, clouds.
5. GPU offload (phase 16): capability-negotiated compute, GPU culling and opt-in ray-traced shadows/AO/reflections with a denoiser.

**Known gaps accepted at close (see v1.1-MILESTONE-AUDIT.md, status gaps_found, user chose to proceed):**

- No VERIFICATION.md for phases 12, 13, 14; DATA-04..09 left unchecked in REQUIREMENTS.md although evidence exists (14-VALIDATION.md, summaries, accepted ADR).
- Phase 16 gaps_found: shoreline/reflection dashes unresolved. (The xtask docs test and `denoise_gpu` ghost test failures listed at audit time were fixed by 2026-12-05 quick tasks and pass.)
- Phases 11 and 15 human_needed (visual follow-ups). Antarctica rock-colour patches accepted.
- Known deferred items at close: 21 (see STATE.md Deferred Items).

---

## v1.0 Engine Prototype (Shipped: 2026-11-27)

**Delivered:** A modular Rust 3D engine with an enforced core/extension boundary, validated by a conventional reference app and a planetary-scale reference app that flies from orbit to surface on a streamed, deterministic hex-grid planet.

**Phases completed:** 9 phases (1-8 plus inserted 7.1), 90 plans, 45/45 requirements

**Stats:**

- 368 commits, 573 files changed, 93,929 insertions (git range 4c2db39 `docs: initialize project` to 1e6375e)
- About 55,300 lines of Rust across 245 `.rs` files
- Timeline: 3 days (2026-11-25 to 2026-11-27)

**Key accomplishments:**

1. Workspace and guardrails first: pinned Rust 1.99 toolchain (MSRV 1.95, edition 2024), tiered crates, and automated boundary enforcement (`xtask check-deps`, `check-canary`, cargo-deny, hosted CI on Linux, Windows and macOS) with negative fixtures.
2. Engine foundation and render slice: lifecycle, modules, priority job scheduler with cancellation, diagnostics, opaque `WorldPos` with origin rebasing, an engine-owned render boundary (wgpu and null backends), camera-relative extraction proven at 6.4e6 m, and an SDK facade.
3. World, spatial and assets plus a canary: generational entities, pluggable spatial index (hash grid default), typed asset handles with a residency state machine, and a conventional lit/glTF app built on the SDK alone with all planetary crates absent.
4. Generic streaming and deterministic procedural generation: prioritised, cancellable, budgeted streaming with coarse-ancestor fallback, and exact-arithmetic seeded generator layers with golden hashes identical across thread counts and OSes.
5. Planetary extension and descent performance: crack-free streamed terrain LOD from orbit to surface; Phase 7.1 added an H3-inspired aperture-4 hex topology behind a `Topology` trait, measured descent telemetry, geomorphing and a fixed crash/stutter at real parameters.
6. Hardening: egui debug overlay (F3), limb-ring atmosphere (ADR-0019), software-adapter image-diff and criterion benches in CI, architecture/assumptions/limitations docs, and ADRs 0017-0019 closing the open technical decisions.

**Known gaps / tech debt accepted at close (see v1.0-MILESTONE-AUDIT.md, status tech_debt):**

- Open review items IN-01 (hard-coded CI toolchain), IN-02 (overlay ignores format/scale changes), IN-03 (image-diff tolerance)
- 03-VALIDATION.md draft; Nyquist validation partial for phases 01-05
- No macOS image goldens; bench CI job non-blocking
- Caveats C1, C3, C4 on the 07.1 flight/benchmark evidence
- Post-Phase-8 visual feedback todo still pending (LOD detail pop, flat terrain, flight DOF)

Known deferred items at close: 1 (the visual feedback todo, kept in `.planning/todos/pending/`).

**Archives:** [v1.0-ROADMAP.md](milestones/v1.0-ROADMAP.md), [v1.0-REQUIREMENTS.md](milestones/v1.0-REQUIREMENTS.md), [v1.0-MILESTONE-AUDIT.md](v1.0-MILESTONE-AUDIT.md)

---

## v1.37 Frame budget and anti-tiling (shipped 2026-12-24)

Phases 178 to 180, ADR-0150. Village tour on the Arc B580 at 1080p: 37.7 to 65.2 fps sustained (cached far cascades and light tiles, exact shader early-outs, parallel instance extraction), hex anti-tiling with CPU twin and parity row; planets byte-identical. Not locked at 60 (10 per cent of frames over 16.7 ms GPU); building geometry detail not attempted.

## v1.38 Building relief and contact light (shipped 2026-12-24)

Phases 181 to 183, ADR-0151. Roof courses, fascia and bargeboards, stepped window surrounds, village ambient occlusion on by default (`--ao`), a cheaper AO denoise (0.46 to 0.10 ms, identical results), a warm sunlit ground in the environment. Tour on the B580 at 1080p: 65 to about 61 fps. Planets byte-identical. Bevelled corners, deeper reveals, a spatial bounce and silhouette variety not done.

## v1.39 Bay windows, hips, bulging walls and bounce light (shipped 2026-12-25)

Phases 184 to 186, ADR-0152. Canted timber bays on corbels, hipped dormers, hipped and half-hipped village roofs (48 of 65 houses differ in silhouette), walls that pillow by up to 20 cm with turned normals; a baked bounce-light probe volume (`bake_bounce_volume`, additive `ProbeSettings::fade`, shader mode 2, CPU twin and GPU parity test, `village --bounce`). Tour on the B580 at 1080p: 69.9 and 68.5 fps (v1.38 tree) against 69.2 and 65.5, same session. Planets byte-identical. The bounce is a few levels; Zwerchhaus, a second bounce and a rebake for a moving sun not done.

## v1.40 Frame time, staggered cascades and the Zwerchhaus (shipped 2026-12-26)

Phases 187 to 189, ADR-0153. Measured the village frame by frame: the bake is 60 ms of a 21 s start-up, the slow frames are far shadow cascades redrawing together; far cascades are staggered, the instance matrices are written straight into staging memory (`cpu instances` 3.5 to 2.8 ms); the bench report prints the set-up phases and the CSV the CPU phases. 720p tour 80.8 to 84.4 fps, frames over 16.7 ms 60 to 34 of 3000; 1080p 57.5 and 59.0 fps against 54.7 and 58.6 to 58.9 (inside the spread). The mill takes the town kit; a Zwerchhaus on 3 houses. Planets byte-identical. Not done: a shadow level of detail for instance casters, the first-frame pipeline stall, start-up time, a second bounce.

## v1.41 Start-up, first frame, grass levels and shadow level of detail (shipped 2026-12-26)

Phases 190 to 192, ADR-0154. Start-up 21 s to about 8 s (the layout was rebuilt for every meadow query; mip chains, wall bakes and photograph decode now threaded; same bytes). `App::warm_up_frames` builds the pipelines before the first shown frame (first windowed frames 97.5 and 69.9 ms against 155 to 190 ms). Per-bucket shadow proxies (`InstanceBatch::shadow_lods`, `ShadowSettings::lod_angle`, CPU twin `shadow_lod_choice`, `--no-shadow-lod`) and three-level grass tufts. 1080p tour, same session: shadow-cascade row 3.14 to 2.25 ms average and 8.8 to 4.1 ms p95; sustained fps 58.2 to 60.9 (v1.40 binary) against 58.4 to 63.3, ranges overlap; 720p unchanged (84.3 to 85.6). Planets byte-identical. Not done: aerial main-pass instance draw (not triangle-bound), the remaining 70 to 100 ms first real frames, a proof-based bound for the shadow tolerance (chosen by looking).

## v1.42 Reference sheets: metallic x roughness matrix and procedural materials (shipped 2026-12-27)

Phases 193 to 195, ADR-0155. `material_lab --sheet matrix` (11 x 6 beige spheres, roughness 1.0 to 0.0, metallic 1.0 to 0.0, warm key, cool fill, black) and `--sheet all` (99 materials from the engine's own generators, 19 new: cloth, leather, bare, brushed, hammered and rusted metal, snow, ice, mud, sand, moss, turf, thatch, tile, brick, concrete, parquet, carved stone, painted wood, dirt path), CPU and GPU within 1 level. Looking at the first matrix and a white-furnace test found five BRDF errors in the lab: partial metals lost energy under a single blended lobe, a geometry term that took half the light of smooth metals towards the limb, no multiple scattering, a 14 percent low ambient albedo, and ambient diffuse added on top of specular; all fixed in the CPU twin and WGSL (`lab_dfg` fit, Kulla-Conty factor). Lab anti-tiling (`--anti-tile`, hex tiling shared with the engine). Planets byte-identical (3150 of 3150). Not done: multiple scattering in the engine's lit shader; bark, moss and leaves remain weak.

## v1.43 The lit shader's lobes (shipped 2026-12-27)

Phases 196 to 198, ADR-0156. The engine's lit shader (`main_pbr`) and its CPU twin `engine_render::pbr` got the lab's energy fixes of ADR-0155 together: a partial metal is a mix of a dielectric and a metal lobe, each with a Kulla-Conty multiple-scattering factor, the fitted albedo (`engine_sdk::dfg`, moved from the lab) gives the ambient specular term, and the diffuse part is weighted by what the specular lobes took. New GPU test `pbr_matrix_gpu` (the 11 x 6 metallic x roughness matrix on spheres through a perspective camera, 3 075 741 channels within 0.95 levels of the twin on the Arc B580, inside the 3-level bound on WARP; furnace on CPU and GPU) and a numerical directional-albedo test (white metal 0.986 to 1.008). Found on the way: shadowed local lights shadowed only their Lambert sum, not their specular and coat terms; `slot_term` fixed, with a test. Engine matrix `docs/images/material-sheet-matrix-engine.png`. Village at 1080p on the B580, same session: 59.1 to 61.1 fps against 61.8 to 62.4 (about 0.6 ms a frame); every village picture a few per cent darker (mean -2 to -8 levels); planets byte-identical (3150 of 3150); one golden regenerated (`scripted-demos` `sheet.png`, the physics swatch sheet). Full workspace tests EXIT=0 (2311 passed). Not done: a diffuse weight that conserves energy for smooth dielectrics at grazing views (sum up to 1.30), a furnace with IBL, the `pbr_gpu` quad faces away from its viewer.

## v1.44 Close-up quality control, plaster detail, plants, stones and a loading screen (shipped 2026-12-27)

Phases 199 to 206, ADR-0157. Close-up set, banding detector and walking frame-time test with a rule and a skill; the plaster colour bands traced to per-triangle texture phase and fixed; a close-range detail layer for plaster (CPU twin, parity); chamfered single stones; leaf-card plants and petal blooms; `casts_shadow` per material; a loading screen in engine-sdk (opt-in, worker thread, sliced setup, cancel on close). B580 1080p tour 57.9 fps against 59.7 (v1.43), floor 55 met; planets 3150 of 3150 identical. Not resolved: the 236 ms windowed hitch, per-frame instance upload, occlusion pop-in, 3 s materials slice.
