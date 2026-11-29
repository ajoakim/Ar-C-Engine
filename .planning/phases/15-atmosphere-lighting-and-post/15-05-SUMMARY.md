---
phase: 15-atmosphere-lighting-and-post
plan: 05
status: complete
---

# 15-05 Summary: photographic polish

## What was built

- Cloud cover map v2 (4096x2048 RGBA8 on the GPU: cover, convective index, cirrus) with climatology, vortices (a ring of seven extratropical lows per hemisphere and a few tropical cyclones, rotation angle falling off with distance), stretched noise for fronts and cumulus streets, a low-frequency existence gate for clumping, closed-cell stratocumulus decks; Schneider-style erosion in the march; a cirrus slab at 9.5 km; powder term; one sun probe; night-side floor. ADR-0025.
- Half-resolution cloud pass (`post-clouds`) rendered into bloom level 0, upsampled in the sky pass; timestamps `PostTimings::clouds_ms`.
- Auto exposure (`AutoExposure`, `PostSettings::auto_exposure`, `--no-auto-exposure`): 16x16 weighted log-luminance, key 0.14, clamp -1..+4 EV, 15 percent per frame; default on in the app only.
- Dunes rewritten (integer lattice wave vectors, tangential direction, sinuous warp, fade at the pattern pole): no concentric rings.
- Far relief (roughness class in the g-buffer, normal tilt and albedo shade from noise, 2 to 20 km), shelf water turquoise from the baked depth ramp, darker open ocean, large-scale ocean tint, glint core lobe, salmon desert, night floor.
- Orbit refinement (`AppSettings::orbit_detail`, `--no-orbit-detail`, `TerrainSystem::set_tau_px`): the screen-space error threshold falls smoothly to 0.35 of its value between 500 and 3000 km on dataset planets. This is what removes the hexagon coasts and the blur of land colour at orbit (97 to 433 drawn cells on the disc at 9000 km).
- Harness: ten new poses (mid-latitude weather, Himalaya, Andes, Alps, Greenland, reef, Red Sea, two 3 km Sahara poses).

## Verification

- Unit: `AutoExposure` clamp, monotone, never overshoots; `orbit_tau_scale` bounded, monotone, 1 below 500 km.
- GPU (hardware adapter): cloud map deterministic, in range, seamless, equator wetter than subtropics, mean cover 0.22, low and mid cover 0.57, block-average std 0.19 (clumped); auto exposure brightens a dim scene within its clamp and leaves space black; all earlier atmosphere and post tests; the cloud render and cost test.
- Cost (Intel Arc B580, 1920x1080, timestamps, median of 15 frames after 20 warm-up frames), medium: planet filling the frame sky 0.35 ms plus cloud pass 0.26 ms (cloud cost +0.3 ms; low +0.16, high +0.54); 400 km straight down (all detail octaves) +1.6 ms; 400 km at the limb +0.3 ms. The 15-04 figure of +3.5 ms was a shorter warm-up on the full-resolution pass, so the ratio is not like for like.
- Gates: fmt, clippy -D warnings, `cargo test -p xtask --locked`, `cargo deny check`, check-deps, check-canary, mesh ratio (PASS: 0.894, 0.851, 1.125, 1.116 against 1.5), strict descent `--budget-ms 8` hex and cube, procedural and dataset: all four PASS (dataset hex p95 4.3 ms in the worst band).

## Honest comparison with the photographs (sheets: scratchpad `orbit15c`)

Better than 15-04, clearly: clouds have structure at several scales (vortices, bands, cumulus fields, thin cirrus, stratocumulus deck), translucent edges, patches of clear sea; coasts at orbit are smooth; the sea has turquoise shelves (Bahamas, Great Barrier Reef, Red Sea) and a deeper blue; the desert is salmon; Himalaya, Andes and Greenland show snow lines and some relief; dark views are no longer black (auto exposure); no rings in the Sahara.

Still fake, plainly:
- The full disc has one large, flat, over-white equatorial cloud mass over the Atlantic; the photograph's equatorial band is broken into streets and puffs with blue showing through everywhere. Cloud tops are matte white with hard-ish outlines at disc scale (about 12 km per pixel), no internal shading and no cloud shadows visible on the sea from orbit.
- Mid-latitude views (Alps, Greenland poses) are near-overcast grey sheets; the vortices show well in the map and in the 3000 km view but are small on the disc.
- Land colour is a blurry 500 m base map: no crisp coastline texture, no rivers or forest texture from orbit, no cast mountain shadows; relief is a normal tilt from noise, restrained.
- The ocean has no sun-glitter gradient across the disc and little large-scale texture; the glint is a soft pad with a core, not the streaked sparkle of the photographs. The pale rim of the shelf shows as a thin bright outline in some views.
- The terminator pose (`iss_med_terminator`) is pink-violet with a heavy Rayleigh haze rather than the photograph's orange-brown land and dark navy sea; the limb band is right in colour but too thick at 400 km.
- Night side: lit by a floor and cloud ambient only, no city lights (no licence-verified dataset), no moon.
- Cirrus fibres from the map are streaky at grazing angles (the 100 km pose) but plausible; the cirrus is one slab.

## Not done / decisions

- Real cloud composite and night lights: not shipped. The NASA pages read say NASA content is generally not subject to US copyright and asks for acknowledgement (media usage guidelines), but the Visible Earth and Black Marble pages themselves redirected or returned 404, so their terms were not read: unverified, not a verdict. `--cloud-map` remains the hook.
- Temporal accumulation of the cloud pass was not needed (half resolution met the target); no ghosting at limb or terrain silhouettes was seen in the sheets.
- Orbit refinement changes the cut at orbit only for dataset planets and keeps all gates; it costs about 4 times the cells at 9000 km (433 against 97), and the harness needs 2 to 3 times the frames to settle there.

## Fly command

`cargo run --release -p planetary-app --example planetary_flight -- --dataset target/earth/gebco-l6s --target 20,10 --sun subsolar:10,-5` (flags: `--no-clouds`, `--cloud-quality <low|medium|high>`, `--no-auto-exposure`, `--no-orbit-detail`, `--exposure <ev>`)

## Review sheets

C:\Users\Arpa\AppData\Local\Temp\claude\C--development-Ar-c-engine\6313538b-fdb3-47ea-acfa-fa8e7e203d5d\scratchpad\orbit15c\sheet_discs_limbs.png , sheet_refs.png and sheet_land_ground.png in the same folder; each pose as its own PNG there too.
