# Planet catalog: archetypes generated from a seed

Working list for backlog Phase 999.1 (planet generator from seed). Everything below is derived
deterministically from one `u64` seed plus an optional archetype override, lives in the planetary
extension only, and builds on generator v3 and the existing atmosphere, cloud and water passes.

## How a planet is chosen

`PlanetProfile::from_seed(seed, archetype: Option<Archetype>)`: the seed picks the archetype (when not
forced), then every parameter below from independent seeded streams (the same layer-seed scheme the
terrain uses), so changing one parameter never reshuffles the others.

Common parameters for every planet:

| Parameter | Range | Drives |
|---|---|---|
| radius | 0.3 to 12 Earth radii (rocky 0.3 to 2, giants 4 to 12) | scale, horizon distance |
| mass / surface gravity | from radius and bulk density of the archetype | camera clearance, atmosphere scale height |
| rotation period and axial tilt | hours; 0 to 40 degrees | day length, polar caps, seasons later |
| star: colour temperature and distance | 3000 to 9000 K | sun colour and irradiance, climate band |
| atmosphere | none, thin, standard, thick | sky, haze, limb, clouds |
| rings | none, faint, banded, bright | see Rings |
| moons | 0 to 3 | later, reuse the moon pass |

## Archetypes

### Solid worlds (use the terrain generator)

| # | Archetype | Surface | Atmosphere | Water | Notes |
|---|---|---|---|---|---|
| 1 | Earth-like | v3 continents, 30% land, ranges | standard, blue sky, clouds | oceans at 0 m | the current default |
| 2 | Ocean / water world | almost no land, islands and shelf | thick, many clouds | global, no or few peaks | needs depth tint without land; wave detail |
| 3 | Desert / Mars-like | dry basins, craters, one huge volcano, dust | thin, butterscotch sky | none (optional dry seabeds) | iron-oxide palette; red-brown haze, blue sunsets. **Implemented in Phase 20** (see below) |
| 4 | Rocky airless (Moon, Mercury) | heavy cratering, maria, no weathering | none, black sky, stars | none | sharp terminator, no haze; needs crater layer |
| 5 | Ice world (Europa-like) | cracked ice plains, ridges, few craters | none or thin | frozen sea, optional subsurface leads | specular ice; crack network layer. **Implemented in Phase 21** (see below) |
| 6 | Snowball | global ice and snow, thin equatorial open water or bare rock | standard or thin | frozen | albedo high, cold palette, glare |
| 7 | Hot / lava | dark basalt, glowing cracks, molten seas | thick, orange, ash clouds | lava instead of water | emissive night side; lava as the water class |
| 8 | Tundra / cold temperate | Earth-like with ice caps to mid latitudes | standard | partly frozen | variation of 1 by the climate band |
| 9 | Jungle / hothouse | little ice, big water share, dense cover | thick, humid | oceans | variation of 1 |
| 10 | Volcanic moon (Io-like) | yellow sulphur plains, calderas | very thin | none | colour palette plus caldera layer |
| 11 | Dwarf / asteroid-like | irregular or low-gravity sphere, craters | none | none | needs a non-spherical base or heavy noise |

### Implemented: desert (Phase 20)

- Shipped: `Surface::Desert` (`TerrainParams::desert`): seeded dry-basin layer with flat floors (`planetary-core/src/basins.rs`), craters at `crater_scale` 0.35 with a flat-floor depth cap, palette `planet-palette-desert` (basalt, iron-oxide, tan; column from height around the plains plus a smooth basin-darkening field), thin butterscotch atmosphere derived from the profile colour (Rayleigh from the colour, low dust Mie, blue absorbed), clouds forced off, no water.
- Not implemented: the huge volcano, dust storms and optional dry seabeds.

### Implemented: ice (Phase 21)

