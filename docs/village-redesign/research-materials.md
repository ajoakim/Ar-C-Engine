# Research brief: period materials and dimensions for the half-timbered village

Scope: numbers to set material and geometry parameters. Albedo is **sRGB base colour** unless it says "lin" (linear reflectance 0-1). Roughness is the glTF linear roughness (perceptual, not squared). Metalness 0 unless stated.

Tags: **SOURCED** = value read from a cited source in this pass. **ESTIMATE** = my judgement from general practice, not verified by a lookup. Searches were capped at 8 and several topics came back empty; gaps are listed in section 12. Do not treat ESTIMATE rows as measured.

## 1. Global PBR limits (use these to clamp everything below)

| Fact | Value | Tag | Source |
|---|---|---|---|
| Darkest non-metal albedo to avoid | not below about sRGB 30-50 (lin 0.012-0.03) | SOURCED | [1] |
| Brightest albedo to avoid | not above sRGB 240 (lin 0.87) | SOURCED | [1] |
| Painted non-metal, Unity guide | below lin 0.2 too dark, above lin 0.8 too bright | SOURCED | [2] |
| Charcoal base colour | lin 0.02 (Epic table; I recalled the rest of that table - asphalt 0.04-0.08, grass 0.21, fresh concrete 0.51, snow 0.81 - but only charcoal was confirmed in the search text, so re-check on the page) | SOURCED (charcoal), ESTIMATE (rest) | [3] |
| Community chart (a compilation, weak) | brick lin 0.2-0.4, plaster lin 0.40-0.45, new concrete lin 0.40-0.55, aged concrete lin 0.2-0.3 | SOURCED, low reliability | [4] |

Why saturated paint albedo stays below about 0.6 (ESTIMATE, reasoning): a saturated pigment is bright in only one or two channels. The reflectance of the strong channel can approach 0.7-0.8 lin, but the weak channels sit at 0.02-0.15. The mean (luminance) stays low. If you make all three channels high you get a pastel, not a saturated colour. Under a warm, intense key light and a bright sky fill, a strongly coloured wall with luminance reflectance near 0.6+ clips one channel and washes to white after tonemapping. Also, limewash is chalky and pigment is diluted in lime, so real period colours are muted tints, not full-strength pigment. Rule for the engine: keep the largest channel of any painted wall at or below lin 0.6 (sRGB about 203) and luminance at or below lin 0.45; only plain white limewash may go to lin 0.7 (sRGB about 220).

## 2. Plaster and limewash (sRGB albedo, then lin luminance in brackets)

No pigment-specific measured albedo was found in this pass. The white-lime and pigment rows are ESTIMATE, anchored to [1] [2] [4].

| Finish | sRGB albedo | Roughness | Visual note |
|---|---|---|---|
| Aged white limewash | (205,200,188) to (225,220,208) [lin 0.60-0.75] | 0.85-0.95 | Chalky, slightly warm, never pure white. ESTIMATE |
| Lime/clay plaster, bare | (170,155,130) to (195,180,155) [lin 0.35-0.5] | 0.9-1.0 | Sandy off-white, patchy. ESTIMATE |
| Ochre limewash | (205,165,95) to (190,150,85) | 0.85-0.95 | Yellow ochre, earth pigment, muted. ESTIMATE |
| Rose/red-earth limewash | (190,130,115) to (170,110,95) | 0.85-0.95 | Dusty salmon, from iron oxide. ESTIMATE |
| Pale blue-grey | (150,165,170) to (170,185,185) | 0.85-0.95 | Grey-green blue, not sky blue. ESTIMATE |
| Sage green | (150,160,120) to (170,175,135) | 0.85-0.95 | Earth-green tint, desaturated. ESTIMATE |

Per-house variation: tint value (lightness) +-8 percent, add low-frequency staining (darker near the ground, near eaves and under windowsills), albedo drop of 10-25 percent in splash zone below 0.5 m. ESTIMATE.

## 3. Roofs

| Material | sRGB albedo | Roughness | Note |
|---|---|---|---|
| Fired clay tile (red/brown, unglazed) | (150,80,55) to (120,65,50) | 0.7-0.85 | Solar reflectance of unglazed terracotta 0.40-0.50 is the whole-spectrum value and includes infrared, so visible albedo is lower; dark clay with conventional pigment about 0.20. Cited range SOURCED [5]; sRGB values ESTIMATE. Per-tile variation +-12 percent value, hue shift towards brown and orange; moss patches (45,60,35) on north side. |
| Slate | (70,75,80) to (95,100,105) | 0.55-0.75 (0.4 when wet) | No slate-specific number found. ESTIMATE. Cool blue-grey, slight sheen. |
| Thatch (aged) | (110,95,65) to (150,130,90) | 0.95-1.0 | Straw gold fading to grey-brown. ESTIMATE. Never above lin 0.35. |

Metalness 0 for all three.

## 4. Timber

| Material | sRGB albedo | Roughness | Note |
|---|---|---|---|
| Oak, fresh cut | (170,125,75) to (190,145,90) | 0.6-0.75 | Honey brown, soon greys. ESTIMATE |
| Oak, weathered grey-brown | (95,80,65) to (125,105,85) | 0.8-0.95 | Silvered where exposed to rain. ESTIMATE |
| Oak, dark (smoke, tar, old frame) | (45,35,28) to (70,55,42) | 0.75-0.9 | Typical dark frame colour of old Fachwerk. ESTIMATE |
| Painted shutters, oil/linseed paint | muted: dark red-brown (110,45,35), green (65,85,60), blue-grey (70,90,110), ochre (170,130,60) | 0.5-0.7 | Slight sheen, chipped where worn. ESTIMATE; keep each channel at or below lin 0.4 |

Real Alsace frames are often painted dark brown, red-brown or ochre, with the infill plastered pale. ESTIMATE.

## 5. Stone

| Material | sRGB albedo | Roughness | Note |
|---|---|---|---|
| Sandstone ashlar (Vosges red/pink) | (150,95,75) to (175,115,90) | 0.85-0.95 | Red-pink; weathered towards (130,100,85). ESTIMATE |
| Limestone ashlar | (175,165,145) to (200,190,170) | 0.85-0.95 | Cream to buff. ESTIMATE |
| Rubble stone | (105,95,85) to (150,138,120) | 0.9-1.0 | Per-stone value spread +-20 percent, hue spread +-10 degrees. ESTIMATE |
| Granite sett | (85,85,88) to (130,125,120) | 0.7-0.85 dry | Per-sett value spread +-15 percent, some with pink or brown tint. ESTIMATE |
| Lime mortar joint | (150,140,125) to (180,170,150) | 0.95-1.0 | Lighter than the stone; joints recessed 3-8 mm. ESTIMATE |
| Dark sooty stone, damp base | multiply by 0.6-0.75 | | Base course of walls. ESTIMATE |

## 6. Metals (metalness is not a continuum: use 1.0 for bare metal, 0 for rust and scale)

| Material | Base colour (F0 for metal), sRGB | Metalness | Roughness | Note |
|---|---|---|---|---|
| Wrought iron, forged | (95,95,100) to (130,130,135) | 1.0 | 0.5-0.7 | Dull grey, handled spots 0.35. ESTIMATE |
| Iron, blackened / tar-coated | (40,40,42) to (65,62,60) | 0.8-1.0 | 0.5-0.65 | Keep base colour above sRGB 40 per [1]. ESTIMATE |
| Rust | (110,60,35) to (140,80,45) | 0.0-0.2 | 0.85-0.95 | Rust is oxide, a dielectric; set metalness near 0. ESTIMATE |
| Brass (aged) | (190,150,70) to (215,175,95) | 1.0 | 0.35-0.55 | Polished brass F0 is brighter and more yellow; aged is duller and browner. ESTIMATE; metal F0 chart in [1] |

Do not use metalness values between 0.2 and 0.8 except on blended rust edges.