- Shipped: `Surface::Ice` (`TerrainParams::ice`): very low relief, a seeded ridge-line layer (`planetary-core/src/lineae.rs`: ten gently bent great-circle double ridges with a central trough and smooth fade at both ends, crests up to 3500 m x radius/Earth), only the two largest crater size classes at `crater_scale` 0.12 with a 1500 m flat-floor cap, palette `planet-palette-ice` (white-blue to brown-red; the column comes from a smooth stain field around the ridge lines, seeded mottling and a gentle height term), no atmosphere (airless forcing from the profile), +0.9 EV exposure and a generic Blinn-Phong specular (`DirectionalLight::specular`, strength 0.9, default 0 elsewhere).
- Deviation: the specular touches `crates/` (a light parameter and one shader branch, off by default) because the only existing glint code sits behind the atmosphere composite, which airless worlds do not use.
- Not implemented: frozen-sea polygons, subsurface leads, cryovolcanic plumes, a crack network beyond the ridge lines, a thin-atmosphere ice variant.

### Gas and ice giants (no solid terrain)

| # | Archetype | Look | Virtual surface | Notes |
|---|---|---|---|---|
| 12 | Jupiter-like gas giant | latitude bands, storms, vortices | pressure clamp at about 1 to 10 bar depth | banded shell, flow-warped noise |
| 13 | Saturn-like | pale bands, strong rings | as above | rings default on |
| 14 | Ice giant (Neptune, Uranus) | blue-cyan, faint bands, bright cirrus | as above | methane absorption tint |
| 15 | Hot Jupiter | dark or glowing day side, no clouds on the hot side | as above | night/day contrast, thermal emission |
| 16 | Brown dwarf / failed star | dark red-magenta, bands, faint glow | as above | emissive |

For gas giants the camera stops at the virtual surface (a soft clamp, like the existing surface
clearance). Depth comes from the profile (mass, radius, composition), shown in the overlay.

## Rings

Ring presence is independent of the archetype but weighted by it (giants likely, rocky worlds rare).

| Option | Description |
|---|---|
| None | default for rocky and airless worlds |
| Faint dust ring | thin, dark, one band; seen mostly edge-on |
| Single bright band | Saturn A-ring style, one gap |
| Banded | several bands with gaps (Cassini-like), optional shepherd moon gap |
| Eccentric or tilted | ring plane offset from the equator, rare |

Parameters: inner and outer radius (in planet radii), thickness, opacity profile (a 1D seeded
profile), colour from composition (ice white, rock brown, dust grey), shadow cast on the planet and
planet shadow on the ring. The app already has `ring_inner_radius`; the shadow passes are new.

## Seed behaviour

- Same seed, same planet on every platform (all parameters from integer hashes, as the terrain).
- A planet is a small `PlanetProfile` value that serialises to RON; a `--planet-seed <n>` and
  `--archetype <name>` flag select it, and `--planet <file.ron>` loads a hand-edited profile.
- Archetype weights for a free seed: Earth-like 15, ocean 8, desert 14, airless rocky 14, ice 8,
  snowball 6, lava 6, tundra 6, hothouse 5, volcanic moon 3, dwarf 3, giants 12 total.

## Build order (suggested)

1. `PlanetProfile` and seed derivation, plus the archetype table, with golden tests on the
   derived numbers (no rendering).
2. Solid archetypes 1, 3, 4, 6, 2 first: they reuse v3 with different params, palettes, water
   share and atmosphere settings (the cheapest wins).
3. Crater layer (needed by 3, 4, 5, 10, 11) and ice-crack layer (5).
4. Lava as a water class with emission (7).
5. Rings: geometry, opacity profile, shadows.
6. Gas giants: banded atmosphere shell, flow-warped storms, virtual-surface clamp (12 to 16).
7. Moons and multi-star systems stay with the multi-scale phase (999.2).

## Stars and a flyable solar system

A system is a seeded `StarSystem` value: one to three stars, then planets, moons, belts, all on
Keplerian orbits, so you can fly from one world to the next and watch them move.

### Stars

| Class | Colour | Temperature | Luminosity | Notes |
|---|---|---|---|---|
| Red dwarf (M) | deep orange-red | 2400 to 3700 K | 0.001 to 0.07 | tight habitable zone, flares later |
| Orange dwarf (K) | orange | 3700 to 5200 K | 0.1 to 0.5 | |
| Sun-like (G) | white-yellow | 5200 to 6000 K | 0.6 to 1.5 | default |
| Yellow-white (F) | white | 6000 to 7500 K | 1.5 to 6 | |
| Blue-white (A, B) | blue-white | 7500 to 30000 K | 10 to 10000 | short-lived, large |
| Red giant | red | 3000 to 5000 K | 100 to 1000 | huge disc, inner planets scorched |
| White dwarf | blue-white | 8000 to 40000 K | 0.0001 to 0.1 | tiny, hot |
| Neutron star / pulsar | blue | very hot | tiny | no disc detail, optional jets, later |

The star sets the sun colour, irradiance and angular size at each planet (the existing sun pass
already takes colour, irradiance and angular radius), so a red dwarf sky or a blue giant sky falls
out of the same atmosphere code.

### Multiple stars

- 1 star: about 50 percent of systems; 2 stars about 40 percent; 3 stars about 10 percent.
- Orbit layouts: a close binary with planets circling both (circumbinary), or planets around one star
  with a distant companion (planetary orbit near one star, the second a bright point).
- Two or three suns at once: each is a light with its own colour and shadow direction; the sky shows
  every disc, and the day length follows the combined motion. Eclipses of one star by another or by a
  moon come for free from the same light and shadow code later.
- A stable-orbit rule from the seed keeps planets out of unstable zones around close binaries.

### Planets in the system

- Planet count 0 to 10, spaced by a seeded Titius-Bode style rule, with the archetype chosen from the
  temperature at that distance: lava or airless close in, rocky and Earth-like in the habitable
  band, giants beyond the frost line, ice worlds and snowballs far out.
- Moons and rings as in the planet sections; asteroid belts and a Kuiper-like belt as instanced
  rock fields (later).
- Each body has orbit radius, eccentricity, inclination, period, and rotation, all from the seed.

### Flying through it

| Need | Plan |
|---|---|
| Scale | positions as f64 (`WorldPos`) with origin rebasing, which the engine core already has; the render path stays f32 and camera-relative |
| Travel | a system flight mode with a speed that scales with distance to the nearest body (so one second crosses a planet near it and an orbit far from it), plus fast-travel to a chosen body |
| Time | a system clock (the new `Timeline`): pause, single-step, and time scale from real time up to years per second, so you can watch orbits |
| Bodies | each planet is a streamed planetary instance entered by distance: a point, then a lit disc, then a sphere, then the full terrain LOD below a transition altitude |
| Sky | the other planets, moons, stars and rings appear as discs or points with correct phase and parallax; distant stars as a seeded star field |
| Navigation | an overlay list of bodies with distance, a target lock, and orbit lines |
| Precision | positions near the camera in a body-local frame, so surface flight keeps the sub-metre precision it has today |

### Build order for the system (after the planet profile exists)

1. `StarSystem` and `Star` data, seed derivation, orbit solver (Kepler), golden tests.
2. System clock, orbit playback, and a map view with orbit lines (no terrain).
3. Impostor planets: lit discs with phase, correct sun colour, ring sprites.
4. Transition from impostor to the terrain planet when approaching (needs the multi-scale work in
   999.2: origin rebasing across scales, depth range, shadow and atmosphere handoff).
5. Multiple suns in the lighting and sky, then eclipses.
6. Asteroid belts, comets, moons on their own orbits.

The hard part is step 4, the seamless scale change from system to surface; it is the same problem as
the multi-scale item (999.2), so the two should be planned as one milestone.

## Open decisions for the user

- Do airless worlds keep the HDR atmosphere pass off, or render a thin limb?
- Is lava a separate surface class or a recoloured water class?
- Are gas giants visitable down to the virtual surface, or viewed from orbit only in the first cut?
- Real scale or compressed scale for orbits? Real distances make travel long (hours at planet speed),
  so a compressed system plus a fast-travel mode may be the first cut.
- Are stars only lights and discs at first, or do you want to fly into a star's corona?