## 7. Glass and glazing

| Item | Value | Tag | Source |
|---|---|---|---|
| Window glass was made only in small pieces, assembled with lead cames; plain domestic glazing = diamond "quarries" in lead lattice | qualitative | SOURCED | [6] |
| Medieval cames were cast and shaved; extruded cames from the 16th c. | qualitative | SOURCED | [6] |
| Quarry size, 15th-17th c. | about 80-120 mm per side across the diamond, panels of roughly 5-8 quarries wide, casement lights 350-500 mm wide, 600-900 mm high | ESTIMATE (the lookup found no dimension) | none |
| Timber-bar glazing (later 16th-17th c. mullion windows) | rectangular panes about 150-250 mm wide by 200-300 mm tall, in lights 400-600 mm wide | ESTIMATE | none |
| Lead came width | 5-8 mm visible face, dark grey (60,60,62), roughness 0.5, metalness 0.5-1.0 | ESTIMATE | none |
| Glass | IOR 1.5, roughness 0.05-0.15; old crown glass is slightly green-grey, wavy | ESTIMATE | none |

Interior seen through glass (all ESTIMATE; the lookup for dusk window luminance returned nothing usable):
- Dark unlit interior: appears as luminance about 0.5-3 percent of the lit sky outside the glass, i.e. near black plus a reflection of the sky. At dusk the window reads mostly as a dim sky reflection, lin albedo equivalent 0.02-0.05, with reflection 4-8 percent at normal incidence rising at grazing angles.
- Lit interior (candle, oil lamp, hearth): treat as an emissive pane of 5-30 cd/m2-equivalent, which against a twilight sky of a few cd/m2 (roughly 1-10 near civil twilight) is a ratio of about 3:1 to 10:1 brighter than the sky and 30-100:1 brighter than an unlit window. Warm colour near 2000-2500 K, about sRGB (255,170,80) at the peak, with a darker lead-came lattice and a glow falloff around the pane.
- Engine rule: emissive window colour = warm orange, intensity chosen so it is about 5x the unlit window luminance after exposure, with per-window flicker of 5-10 percent at 0.5-3 Hz. ESTIMATE.

## 8. Textiles and leather

| Material | sRGB albedo | Roughness | Note |
|---|---|---|---|
| Leather, tanned | (75,50,35) to (115,80,55) | 0.5-0.7 | Slight sheen, darker at creases. ESTIMATE |
| Linen / canvas, undyed | (190,175,150) to (215,200,170) | 0.9-1.0 | Warm off-white; awnings sometimes dyed muted red or ochre. ESTIMATE |
| Wool, dyed | muted (90,70,55) to (120,50,40), madder red, woad blue (60,80,115) | 0.9-1.0 | Natural dyes are never saturated. ESTIMATE |

## 9. Wet versus dry cobbles

ESTIMATE only (no lookup supported this). Dry granite sett roughness 0.7-0.85; wet cobble surface roughness 0.15-0.35 for the film on the stone top, but not uniform: puddles in hollows 0.02-0.08 (mirror-like), damp joints 0.4-0.6. Albedo of wet stone drops by 20-35 percent (wet surfaces are darker because the water film raises the refractive index at the surface and reduces scattering) and saturation rises a little. Drive a wetness mask from height (hollows wet first) and blend albedo times (1 - 0.3*wet), roughness mix(dry, 0.25, wet).

## 10. Vegetation

| Item | Value | Tag | Source |
|---|---|---|---|
| Ivy (Hedera helix) leaf blade length | 5-10 cm (2-4 in); petiole extra about 3-7 cm | SOURCED | [7] |
| Rose leaflet | 3-6 cm long, compound leaf of 5-7 leaflets | ESTIMATE | none |
| Ivy leaf albedo | sRGB (40,70,35) to (65,95,45), glossy upper side, roughness 0.35-0.5, back side paler and rougher 0.7 | ESTIMATE | none |
| Grass | Epic table lists green grass about lin 0.21 (recalled, not confirmed); sRGB (80,100,45) to (115,130,60); roughness 0.8-0.95 | ESTIMATE | [3] |
| Leaf broadband albedo (visible green) | green leaf reflects about 5-15 percent of visible light in lin; that is why leaves must be dark, sRGB near 25-45 in the red channel | ESTIMATE | general physics, no source |

Do not exceed lin 0.15 on leaves. Add translucency or a lighter edge when backlit at dusk.

## 11. Real dimensions (all ESTIMATE unless noted; the lookups for door/window/storey data returned no measured figures)

| Element | Typical range | Tag |
|---|---|---|
| Door, town house, external | height 1.80-2.00 m (many medieval doors 1.7-1.9 m), width 0.90-1.10 m; shop/gate door up to 1.3 m | ESTIMATE |
| Interior door | 1.6-1.9 m high, 0.7-0.85 m wide | ESTIMATE |
| Window (casement light), 15th-17th c. | 0.45-0.70 m wide by 0.6-1.1 m high per light; groups of 2-4 lights with mullions 60-100 mm | ESTIMATE |
| Window sill height | 0.9-1.1 m above floor on upper storeys, 1.2-1.5 m on street floor | ESTIMATE |
| Storey height, floor to floor | ground 2.4-3.0 m, upper 2.2-2.7 m, attic 1.8-2.2 m (lower upper floors than later buildings) | ESTIMATE |
| Jetty overhang | 0.3-0.6 m per jettied floor, often similar at each level; Historic England and the Designing Buildings wiki confirm that upper floors overhang the lower and that a second jetty often overhangs by about as much as the first (quantity not stated) | qualitative SOURCED [8]; numbers ESTIMATE |
| Jetty bracket / joist ends | joist spacing 0.3-0.5 m, bracket under corner posts, 150-250 mm deep joists | ESTIMATE |
| Timber post / stud section | posts 150-250 mm square, studs 100-150 mm wide, braces 100-150 mm; infill panel 0.5-1.2 m wide | ESTIMATE |
| Roof pitch, timber-framed town house | tile roofs 45-60 degrees, steeper (55-65) for thatch; steep gables in Alsace/South Germany often 50-60 degrees. No lookup gave a pitch figure. | ESTIMATE |
| Eaves overhang | 0.4-0.7 m | ESTIMATE |
| Street width | main street 5-9 m, lanes 2.5-4 m, alleys 1.2-2 m | ESTIMATE |
| Gutter | half-round or box, 100-150 mm; downpipe round 80-100 mm; brackets every 1.0-1.5 m (given by the lead) | ESTIMATE, from the brief |
| Cobble / sett | granite sett plan 100 x 100 mm up to 100 x 200-300 mm, depth 100-150 mm, joints 10-15 mm (modern specs, historic setts similar or larger); river cobble 80-200 mm | SOURCED for setts [9]; river cobble ESTIMATE |
| Bridge parapet | 0.9-1.1 m (stone low parapet 0.7-0.9 m in older bridges) | ESTIMATE |
| Lamp / bracket | wall bracket lamp centre 2.4-3.0 m above ground; hanging sign bracket 2.4-3.2 m clear above street so a person can pass; post lamp 3-4 m | ESTIMATE |
| Chimney | stack 0.6-1.0 m square, rising 0.8-1.5 m above ridge | ESTIMATE |

## 12. Gaps and disagreements

- No source in this pass gave measured albedo of limewash pigments, slate, thatch, oak, stone, leather or cloth. All such rows are ESTIMATE. A reflectance database (for example the USGS or ASTER spectral libraries, or a heritage lab study) would be the next lookup.
- No quarry or pane dimension was found; the glazing size row is from general practice.
- No window or sky luminance figure for dusk was found; the luminance ratios in section 7 are reasoning, not measurement. A real measurement (CIE twilight sky luminance, IES handbook) should replace them.
- No roof pitch, door, storey or jetty depth figure was found. English (Historic England) listings describe the forms but do not give dimensions, and nothing German or Alsatian was found. English and Alsatian norms differ (Alsace tends to steeper roofs and taller storeys); treat the figures as plausible ranges only.
- The community albedo chart [4] (plaster 0.40-0.45 lin) is a compilation of unclear origin. It conflicts mildly with the Unity statement that painted non-metals above 0.8 are too bright, but not with the table above.
- Cool-roof terracotta 0.40-0.50 [5] is solar (visible plus infrared) reflectance, so it overstates visible albedo.

## 13. Engine mapping (look.rs / kit materials) - all ESTIMATE

- Material table: apply sRGB values above as `base_color` (convert to linear in the shader or at load), roughness as given, metalness as given. Add a clamp helper or test: luminance between lin 0.02 and lin 0.8 for non-metals, with painted walls at or below lin 0.45.
- Plaster: base from the plaster row, roughness 0.9. Per-house tint offset +-8 percent in value, +-4 degrees hue.
- Roof tile: (135,70,50) base, roughness 0.78, per-tile variation +-12 percent.
- Timber: weathered (110,92,75) base, dark frame (55,42,32), roughness 0.85.
- Stone: ashlar (170,150,125), rubble (125,112,98), setts (105,103,102), mortar (165,155,138), roughness 0.9.
- Iron: (110,110,115), metalness 1.0, roughness 0.6; rust patches metalness 0.
- Windows: unlit pane near-black with sky reflection (roughness 0.1), lit pane emissive about (255,170,80) at about 5x unlit luminance.
- Wet cobbles: roughness mix toward 0.25 and albedo times 0.7 under the wetness mask.
- Vegetation: ivy (50,80,40), grass (95,115,50), roughness 0.45 and 0.9.
- Dimensions: door 1.9 x 1.0 m, upper storey 2.5 m, ground storey 2.8 m, jetty 0.45 m, roof pitch 50 degrees, street 6 m main / 3 m lane, sett 0.10 x 0.15 m with 12 mm joint, parapet 1.0 m.

## Sources

[1] Adobe Substance 3D, The PBR Guide part 2: https://www.adobe.com/learn/substance-3d-designer/web/the-pbr-guide-part-2
[2] Unity manual, Making believable visuals (albedo limits): https://docs.unity3d.com/es/2020.1/Manual/BestPracticeMakingBelievableVisuals5.html
[3] Epic, Physically based materials: https://dev.epicgames.com/documentation/en-us/unreal-engine/physically-based-materials-in-unreal-engine
[4] Community albedo chart (low reliability): https://shinsoj.artstation.com/blog/Q9j6/pbr-color-space-conversion-and-albedo-chart
[5] California Air Resources Board cool roof comparison (terracotta 0.40-0.50, dark clay 0.20): https://coolcalifornia.arb.ca.gov/roof-product-comparison
[6] Building Conservation, Historic leaded lights: https://www.buildingconservation.com/articles/leaded-lights/leaded-lights.htm ; lead cames report: https://archaeologydataservice.ac.uk/catalogue/adsdata/arch-1447-1/dissemination/pdf/specialist_reports/window_glass/Lead_cames_report.pdf
[7] Common ivy leaf size (plant profiles): https://www.dimensions.com/element/common-ivy-climbing-spread-hedera-helix ; https://landscapeplants.aub.edu.lb/Plants/GetPDF/2458275a-07f1-46b5-aed7-3c2209559bc4
[8] Designing Buildings, Jettie: https://www.designingbuildings.co.uk/wiki/Jettie ; Historic England educational image page: https://historicengland.org.uk/education/schools-resources/educational-images/20-friday-street-lower-quinton-5280
[9] Granite sett specs (Camden, Shropshire, CED Stone): https://www.externalworksindex.co.uk/entry/150227/CED-Stone-Group/Medium-grey-cropped-granite-paving-setts/ ; https://next.shropshire.gov.uk/media/sznbeah1/sd-1100-16-granate-sett-shared-surface.pdf
